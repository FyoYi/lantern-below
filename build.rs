use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn emit_imm32_shim(out_dir: &Path) {
    // MinGW's import library name is libwinapi_imm32.a rather than libimm32.a.
    fs::write(out_dir.join("libimm32.a"), "INPUT(-lwinapi_imm32)\n")
        .expect("write libimm32.a shim");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
}

fn emit_firearms(manifest_dir: &Path, out_dir: &Path) {
    println!("cargo:rerun-if-changed=assets/firearms");

    let base_variants = [
        "Dagger", "Saber", "Spear", "Crossbow", "Pistol", "Carbine", "Rifle", "Shotgun",
    ];
    let mut variants: Vec<String> = base_variants.iter().map(|s| (*s).to_owned()).collect();

    struct FirearmSpec {
        kind_variant: String,
        id: String,
        group: String,
        image: PathBuf,
        shots: Vec<PathBuf>,
    }

    let firearms_root = manifest_dir.join("assets").join("firearms");
    let mut found_groups: Vec<String> = fs::read_dir(&firearms_root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            p.is_dir()
                .then(|| e.file_name().to_string_lossy().into_owned())
        })
        .collect();
    found_groups.sort();
    let preferred_order = ["pistols", "snipers", "rifles", "smgs"];
    let mut groups: Vec<String> = preferred_order
        .iter()
        .filter(|g| found_groups.iter().any(|fg| fg == **g))
        .map(|g| (*g).to_owned())
        .collect();
    for g in found_groups {
        if !groups.contains(&g) {
            groups.push(g);
        }
    }

    let appended_weapons: &[(&str, &str, &str)] = &[
        ("shotguns", "s686", "S686"),
        ("shotguns", "s12k", "S12K"),
        ("rifles", "akm", "Akm"),
        ("rifles", "m16a4", "M16A4"),
        ("rifles", "groza", "Groza"),
        ("smgs", "pp19_bizon", "Pp19Bizon"),
        ("smgs", "mp5", "Mp5"),
        ("dmrs", "mini_14", "Mini14"),
        ("dmrs", "slr", "Slr"),
        ("dmrs", "mk14", "Mk14"),
    ];

    let collect_shots = |group_dir: &Path, id: &str| -> Vec<PathBuf> {
        let mut entries: Vec<PathBuf> = fs::read_dir(group_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        entries.sort();
        let prefix = format!("{id}-");
        let mut shots: Vec<PathBuf> = entries
            .into_iter()
            .filter(|p| {
                p.extension().and_then(|e| e.to_str()) == Some("wav")
                    && p.file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|stem| stem == id || stem.starts_with(&prefix))
            })
            .collect();
        shots.sort();
        shots
    };

    let mut firearms: Vec<FirearmSpec> = Vec::new();
    for group in &groups {
        let group_dir = firearms_root.join(group);
        let mut entries: Vec<PathBuf> = fs::read_dir(&group_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        entries.sort();

        for img_path in entries
            .iter()
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        {
            let Some(id) = img_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            // Append exclusives and v26 firearms after the legacy catalog to keep save and wire IDs 0..=9 stable.
            if (group == "snipers" && id == "frost")
                || appended_weapons
                    .iter()
                    .any(|&(ag, aid, _)| ag == group.as_str() && aid == id.as_str())
            {
                continue;
            }
            let idx = firearms.len();
            let kind_variant = match (group.as_str(), id.as_str()) {
                ("pistols", "pistol") => "Pistol".to_owned(),
                ("snipers", "sniper") => "Rifle".to_owned(),
                _ => {
                    let v = format!("Catalog{idx}");
                    variants.push(v.clone());
                    v
                }
            };
            let shots = collect_shots(&group_dir, &id);

            firearms.push(FirearmSpec {
                kind_variant,
                id,
                group: group.clone(),
                image: img_path.clone(),
                shots,
            });
        }
    }

    let mut frost_shots = collect_shots(&firearms_root.join("snipers"), "frost");
    if frost_shots.is_empty() {
        frost_shots.push(firearms_root.join("snipers/sniper.wav"));
    }
    variants.push("Frost".into());
    firearms.push(FirearmSpec {
        kind_variant: "Frost".into(),
        id: "frost".into(),
        group: "snipers".into(),
        image: firearms_root.join("snipers/frost.png"),
        shots: frost_shots,
    });

    for &(group, id, variant) in appended_weapons {
        let group_dir = firearms_root.join(group);
        let img_path = group_dir.join(format!("{id}.png"));
        assert!(
            img_path.is_file(),
            "missing expected firearm sprite: {}",
            img_path.display()
        );
        let mut shots = collect_shots(&group_dir, id);
        if shots.is_empty() {
            shots.push(firearms_root.join("smgs/v9.wav"));
        }
        variants.push(variant.to_owned());
        firearms.push(FirearmSpec {
            kind_variant: variant.to_owned(),
            id: id.to_owned(),
            group: group.to_owned(),
            image: img_path,
            shots,
        });
    }

    let enum_body = variants
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if i == 0 {
                format!("#[default] {v}")
            } else {
                v.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let all_items = variants
        .iter()
        .map(|v| format!("Self::{v}"))
        .collect::<Vec<_>>()
        .join(",");

    let firearm_items = firearms
        .iter()
        .map(|f| {
            let shots_list = f
                .shots
                .iter()
                .map(|s| format!("include_bytes!({:?})", s.to_string_lossy().as_ref()))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "FirearmAsset {{ kind: WeaponKind::{}, id: {:?}, group: {:?}, image: include_bytes!({:?}), shots: &[{}] }}",
                f.kind_variant,
                f.id,
                f.group,
                f.image.to_string_lossy().as_ref(),
                shots_list
            )
        })
        .collect::<Vec<_>>()
        .join(",");

    let collect_group = |target: &str, prepend: Option<&str>| -> String {
        let mut items: Vec<String> = Vec::new();
        if let Some(first) = prepend {
            items.push(first.to_owned());
        }
        for f in &firearms {
            if f.group == target {
                items.push(format!("WeaponKind::{}", f.kind_variant));
            }
        }
        items.join(",")
    };

    let code = format!(
        "#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)] #[repr(usize)] pub enum WeaponKind {{ {enum_body} }}\n\
         impl WeaponKind {{ pub const ALL: [Self; {}] = [{all_items}]; }}\n\
         pub const FIREARMS: [FirearmAsset; {}] = [{firearm_items}];\n\
         pub const PISTOLS: &[WeaponKind] = &[{}];\n\
         pub const SNIPERS: &[WeaponKind] = &[{}];\n\
         pub const RIFLES: &[WeaponKind] = &[{}];\n\
         pub const SMGS: &[WeaponKind] = &[{}];\n\
         pub const SHOTGUNS: &[WeaponKind] = &[{}];\n\
         pub const DMRS: &[WeaponKind] = &[{}];\n",
        variants.len(),
        firearms.len(),
        collect_group("pistols", None),
        collect_group("snipers", None),
        collect_group("rifles", Some("WeaponKind::Carbine")),
        collect_group("smgs", None),
        collect_group("shotguns", Some("WeaponKind::Shotgun")),
        collect_group("dmrs", None),
    );
    fs::write(out_dir.join("weapons.rs"), code).expect("write weapons.rs");
}

