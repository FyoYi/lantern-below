use super::{
    Setup,
    board::{Board, MAX_SLOTS, cell},
    combat::{
        Level, MatchConfig, MatchMode, MatchRules, PlayMode, Role, Slot, TeamPreset,
        default_crate_pool,
    },
};
use crate::{
    armor::ArmorLevel,
    grenade::GrenadeKind,
    localization::settings_dir,
    weapon::{FIREARMS, WeaponKind},
};
use crate::sim_math::ivec2;
use std::{
    fs,
    io::{self, ErrorKind},
    path::PathBuf,
};

pub(crate) const COUNT: usize = 6;
fn path(slot: usize) -> PathBuf {
    if slot == 0 {
        settings_dir().join("arena-deployment.txt")
    } else {
        settings_dir().join(format!("arena-deployment-{}.txt", slot + 1))
    }
}

fn workspace_preset_path(slot: usize) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let root = crate::balance::config_root();
    if root.is_dir() {
        Some(root.join("presets").join(format!("slot_{}.txt", slot + 1)))
    } else {
        None
    }
}

fn write_atomic(path: &PathBuf, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, content)?;
    fs::rename(temp, path)
}

fn format_timestamp(time: std::time::SystemTime) -> String {
    let Ok(dur) = time.duration_since(std::time::UNIX_EPOCH) else {
        return "----".to_owned();
    };
    let secs = dur.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;

    // Howard Hinnant civil-from-days algorithm in pure std.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02} UTC")
}

fn weapon_id(kind: WeaponKind) -> String {
    if let Some(i) = kind.asset_index() {
        let art = &FIREARMS[i];
        return format!("{}/{}", art.group, art.id);
    }
    match kind {
        WeaponKind::Carbine => "carbine",
        WeaponKind::Shotgun => "shotgun",
        WeaponKind::Dagger => "dagger",
        WeaponKind::Spear => "spear",
        _ => "",
    }
    .to_owned()
}

fn role_name(role: Role) -> String {
    match role {
        Role::Empty => "empty".to_owned(),
        Role::Human => "player".to_owned(),
        Role::Bot(Level::Easy) => "easy".to_owned(),
        Role::Bot(Level::Medium) => "medium".to_owned(),
        Role::Bot(Level::Hard) => "hard".to_owned(),
        Role::Author(name) => format!("bot:{name}"),
    }
}

fn parse_role(text: &str) -> Option<Role> {
    if let Some(name) = text.strip_prefix("bot:") {
        let resolved = crate::bots::resolve_package_name(name)
            .or_else(crate::bots::default_bot_package);
        return Some(resolved.map_or(Role::Bot(Level::Hard), Role::Author));
    }
    Some(match text {
        "empty" => Role::Empty,
        "player" => Role::Human,
        "easy" => Role::Bot(Level::Easy),
        "medium" => Role::Bot(Level::Medium),
        "hard" => Role::Bot(Level::Hard),
        _ => return None,
    })
}

fn mode_name(mode: MatchMode) -> &'static str {
    match mode {
        MatchMode::Elimination => "elim",
        MatchMode::LootDeathmatch => "loot",
        MatchMode::LoadoutDeathmatch => "loadout",
    }
}

fn parse_mode(text: &str) -> Option<MatchMode> {
    Some(match text {
        "elim" => MatchMode::Elimination,
        "loot" => MatchMode::LootDeathmatch,
        "loadout" => MatchMode::LoadoutDeathmatch,
        _ => return None,
    })
}