fn is_valid_pkg_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 || name.contains("..") {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let last = name.chars().next_back().unwrap_or(first);
    if !first.is_ascii_alphanumeric() || !last.is_ascii_alphanumeric() {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn is_reserved_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "mod"
            | "easy"
            | "medium"
            | "hard"
            | "template"
            | "sdk"
            | "harness"
            | "agents"
            | "pkgs"
            | "weights"
            | "elim"
            | "loot"
            | "loadout"
    )
}

fn sanitize_mod_ident(name: &str, used: &mut std::collections::HashSet<String>) -> String {
    let mut base = String::with_capacity(name.len() + 2);
    base.push_str("p_");
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_lowercase());
        } else {
            base.push('_');
        }
    }
    let mut candidate = base.clone();
    let mut suffix = 2usize;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}_{suffix}");
        suffix += 1;
    }
    candidate
}

fn escape_path_str(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
}

fn normalize_include_path(abs_path: &Path) -> String {
    let normalized = abs_path
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .map(str::to_owned)
        .unwrap_or_else(|| abs_path.to_string_lossy().into_owned())
        .replace('\\', "/");
    escape_path_str(Path::new(&normalized))
}

fn emit_agents(manifest_dir: &Path, out_dir: &Path) {
    println!("cargo:rerun-if-changed=bots");

    let bots_root = manifest_dir.join("bots");
    let dest_path = out_dir.join("generated_agents.rs");

    struct BotPackage {
        name: String,
        mod_ident: String,
        common: Option<PathBuf>,
        entries: Vec<(&'static str, &'static str, PathBuf)>,
    }

    let mut used_idents = std::collections::HashSet::new();
    let mut packages: Vec<BotPackage> = Vec::new();
    if let Ok(entries) = fs::read_dir(&bots_root) {
        for entry in entries.flatten() {
            let pkg_dir = entry.path();
            if !pkg_dir.is_dir() {
                continue;
            }
            let Some(name) = pkg_dir.file_name().and_then(|s| s.to_str()).map(str::to_owned)
            else {
                continue;
            };
            if name.starts_with('_')
                || name.starts_with('.')
                || !is_valid_pkg_name(&name)
                || is_reserved_name(&name)
            {
                continue;
            }
            println!("cargo:rerun-if-changed=bots/{name}");
            let weights_dir = pkg_dir.join("weights");
            if weights_dir.is_dir() {
                println!("cargo:rerun-if-changed=bots/{name}/weights");
            }

            let common_path = pkg_dir.join("common.rs");
            let common = common_path.is_file().then(|| {
                println!("cargo:rerun-if-changed=bots/{name}/common.rs");
                fs::canonicalize(&common_path).unwrap_or(common_path)
            });

            let mut mode_entries = Vec::new();
            for (mode_file, scope) in [
                ("elim", "Elimination"),
                ("loot", "LootDeathmatch"),
                ("loadout", "LoadoutDeathmatch"),
            ] {
                let p = pkg_dir.join(format!("{mode_file}.rs"));
                if p.is_file() {
                    println!("cargo:rerun-if-changed=bots/{name}/{mode_file}.rs");
                    let abs = fs::canonicalize(&p).unwrap_or(p);
                    mode_entries.push((mode_file, scope, abs));
                }
            }

            if !mode_entries.is_empty() {
                let mod_ident = sanitize_mod_ident(&name, &mut used_idents);
                packages.push(BotPackage {
                    name,
                    mod_ident,
                    common,
                    entries: mode_entries,
                });
            }
        }
    }
    packages.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut out = String::new();
    out.push_str("pub mod pkgs {\n");
    for pkg in &packages {
        out.push_str(&format!("    pub mod {} {{\n", pkg.mod_ident));
        if let Some(common_path) = &pkg.common {
            let escaped = normalize_include_path(common_path);
            out.push_str(&format!("        #[path = \"{escaped}\"]\n"));
            out.push_str("        pub mod common;\n");
        }
        for (mode_file, _, abs_path) in &pkg.entries {
            let escaped = normalize_include_path(abs_path);
            out.push_str(&format!("        #[path = \"{escaped}\"]\n"));
            out.push_str(&format!("        pub mod {mode_file};\n"));
        }
        out.push_str("    }\n");
    }
    out.push_str("}\n");

    out.push_str("pub(crate) const BOT_PACKAGES: &[&str] = &[\n");
    for pkg in &packages {
        out.push_str(&format!("    {:?},\n", pkg.name));
    }
    out.push_str("];\n");

    out.push_str("pub(crate) const GENERATED_AGENTS: &[BotEntry] = &[\n");
    for pkg in &packages {
        for (mode_file, scope, _) in &pkg.entries {
            let entry_name = format!("{}/{mode_file}", pkg.name);
            out.push_str(&format!(
                "    BotEntry {{ name: {entry_name:?}, scope: BotModeScope::{scope}, factory: pkgs::{}::{mode_file}::factory }},\n",
                pkg.mod_ident
            ));
        }
    }
    out.push_str("];\n");

    fs::write(&dest_path, out).expect("write generated_agents.rs");
}