fn encode_rules(rules: MatchRules) -> String {
    let pm = match rules.play_mode {
        PlayMode::TeamDeathmatch => "tdm",
        PlayMode::ControlPoint => "cp",
        PlayMode::Survival => "survival",
        PlayMode::Legacy => "legacy",
    };
    let tp = match rules.team_preset {
        TeamPreset::Solo => "solo",
        TeamPreset::Duo => "duo",
        TeamPreset::Squad => "squad",
        TeamPreset::Custom => "custom",
    };
    let throw = match rules.human_throwable {
        GrenadeKind::Frag => "frag",
        GrenadeKind::Smoke => "smoke",
        GrenadeKind::Incendiary => "fire",
    };
    let teams: Vec<String> = rules.teams.iter().map(u8::to_string).collect();
    format!(
        "rules {pm} {tp} {} {throw} {} {}\n",
        rules.zone_count.clamp(1, 3),
        teams.join(","),
        rules.spawn_point_count.clamp(4, 16)
    )
}

fn decode_rules(line: &str) -> Option<MatchRules> {
    let mut parts = line.split_ascii_whitespace();
    if parts.next()? != "rules" {
        return None;
    }
    let play_mode = match parts.next()? {
        "tdm" => PlayMode::TeamDeathmatch,
        "cp" => PlayMode::ControlPoint,
        "survival" => PlayMode::Survival,
        "legacy" => PlayMode::Legacy,
        _ => return None,
    };
    let team_preset = match parts.next()? {
        "solo" => TeamPreset::Solo,
        "duo" | "versus" => TeamPreset::Duo,
        "squad" => TeamPreset::Squad,
        "custom" => TeamPreset::Custom,
        _ => return None,
    };
    let zone_count = parts.next()?.parse::<u8>().ok()?.clamp(1, 3);
    let human_throwable = match parts.next()? {
        "frag" => GrenadeKind::Frag,
        "smoke" => GrenadeKind::Smoke,
        "fire" => GrenadeKind::Incendiary,
        _ => return None,
    };
    let mut teams = std::array::from_fn(|i| i as u8);
    if let Some(team_csv) = parts.next() {
        for (i, tok) in team_csv.split(',').take(MAX_SLOTS).enumerate() {
            if let Ok(v) = tok.parse::<u8>() {
                teams[i] = v.min((MAX_SLOTS - 1) as u8);
            }
        }
    }
    let mut spawn_point_count = 8u8;
    if let Some(spc) = parts.next() {
        spawn_point_count = spc.parse::<u8>().ok()?.clamp(4, 16);
    }
    if parts.next().is_some() {
        return None;
    }
    Some(MatchRules {
        play_mode,
        team_preset,
        teams,
        zone_count,
        human_throwable,
        spawn_point_count,
    })
}

fn encode(setup: Setup) -> String {
    let fog = if setup.fog_of_war { "on" } else { "off" };
    let cfg = setup.config;
    let mut out = format!(
        "arena-v5\n{}\n{}\nfog {fog}\nmode {} {} {} {} {:x}\n",
        setup.seed,
        setup.board.encode(),
        mode_name(cfg.mode),
        cfg.target_kills,
        cfg.crate_interval,
        cfg.crate_count,
        cfg.crate_pool,
    );
    for slot in setup.slots {
        let armor_suffix = if slot.armor != ArmorLevel::None {
            format!(" {}", slot.armor.tier())
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{} {} {} {}{}\n",
            role_name(slot.role),
            weapon_id(slot.weapon),
            slot.tile.x,
            slot.tile.y,
            armor_suffix,
        ));
    }
    if setup.rules != MatchRules::legacy(&setup.slots, setup.config) {
        out.push_str(&encode_rules(setup.rules));
    }
    out
}

fn decode(text: &str) -> Option<Setup> {
    let mut lines = text.lines();
    let version = lines.next()?;
    let seed = lines.next()?.parse().ok()?;
    let (board, fog_of_war, slot_lines, config) = match version {
        "arena-v1" => (Board::generate(seed), false, 4, MatchConfig::default()),
        "arena-v2" => (Board::decode(lines.next()?)?, false, 4, MatchConfig::default()),
        "arena-v3" => {
            let board = Board::decode(lines.next()?)?;
            let fog_of_war = match lines.next()? {
                "fog on" => true,
                "fog off" => false,
                _ => return None,
            };
            (board, fog_of_war, 4, MatchConfig::default())
        }
        "arena-v4" => {
            let board = Board::decode(lines.next()?)?;
            let fog_of_war = match lines.next()? {
                "fog on" => true,
                "fog off" => false,
                _ => return None,
            };
            (board, fog_of_war, MAX_SLOTS, MatchConfig::default())
        }
        "arena-v5" => {
            let board = Board::decode(lines.next()?)?;
            let fog_of_war = match lines.next()? {
                "fog on" => true,
                "fog off" => false,
                _ => return None,
            };
            let mode_line = lines.next()?;
            let mut mp = mode_line.split_ascii_whitespace();
            if mp.next()? != "mode" {
                return None;
            }
            let mode = parse_mode(mp.next()?)?;
            let target_kills: u16 = mp.next()?.parse().ok()?;
            let crate_interval: u16 = mp.next()?.parse().ok()?;
            let crate_count: u8 = mp.next()?.parse().ok()?;
            let crate_pool = u64::from_str_radix(mp.next()?, 16).ok()?;
            if mp.next().is_some() {
                return None;
            }
            let pool = if crate_pool == 0 {
                default_crate_pool()
            } else {
                crate_pool
            };
            (
                board,
                fog_of_war,
                MAX_SLOTS,
                MatchConfig {
                    mode,
                    target_kills: target_kills.clamp(10, 500),
                    crate_interval: crate_interval.clamp(5, 60),
                    crate_count: crate_count.clamp(1, 8),
                    crate_pool: pool,
                },
            )
        }
        _ => return None,
    };

    let mut slots: [Slot; MAX_SLOTS] =
        std::array::from_fn(|i| Slot::empty(cell(board.corner(i % 4))));
    let mut rules_line: Option<String> = None;
    for (i, slot) in slots.iter_mut().enumerate().take(slot_lines) {
        let Some(line) = lines.next() else {
            if version == "arena-v5" && i >= 2 || version=="arena-v4" && i==32 {
                break;
            }
            return None;
        };
        if version == "arena-v5" && line.starts_with("rules ") {
            rules_line = Some(line.to_owned());
            break;
        }
        let mut parts = line.split_ascii_whitespace();
        let role_str = parts.next()?;
        let id = parts.next()?;
        let role = parse_role(role_str)?;
        let weapon = WeaponKind::ALL
            .into_iter()
            .find(|&k| !id.is_empty() && weapon_id(k) == id)?;
        let (tile, armor) = if matches!(version, "arena-v4" | "arena-v5") {
            let x: i32 = parts.next()?.parse().ok()?;
            let y: i32 = parts.next()?.parse().ok()?;
            let tile = ivec2(x, y);
            if !board.in_bounds(tile) || (role != Role::Empty && board.wall(tile)) {
                return None;
            }
            let armor = match parts.next() {
                Some(tok) => {
                    let tier: u8 = tok.parse().ok()?;
                    if tier > 3 {
                        return None;
                    }
                    ArmorLevel::from_u8(tier)
                }
                None => ArmorLevel::None,
            };
            (tile, armor)
        } else {
            (cell(board.corner(i % 4)), ArmorLevel::None)
        };
        if parts.next().is_some() {
            return None;
        }
        *slot = Slot {
            role,
            weapon,
            tile,
            armor,
        };
    }
    if let Some(extra) = lines.next() {
        if version == "arena-v5" && rules_line.is_none() && extra.starts_with("rules ") {
            rules_line = Some(extra.to_owned());
        } else {
            return None;
        }
    }
    if lines.next().is_some() || slots.iter().filter(|s| s.role == Role::Human).count() > 1 {
        return None;
    }
    let rules = if let Some(rl) = rules_line {
        decode_rules(&rl)?
    } else {
        MatchRules::legacy(&slots, config)
    };
    Some(Setup {
        seed,
        slots,
        board,
        fog_of_war,
        config,
        rules,
    })
}