fn emit_survival_agents(manifest_dir: &Path, out_dir: &Path) {
    println!("cargo:rerun-if-changed=bots/survival");

    let root = manifest_dir.join("bots").join("survival");
    let dest_path = out_dir.join("generated_survival_agents.rs");

    struct SurvivalBotMod {
        id: String,
        mod_ident: String,
        path: PathBuf,
    }

    let mut used_idents = std::collections::HashSet::new();
    let mut items: Vec<SurvivalBotMod> = Vec::new();
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if p.extension().and_then(|s| s.to_str()) != Some("rs") {
                    continue;
                }
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                    continue;
                };
                if stem.starts_with('_')
                    || stem.starts_with('.')
                    || !is_valid_pkg_name(&stem)
                    || is_reserved_name(&stem)
                {
                    continue;
                }
                println!("cargo:rerun-if-changed=bots/survival/{stem}.rs");
                let abs = fs::canonicalize(&p).unwrap_or(p);
                let mod_ident = sanitize_mod_ident(&format!("s_{stem}"), &mut used_idents);
                items.push(SurvivalBotMod {
                    id: stem,
                    mod_ident,
                    path: abs,
                });
            } else if p.is_dir() {
                let Some(name) = p.file_name().and_then(|s| s.to_str()).map(str::to_owned) else {
                    continue;
                };
                if name.starts_with('_')
                    || name.starts_with('.')
                    || !is_valid_pkg_name(&name)
                    || is_reserved_name(&name)
                {
                    continue;
                }
                let mod_rs = p.join("mod.rs");
                if !mod_rs.is_file() {
                    continue;
                }
                println!("cargo:rerun-if-changed=bots/survival/{name}");
                println!("cargo:rerun-if-changed=bots/survival/{name}/mod.rs");
                let abs = fs::canonicalize(&mod_rs).unwrap_or(mod_rs);
                let mod_ident = sanitize_mod_ident(&format!("s_{name}"), &mut used_idents);
                items.push(SurvivalBotMod {
                    id: name,
                    mod_ident,
                    path: abs,
                });
            }
        }
    }
    items.sort_by(|a, b| {
        a.id.to_ascii_lowercase()
            .cmp(&b.id.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut out = String::new();
    out.push_str("pub mod survival_pkgs {\n");
    for item in &items {
        let escaped = normalize_include_path(&item.path);
        out.push_str(&format!("    #[path = \"{escaped}\"]\n"));
        out.push_str(&format!("    pub mod {};\n", item.mod_ident));
    }
    out.push_str("}\n");
    out.push_str("pub(crate) const SURVIVAL_BOTS: &[SurvivalBotEntry] = &[\n");
    for item in &items {
        out.push_str(&format!(
            "    SurvivalBotEntry {{ id: {:?}, profile: survival_pkgs::{}::profile, factory: survival_pkgs::{}::factory }},\n",
            item.id, item.mod_ident, item.mod_ident
        ));
    }
    out.push_str("];\n");

    fs::write(&dest_path, out).expect("write generated_survival_agents.rs");
}

fn emit_embedded_configs(manifest_dir: &Path, out_dir: &Path) {
    let config_root = manifest_dir.join("config");
    let combat_path = config_root.join("combat.json");
    println!("cargo:rerun-if-changed=config/combat.json");

    let mut out = String::new();
    if combat_path.is_file() {
        let abs = fs::canonicalize(&combat_path).unwrap_or(combat_path);
        let escaped = normalize_include_path(&abs);
        out.push_str(&format!(
            "pub(crate) const EMBEDDED_COMBAT_JSON: Option<&str> = Some(include_str!(\"{escaped}\"));\n"
        ));
    } else {
        out.push_str("pub(crate) const EMBEDDED_COMBAT_JSON: Option<&str> = None;\n");
    }

    let weapons_dir = config_root.join("weapons");
    println!("cargo:rerun-if-changed=config/weapons");
    let mut weapon_entries: Vec<(String, PathBuf)> = fs::read_dir(&weapons_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
                let name = e.file_name().to_string_lossy().into_owned();
                Some((name, p))
            } else {
                None
            }
        })
        .collect();
    weapon_entries.sort_by(|a, b| a.0.cmp(&b.0));
    out.push_str("pub(crate) const EMBEDDED_WEAPON_JSONS: &[(&str, &str)] = &[\n");
    for (name, p) in weapon_entries {
        println!("cargo:rerun-if-changed=config/weapons/{name}");
        let abs = fs::canonicalize(&p).unwrap_or(p);
        let escaped = normalize_include_path(&abs);
        out.push_str(&format!(
            "    ({name:?}, include_str!(\"{escaped}\")),\n"
        ));
    }
    out.push_str("];\n");

    let presets_dir = config_root.join("presets");
    println!("cargo:rerun-if-changed=config/presets");
    out.push_str("pub(crate) const EMBEDDED_PRESETS: &[(usize, &str)] = &[\n");
    for slot in 0..6usize {
        let fname = format!("slot_{}.txt", slot + 1);
        println!("cargo:rerun-if-changed=config/presets/{fname}");
        let p = presets_dir.join(&fname);
        if p.is_file() {
            let abs = fs::canonicalize(&p).unwrap_or(p);
            let escaped = normalize_include_path(&abs);
            out.push_str(&format!(
                "    ({slot}, include_str!(\"{escaped}\")),\n"
            ));
        }
    }
    out.push_str("];\n");

    fs::write(out_dir.join("embedded_configs.rs"), out).expect("write embedded_configs.rs");
}

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("windows") {
        let flag=if std::env::var("CARGO_CFG_TARGET_ENV").as_deref()==Ok("msvc"){"/STACK:67108864"}else{"-Wl,--stack,67108864"};
        println!("cargo:rustc-link-arg={flag}");
    }
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        emit_imm32_shim(&out_dir);
    }
    emit_firearms(&manifest_dir, &out_dir);
    emit_agents(&manifest_dir, &out_dir);
    emit_survival_agents(&manifest_dir, &out_dir);
    emit_embedded_configs(&manifest_dir, &out_dir);
}