pub(crate) fn save(slot: usize, setup: Setup) -> io::Result<()> {
    let encoded = encode(setup);
    write_atomic(&path(slot), &encoded)?;
    if let Some(wp) = workspace_preset_path(slot) {
        let _ = write_atomic(&wp, &encoded);
    }
    Ok(())
}

pub(crate) fn load(slot: usize) -> io::Result<Setup> {
    if let Ok(raw) = fs::read_to_string(path(slot))
        && let Some(s) = decode(&raw)
    {
        return Ok(s);
    }
    if let Some(wp) = workspace_preset_path(slot)
        && let Ok(raw) = fs::read_to_string(wp)
        && let Some(s) = decode(&raw)
    {
        return Ok(s);
    }
    if let Some(raw) = crate::balance::embedded_preset(slot)
        && let Some(s) = decode(raw)
    {
        return Ok(s);
    }
    Err(io::Error::new(
        ErrorKind::InvalidData,
        "invalid or unavailable deployment",
    ))
}

pub(crate) fn clear(slot: usize) -> io::Result<()> {
    for p in std::iter::once(path(slot)).chain(workspace_preset_path(slot)) {
        match fs::remove_file(p) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub(crate) fn metadata(slot: usize) -> Option<(Setup, String)> {
    for p in std::iter::once(path(slot)).chain(workspace_preset_path(slot)) {
        if let Ok(raw) = fs::read_to_string(&p)
            && let Some(setup) = decode(&raw)
        {
            let stamp = fs::metadata(&p)
                .ok()
                .and_then(|m| m.modified().ok())
                .map_or_else(|| "--".to_owned(), format_timestamp);
            return Some((setup, stamp));
        }
    }
    let raw = crate::balance::embedded_preset(slot)?;
    let setup = decode(raw)?;
    Some((setup, "内置预设".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::super::board::CellKind;
    use super::*;

    #[test]
    fn versioned_deployments_keep_equipment_and_reject_incomplete_slots() {
        let text = "arena-v1\n18446744073709551615\nplayer pistols/pistol\nhard carbine\nempty dagger\nmedium shotguns/missing\n";
        assert!(decode(text).is_none());
        let valid = text.replace("shotguns/missing", "shotgun");
        let mut setup = decode(&valid).unwrap();
        setup.config.crate_pool |=
            super::super::combat::excluded_part(crate::attachments::AttachmentKind::Scope8);
        let s = setup.board.side() as i32;
        let tile = (0..s * s)
            .map(|n| crate::sim_math::ivec2(n % s, n / s))
            .find(|&p| setup.board.wall(p))
            .unwrap();
        assert!(setup.board.paint(tile, false));
        assert!(decode(&encode(setup)) == Some(setup));
        assert!(decode(&valid.replace("hard ", "player ")).is_none());
        assert!(decode(&valid[..valid.rfind("medium").unwrap()]).is_none());
    }

    #[test]
    fn fog_setting_round_trips_and_v2_remains_compatible() {
        let board = Board::generate(42);
        let slots32 = std::array::from_fn(|i| Slot {
            role: if i < 4 {
                Role::Bot(Level::Medium)
            } else {
                Role::Empty
            },
            weapon: WeaponKind::Carbine,
            tile: cell(board.corner(i % 4)),
            armor: ArmorLevel::None,
        });
        let cfg32 = MatchConfig::default();
        let mut setup = Setup {
            seed: 42,
            board,
            slots: slots32,
            fog_of_war: true,
            config: cfg32,
            rules: MatchRules::legacy(&slots32, cfg32),
        };
        setup.slots[0].role = Role::Human;
        let encoded_on = encode(setup);
        assert!(encoded_on.starts_with("arena-v5\n"));
        assert!(decode(&encoded_on) == Some(setup));

        setup.fog_of_war = false;
        let encoded_off = encode(setup);
        assert!(decode(&encoded_off) == Some(setup));

        let v3_sample = format!(
            "arena-v3\n42\n{}\nfog on\nplayer carbine\nmedium carbine\nmedium carbine\nmedium carbine\n",
            setup.board.encode()
        );
        let decoded_v3 = decode(&v3_sample).unwrap();
        assert!(decoded_v3.fog_of_war);
        assert!(decode(&v3_sample.replace("fog on\n", "fog maybe\n")).is_none());
    }

    #[test]
    fn v4_preserves_custom_shape_obstacles_and_eight_spawns() {
        let mut board = Board::blank();
        board.set_cell(ivec2(0, 0), CellKind::Void);
        board.set_cell(ivec2(1, 0), CellKind::Boundary);
        board.set_cell(ivec2(5, 5), CellKind::StoneLow);
        board.set_cell(ivec2(6, 5), CellKind::WoodLow);
        board.set_cell(ivec2(7, 5), CellKind::WoodHigh);
        let spawns = [
            ivec2(3, 3),
            ivec2(16, 3),
            ivec2(3, 16),
            ivec2(16, 16),
            ivec2(10, 4),
            ivec2(10, 15),
        ];
        let mut slots: [Slot; MAX_SLOTS] =
            std::array::from_fn(|i| Slot::empty(cell(board.corner(i % 4))));
        for (i, &tile) in spawns.iter().enumerate() {
            slots[i] = Slot {
                role: if i == 0 {
                    Role::Human
                } else {
                    Role::Bot(Level::Hard)
                },
                weapon: WeaponKind::Shotgun,
                tile,
                armor: if i == 0 {
                    ArmorLevel::Lv3
                } else {
                    ArmorLevel::None
                },
            };
        }
        let config = MatchConfig {
            mode: MatchMode::LootDeathmatch,
            target_kills: 150,
            crate_interval: 20,
            crate_count: 4,
            crate_pool: default_crate_pool(),
        };
        let setup = Setup {
            seed: 99,
            board,
            slots,
            fog_of_war: true,
            config,
            rules: MatchRules::legacy(&slots, config),
        };
        let encoded = encode(setup);
        assert!(encoded.starts_with("arena-v5\n"));
        assert!(decode(&encoded) == Some(setup));
    }

    #[test]
    fn author_role_round_trips_in_preset() {
        let board = Board::blank();
        let t0 = cell(board.corner(0));
        let t1 = cell(board.corner(3));
        let mut slots: [Slot; MAX_SLOTS] =
            std::array::from_fn(|i| Slot::empty(cell(board.corner(i % 4))));
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: t0,
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Author("baseline"),
            weapon: WeaponKind::Shotgun,
            tile: t1,
            armor: ArmorLevel::Lv2,
        };
        let config = MatchConfig::default();
        let setup = Setup {
            seed: 7,
            board,
            slots,
            fog_of_war: true,
            config,
            rules: MatchRules::legacy(&slots, config),
        };
        let encoded = encode(setup);
        let expected_line = format!("bot:baseline shotgun {} {} 2\n", t1.x, t1.y);
        assert!(encoded.contains(&expected_line));
        assert!(decode(&encoded) == Some(setup));
    }

    #[test]
    fn ruins_valley_saves() {
        use crate::editor::{delta, ruins::Ruin};
        for (board, expected, tile) in [
            (delta::legacy_board(), None, crate::sim_math::ivec2(56,93)),
            (Ruin::Delta.board(), Some(Ruin::Delta), Ruin::Delta.points(2)[0]),
        ] {
            let mut slots = [Slot::empty(tile); MAX_SLOTS];
            slots[0].role = Role::Human;
            let config = MatchConfig::default();
            let setup = Setup {
                seed: 42, board, slots, fog_of_war: true, config,
                rules: MatchRules::legacy(&slots, config),
            };
            let saved = encode(setup);
            let loaded = decode(&saved).unwrap();
            assert!(setup == loaded);
            assert_eq!(Ruin::identify(&loaded.board), expected);
            println!("SAVE {} bytes {}", board.side(), saved.len());
        }
    }
}
