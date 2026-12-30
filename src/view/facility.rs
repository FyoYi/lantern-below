use super::*;
use crate::editor::combat::{
    DropItem,
    facility::{CLASSIC_LINE, Facility, MARKS, NAMES, datum, dock},
};
use crate::grenade::SlotItem;
const COLORS: [Color; 5] = [
    color_u8!(99, 220, 188, 255),
    color_u8!(245, 191, 99, 255),
    color_u8!(151, 158, 255, 255),
    color_u8!(247, 133, 108, 255),
    color_u8!(118, 198, 245, 255),
];
fn nav(i: usize, map: bool) -> Rect {
    if map {
        let base = atlas::TRAIN;
        let step = base.w / 44.0;
        let (x, y, w, h) = [
            (0., 0., 22., 14.),
            (22., 0., 22., 27.),
            (0., 14., 19., 13.),
            (0., 27., 22., 17.),
            (22., 27., 22., 17.),
        ][i];
        Rect::new(base.x + x * step, base.y + y * step, w * step - 2., h * step - 2.)
    } else {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        Rect::new(362. + col * 56., 19. + row * 17., 52., 15.)
    }
}
fn west_entry() -> Rect {
    let base = atlas::TRAIN;
    let step = base.w / 44.0;
    Rect::new(base.x + 19. * step, base.y + 14. * step, 3. * step, 13. * step)
}
fn lane() -> Rect {
    let base = atlas::TRAIN;
    let step = base.w / 44.0;
    Rect::new(base.x + 23. * step, base.y + 27. * step, 3. * step, 10. * step)
}
fn option(i: usize) -> Rect {
    match i {
        8 => Rect::new(362., 241., 22., 15.),
        9 => Rect::new(448., 241., 22., 15.),
        6 | 7 => Rect::new(362., 204. + (i - 6) as f32 * 17., 108., 14.5),
        _ => Rect::new(362., 88. + i as f32 * 16.5, 108., 14.5),
    }
}
fn choices(d: &Facility) -> Vec<String> {
    let e = &d.ear;
    match d.room {
        0 => vec![
            "补满弹药".into(),
            "清空背包".into(),
            "满血满甲".into(),
            "一键满配".into(),
        ],
        1 => vec![
            format!("远射甲 {}", d.tier),
            if d.breakable {
                "可击碎"
            } else {
                "自动补甲"
            }
            .into(),
            "清零统计".into(),
            "标靶控制".into(),
            format!(
                "< {} px",
                MARKS[(d.station + MARKS.len() - 1) % MARKS.len()]
            ),
            format!("{} px >", MARKS[(d.station + 1) % MARKS.len()]),
        ],
        2 => vec![
            ["步行", "奔跑", "落地", "开火换弹", "随机混合"][e.mode].into(),
            format!("声源 {}", 1 + e.two as u8),
            if e.blind { "盲听" } else { "波纹提示" }.into(),
        ],
        3 => vec![
            format!("靶机 {}", d.count),
            ["慢走", "巡逻", "急停"][d.pace].into(),
            format!("护甲 {}", d.vest),
            if d.fog { "迷雾开" } else { "迷雾关" }.into(),
            if d.steps { "脚步开" } else { "脚步关" }.into(),
            ["不反击", "空包弹", "实弹"][d.counter].into(),
        ],
        _ => vec!["复原木障".into()],
    }
}
pub fn hit(d: &Facility, p: Vec2, map: bool) -> Option<(bool, usize)> {
    if !map {
        return None;
    }
    let a = atlas::bounds(atlas::TRAIN);
    let p = if atlas::TRAIN.contains(p) {
        atlas::TRAIN.point() + (p - a.point()) * atlas::TRAIN.w / a.w
    } else {
        p
    };
    if lane().contains(p) || west_entry().contains(p) {
        return Some((true, 1));
    }
    (0..5)
        .find(|&i| nav(i, true).contains(p) || nav(i, false).contains(p))
        .map(|i| (true, i))
        .or_else(|| {
            (0..choices(d).len())
                .chain(6..10)
                .find(|&i| option(i).contains(p))
                .map(|i| (false, i))
        })
}
/// Return true when the camera needs to snap and the held map key must be latched.
pub fn activate(game: &mut Game, nav: bool, i: usize, open: &mut bool) -> bool {
    if !*open || game.drill().is_none() {
        return false;
    }
    let moved = nav || (game.drill().unwrap().room == 1 && matches!(i, 4 | 5));
    if nav {
        game.teleport(i)
    } else {
        game.exercise_action(i)
    }
    if moved {
        *open = false;
    }
    moved
}
fn chip(r: Rect, s: &str, c: Color, p: Vec2) {
    let hover = r.contains(p);
    draw_flat_panel(
        r,
        if hover { SURFACE_HOVER } else { SURFACE_2 },
        if hover { c } else { BORDER_SUBTLE },
    );
    let scale = ((r.w - 6.) / width(s, 1.).max(1.)).min(if r.h > 20. { 0.90 } else { 0.68 });
    let th = crate::pixel_text::height(s, scale);
    label(
        s,
        (r.x + (r.w - width(s, scale)) * 0.5).round(),
        (r.y + (r.h - th) * 0.5).round(),
        scale,
        if hover { TEXT_PRIMARY } else { c },
    );
}
pub(super) fn seen(game: &Game, pos: Vec2) -> bool {
    if game.dev_overlay.disable_player_fog {
        return true;
    }
    let b = game.battle.as_ref().unwrap();
    game.fog.as_ref().is_some_and(|fog| {
        if fog.fog_enabled() {
            fog.can_see_point(&b.board, pos)
        } else {
            fog.smoke_clear(pos)
        }
    })
}
fn mini() -> Rect {
    Rect::new(2., 2., 62., 62.)
}
fn room_name(i: usize, lang: Language) -> &'static str {
    match lang {
        Language::English => ["Armory", "Range", "Sound Lab", "Arena", "Gadgets"][i.min(4)],
        Language::SimplifiedChinese => NAMES[i.min(4)],
    }
}
fn choices_lang(d: &Facility, lang: Language) -> Vec<String> {
    let e = &d.ear;
    let en = matches!(lang, Language::English);
    if !en {
        return choices(d);
    }
    match d.room {
        0 => vec![
            "Refill Ammo".into(),
            "Clear Bag".into(),
            "Full HP/Armor".into(),
            "Auto-Kit".into(),
        ],
        1 => vec![
            format!("Range Vest {}", d.tier),
            if d.breakable { "Breakable" } else { "Auto-Repair" }.into(),
            "Reset Stats".into(),
            "Target Ctrl".into(),
            format!("< {} px", MARKS[(d.station + MARKS.len() - 1) % MARKS.len()]),
            format!("{} px >", MARKS[(d.station + 1) % MARKS.len()]),
        ],
        2 => vec![
            ["Walk", "Run", "Land", "Fire/Reload", "Mixed"][e.mode].into(),
            format!("Sources {}", 1 + e.two as u8),
            if e.blind { "Blind" } else { "Ripple Hint" }.into(),
        ],
        3 => vec![
            format!("Bots {}", d.count),
            ["Slow", "Patrol", "Peeks"][d.pace].into(),
            format!("Armor {}", d.vest),
            if d.fog { "Fog ON" } else { "Fog OFF" }.into(),
            if d.steps { "Steps ON" } else { "Steps OFF" }.into(),
            ["No Fire", "Blanks", "Live"][d.counter].into(),
        ],
        _ => vec!["Restore Wood".into()],
    }
}
fn plan(game: &Game, map: bool, lang: Language) {
    let view_rect = if map { atlas::TRAIN } else { mini() };
    let frame = Rect::new(
        view_rect.x - 1.0,
        view_rect.y - 1.0,
        view_rect.w + 2.0,
        view_rect.h + 2.0,
    );
    if !map {
        draw_flat_panel(frame, SURFACE_1, BORDER_SUBTLE);
    }
    let r = if map {
        atlas::clip(Some(view_rect));
        atlas::bounds(view_rect)
    } else {
        let (origin, full_extent) =
            super::local_minimap_window(44, game.player.pos, view_rect);
        atlas::clip(Some(view_rect));
        Rect::new(origin.x, origin.y, full_extent, full_extent)
    };
    let scale = r.w / 44.;
    let b = game.battle.as_ref().unwrap();
    rect(
        r.x,
        r.y,
        r.w,
        r.h,
        if map {
            SURFACE_0
        } else {
            with_alpha(SURFACE_0, 0.84)
        },
    );
    let base_step = atlas::TRAIN.w / 44.0;
    for i in 0..5 {
        let z = nav(i, true);
        let a = r.point() + (z.point() - atlas::TRAIN.point()) * (scale / base_step);
        rect(
            a.x,
            a.y,
            z.w * (scale / base_step),
            z.h * (scale / base_step),
            with_alpha(COLORS[i], if map { 0.30 } else { 0.16 }),
        );
    }
    let z = west_entry();
    let a = r.point() + (z.point() - atlas::TRAIN.point()) * (scale / base_step);
    rect(
        a.x,
        a.y,
        z.w * (scale / base_step),
        z.h * (scale / base_step),
        with_alpha(COLORS[1], if map { 0.30 } else { 0.16 }),
    );
    if map {
        let z = lane();
        let q = r.point() + (z.point() - atlas::TRAIN.point()) * (scale / base_step);
        rect(
            q.x,
            q.y,
            z.w * (scale / base_step),
            z.h * (scale / base_step),
            with_alpha(GOLD, 0.65),
        );
    }
    for y in 0..44 {
        for x in 0..44 {
            let t = ivec2(x, y);
            let k = b.board.cell_kind(t);
            if k.is_solid() {
                let a = r.point() + t.as_vec2() * scale;
                rect(
                    a.x,
                    a.y,
                    scale,
                    scale,
                    if b.board.glass(t) {
                        AQUA
                    } else if k.destructible() {
                        GOLD
                    } else {
                        MUTED
                    },
                );
            }
        }
    }
    let at = |p: Vec2| r.point() + p * (scale / 32.);
    for f in b
        .fighters
        .iter()
        .skip(1)
        .flatten()
        .filter(|f| f.hp > 0. && seen(game, f.pos))
    {
        let p = at(f.pos);
        let rad = if map { 2.4 } else { 1.8 };
        draw_circle(p.x, p.y, rad + 0.9, color_u8!(10, 14, 20, 235));
        draw_circle(p.x, p.y, rad, CORAL);
    }
    for target in game
        .drill()
        .unwrap()
        .plates
        .iter()
        .filter(|t| t.knocked_at.is_none() && seen(game, t.pos))
    {
        let p = at(target.pos);
        draw_circle(p.x, p.y, if map { 1.4 } else { 0.9 }, GOLD);
    }
    if map {
        for i in 0..5 {
            let rname = room_name(i, lang);
            let p = r.point()
                + (nav(i, true).center() - atlas::TRAIN.point()) * (scale / base_step)
                - Vec2::Y * 14.;
            let w = width(rname, 0.68);
            rect(p.x - w / 2. - 4., p.y - 6., w + 8., 12., PANEL);
            label(rname, p.x - w / 2., p.y - 3.5, 0.68, COLORS[i]);
        }
    }
    let p = at(game.player.pos);
    super::draw_map_player_arrow(p, game.player.aim, map);
    if map {
        atlas::marks(b, r.point(), r.w, None);
        atlas::clip(None);
        draw_hairline_rect(frame, BORDER_SUBTLE);
        atlas::legend(view_rect.x, 246.5, lang);
    } else {
        atlas::clip(None);
        atlas::marks_in_clip(b, r.point(), r.w, Some(view_rect), None);
        draw_hairline_rect(frame, BORDER_SUBTLE);
    }
}
pub fn hud(game: &Game, d: &Facility, p: Vec2, map: bool, _v: MapView, lang: Language) {
    if map {
        super::draw_unified_map_frame(
            lang.text("Training Base", "综合训练基地"),
            "44x44",
        );
        plan(game, true, lang);
        label(lang.text("TELEPORT", "区域传送"), 362., 6., 0.72, ACCENT_GOLD);
        for i in 0..5 {
            chip(nav(i, false), room_name(i, lang), COLORS[i], p);
        }
        label(room_name(d.room, lang), 362., 75., 0.72, COLORS[d.room]);
        for (i, s) in choices_lang(d, lang).iter().enumerate() {
            chip(option(i), s, COLORS[d.room], p);
        }
        label(lang.text("ASSISTS", "训练辅助"), 362., 192., 0.70, ACCENT_GOLD);
        for (i, on, name) in [
            (6, d.ammo, lang.text("Inf Ammo", "无限子弹")),
            (7, d.throws, lang.text("Inf Throw", "无限投掷物")),
        ] {
            let r = option(i);
            chip(
                r,
                &format!(
                    "{} {}",
                    name,
                    if on {
                        lang.text("ON", "开")
                    } else {
                        lang.text("OFF", "关")
                    }
                ),
                if on { ACCENT_GOLD } else { TEXT_SECONDARY },
                p,
            );
        }
        // Quick Weapon Switcher: cycle through all 20 weapons from any zone
        chip(option(8), "<", ACCENT_GOLD, p);
        chip(option(9), ">", ACCENT_GOLD, p);
        let mid_r = Rect::new(386., 241., 60., 15.);
        draw_flat_panel(mid_r, SURFACE_1, BORDER_SUBTLE);
        let cur_w = game
            .player
            .weapon
            .map(|w| game.player.profiles.name(w, lang))
            .unwrap_or(lang.text("Weapon", "快捷换枪"));
        let ws = ((mid_r.w - 4.) / width(cur_w, 1.).max(1.)).min(0.60);
        let wth = crate::pixel_text::height(cur_w, ws);
        label(
            cur_w,
            (mid_r.x + (mid_r.w - width(cur_w, ws)) * 0.5).round(),
            (mid_r.y + (mid_r.h - wth) * 0.5).round(),
            ws,
            TEXT_PRIMARY,
        );
        return;
    }
    plan(game, false, lang);
    // Unified light-frosted top-left zone pill matching Survival/Custom `ALIVE` box.
    let zone_txt = room_name(d.room, lang);
    let sc = 0.64;
    let th = crate::pixel_text::height("A", sc);
    let zw = (width(zone_txt, sc) + 8.0).ceil();
    let zr = Rect::new(68.0, 1.0, zw, 14.0);
    draw_flat_panel(zr, color_u8!(238, 243, 248, 168), color_u8!(38, 48, 60, 140));
    label(
        zone_txt,
        (zr.x + 4.0).round(),
        (zr.y + (zr.h - th) * 0.5).round(),
        sc,
        color_u8!(22, 28, 36, 245),
    );
    let msg = match d.room {
        2 if d.feedback > 0. => match lang {
            Language::English => format!("CLEAR  {:.1}s  STREAK {}", d.split, d.clears),
            Language::SimplifiedChinese => format!("击杀清点  {:.1}s  连清 {}", d.split, d.clears),
        },
        3 if d.retreat > 0. => lang.text("LOW HP RETREAT · RESET", "失血撤退 · 已重置状态").into(),
        1 if d.flight.id != 0
            && (game.player.pos.x - datum().x).abs() < 32.
            && game.player.pos.y - datum().y > 300.
            && (d.flight.pending || d.flight.distance > 250.) =>
        {
            if d.flight.pending {
                lang.text("IN FLIGHT", "飞行中").into()
            } else if d.flight.raw == 0 {
                format!("{}  {:.0} px", lang.text("MISS", "未中"), d.flight.distance)
            } else {
                format!(
                    "{}  {:.0} px   -{:.1}",
                    lang.text("HIT", "命中"),
                    d.flight.distance,
                    d.flight.hp as f32 / 100.
                )
            }
        }
        _ => return,
    };
    let mw = (width(&msg, sc) + 8.0).ceil();
    let mr = Rect::new(zr.right() + 4.0, 1.0, mw, 14.0);
    draw_flat_panel(mr, color_u8!(238, 243, 248, 168), color_u8!(38, 48, 60, 140));
    label(
        &msg,
        (mr.x + 4.0).round(),
        (mr.y + (mr.h - th) * 0.5).round(),
        sc,
        color_u8!(176, 114, 14, 250),
    );
}
pub fn floor(game: &Game, d: &Facility, visible: Rect, language: Language) {
    tiles(visible, language);
    // A subtle per-room tint, clipped to the visible world.
    let tint = Color {
        a: if d.room == 2 { 0.09 } else { 0.045 },
        ..COLORS[d.room]
    };
    rect(visible.x, visible.y, visible.w, visible.h, tint);
    for (x, y, en, zh) in [
        (20, 6, "> Range", "> 靶场"),
        (23, 6, "< Armory", "< 军械"),
        (3, 13, "Sound v", "暗室 v"),
        (3, 15, "Armory ^", "军械 ^"),
        (17, 23, "> Range", "> 靶场"),
        (20, 23, "< Sound", "< 暗室"),
        (9, 26, "Arena v", "赛场 v"),
        (8, 28, "Sound ^", "暗室 ^"),
        (39, 26, "Gadgets v", "道具 v"),
        (39, 28, "Range ^", "靶场 ^"),
        (20, 38, "> Gadgets", "> 道具"),
        (23, 38, "< Arena", "< 赛场"),
    ] {
        let p = crate::editor::board::center(ivec2(x, y));
        if visible.contains(p) {
            outlined_label(language.text(en, zh), p.x - 12., p.y, 0.65, IVORY)
        }
    }
    for i in 0..5 {
        let name = room_name(i, language);
        let p = match i {
            0 => vec2(296., 182.),
            3 => vec2(217., 985.),
            4 => vec2(932., 1210.),
            _ => dock(i) + vec2(-36., 35.),
        };
        if !visible.contains(p) {
            continue;
        }
        rect(p.x - 4., p.y - 4., 92., 19., INK);
        rect(p.x - 4., p.y - 4., 3., 19., COLORS[i]);
        let sc = (60. / width(name, 1.).max(1.)).min(0.9);
        label(name, p.x + 4., p.y, sc, COLORS[i]);
        label(">>", p.x + 65., p.y, 0.8, COLORS[i]);
    }
    if d.room == 0 {
        for &(p, item) in &d.racks {
            if !visible.contains(p) {
                continue;
            }
            let name = match item {
                DropItem::Slot(s) => match s.item {
                    SlotItem::Weapon(w) => game.player.profiles.name(w, language),
                    SlotItem::Throwable(g) => grenade_label(g, language),
                },
                DropItem::Armor(a) => a.level.short_label(),
                DropItem::Backpack(_) => language.text("Bag", "背包"),
                DropItem::Ammo { caliber, .. } => caliber.short_name(language),
                DropItem::Med(m, _) => m.localized(language),
                DropItem::Attachment(a) => a.short_name(language),
            };
            rect(p.x - 22., p.y - 11., 44., 23., color_u8!(22, 40, 52, 185));
            rect(p.x - 21., p.y - 12., 42., 20., PANEL);
            for x in [p.x - 20., p.x + 18.] {
                rect(x, p.y - 10., 2., 15., EDGE);
            }
            if matches!(item, DropItem::Armor(_)) {
                rect(p.x - 8., p.y + 4., 16., 3., MUTED);
                rect(p.x - 2., p.y - 10., 4., 15., EDGE);
            }
            for i in 0..9 {
                for j in 0..3 {
                    rect(
                        p.x - 18. + i as f32 * 4.,
                        p.y - 9. + j as f32 * 5.,
                        1.,
                        1.,
                        EDGE,
                    );
                }
            }
            let is_airdrop = matches!(
                item,
                DropItem::Slot(s)
                    if matches!(
                        s.item,
                        SlotItem::Weapon(
                            crate::weapon::WeaponKind::Groza
                                | crate::weapon::WeaponKind::Mk14
                                | crate::weapon::WeaponKind::Frost
                        )
                    )
            );
            rect(p.x - 18., p.y - 12., 36., 1., if is_airdrop { GOLD } else { IVORY });
            rect(p.x - 21., p.y + 8., 42., 1., if is_airdrop { GOLD } else { AQUA });
            let scale = (41. / width(name, 1.).max(1.)).min(0.62);
            outlined_label(
                name,
                p.x - width(name, scale) * 0.5,
                p.y + 12.,
                scale,
                if is_airdrop { GOLD } else { IVORY },
            );
        }
        for (x, y, en, zh) in [
            (46., 44., "Melee", "近战"),
            (238., 44., "Pistol / SMG", "手枪 / 冲锋枪"),
            (478., 44., "Shotguns", "霰弹枪"),
            (46., 102., "Assault Rifles", "突击步枪"),
            (302., 102., "DMRs", "射手步枪"),
            (494., 102., "Snipers / Bow", "狙击 / 弩"),
            (46., 214., "Ammo", "口径补给"),
            (370., 214., "Armor", "防护"),
            (534., 214., "Backpacks", "背包"),
            (86., 270., "Throwables", "投掷物"),
            (406., 270., "Medicine", "医疗补给"),
            (62., 326., "Muzzle", "枪口"),
            (374., 326., "Optics", "倍镜"),
            (62., 382., "Grip", "握把"),
            (296., 382., "Mag", "弹匣"),
            (452., 382., "Stock", "枪托"),
            (608., 382., "Rail", "下挂"),
        ] {
            outlined_label(language.text(en, zh), x, y, 0.70, AQUA)
        }
    }
    if d.room == 1 {
        let line = CLASSIC_LINE;
        for edge in LANE_EDGES {
            for offset in (0..270).step_by(12) {
                rect(line.x + edge, line.y - offset as f32, 1., 6., MUTED);
            }
        }
        for distance in TARGET_DISTANCES {
            let y = line.y - f32::from(distance);
            rect(line.x + 16., y + 2., 434., 1., EDGE);
            outlined_label(&distance.to_string(), line.x + 6., y - 9., 0.78, IVORY);
        }
        for (a, b) in d.plates.iter().filter_map(TrainingTarget::track) {
            rect(a.x - 3., a.y - 2., b.x - a.x + 6., 4., INK);
            rect(a.x, a.y - 1., b.x - a.x, 1., AQUA);
        }
        rect(line.x + 16., line.y, 434., 2., GOLD);
        outlined_label(language.text("Static Targets", "经典固定靶"), line.x + 114., line.y - 16., 0.8, IVORY);
        outlined_label(language.text("Moving", "移动靶"), line.x + 320., line.y - 16., 0.8, AQUA);
        for i in 0..4 {
            let x = 912. + 64. * i as f32;
            rect(x - 17., 550., 34., 17., INK);
            rect(x - 16., 550., 32., 14., EDGE);
            rect(x - 13., 565., 26., 1., [IVORY, AQUA, VIOLET, GOLD][i]);
            lamp(x, 493., [IVORY, AQUA, VIOLET, GOLD][i]);
        }
        for x in [768., 800.] {
            rect(x, 82., 1., 1056., with_alpha(GOLD, 0.55));
        }
        for y in [426., 438.] {
            rect(1008., y, 320., 3., INK);
            rect(1008., y, 320., 1., MUTED);
        }
        for x in (1008..1330).step_by(32) {
            rect(x as f32, 426., 3., 15., EDGE);
        }
        for (x, y, en, zh) in [
            (940., 583., "Armor Test", "四甲实测"),
            (1120., 458., "Tracking Target", "移动跟枪靶"),
            (806., 118., "Close", "近距"),
            (806., 380., "Mid", "中距"),
            (806., 648., "Firing Line", "射击区"),
            (806., 838., "Long Sniper", "远距狙击"),
            (810., 688., "Fire North", "向北射击"),
            (832., 235., "Static", "固定靶"),
            (1130., 581., "North · Classic ↑", "北侧  经典靶 ↑"),
        ] {
            let name = language.text(en, zh);
            rect(x - 4., y - 3., width(name, 0.78) + 9., 16., INK);
            outlined_label(name, x, y, 0.78, GOLD);
        }
        let p = datum();
        let top = p.y.max(visible.y);
        let bottom = (p.y + 1080.).min(visible.bottom());
        if visible.x > p.x + 140. || visible.right() < p.x - 56. || top >= bottom {
            return;
        }
        rect(p.x - 0.5, top, 1., bottom - top, GOLD);
        for n in std::iter::once(0).chain(MARKS) {
            let y = p.y + n as f32;
            if y < visible.y - 12. || y > visible.bottom() + 12. {
                continue;
            }
            rect(p.x - 14., y, 28., 0.7, GOLD);
            if n >= 850 {
                continue;
            }
            outlined_label(&format!("{n} px"), p.x + 18., y - 10., 0.68, GOLD)
        }
    }
}

#[test]
fn training_nav_hit_and_export() {
    use crate::{arena::Map, profile::Profile};
    let p = Profile::factory();
    let mut game = Game::with_tuning(Map::Training, p.tuning, p.targets, p.weapons);
    assert_eq!(
        hit(game.drill().unwrap(), lane().center(), true),
        Some((true, 1))
    );
    assert_eq!(
        hit(game.drill().unwrap(), west_entry().center(), true),
        Some((true, 1))
    );
    assert_eq!(
        hit(game.drill().unwrap(), vec2(215., 52.), true),
        Some((true, 0))
    );
    let mut rooms = vec![];
    assert!(mini().x < 6. && mini().bottom() < 70.);
    for i in 0..5 {
        game.teleport(i);
        game.advance_frame(1. / 60., Default::default(), |_| {});
        let d = game.drill().unwrap();
        for map in [false, true] {
            let r = nav(i, map);
            assert_eq!(hit(d, r.center(), true), Some((true, i)));
            assert_eq!(hit(d, r.center(), false), None);
        }
        if i == 2 {
            let b = game.battle.as_ref().unwrap();
            assert!(!seen(&game, b.fighters[12].as_ref().unwrap().pos));
        }
        for j in (0..choices(d).len()).chain(6..8) {
            assert_eq!(hit(d, option(j).center(), true), Some((false, j)));
        }
        let b = game.battle.as_ref().unwrap();
        let points = b
            .fighters
            .iter()
            .flatten()
            .filter(|f| f.hp > 0.)
            .map(|f| [f.pos.x, f.pos.y])
            .chain(d.plates.iter().map(|t| [t.pos.x, t.pos.y]))
            .collect::<Vec<_>>();
        let paths = d
            .ear
            .paths
            .iter()
            .map(|p| p.iter().map(|v| [v.x, v.y]).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        rooms.push(
            serde_json::json!({"name":NAMES[i],"choices":choices(d),"actors":points,"paths":paths}),
        );
    }
    if let Some(path) = std::env::var_os("LANTERN_FACILITY_OUT") {
        let b = game.battle.as_ref().unwrap();
        let mut tiles = vec![];
        for x in 0..44 {
            for y in 0..44 {
                let k = b.board.cell_kind(ivec2(x, y)) as i32;
                if k != 0 {
                    tiles.push([x, y, k])
                }
            }
        }
        let racks = game
            .drill()
            .unwrap()
            .racks
            .iter()
            .map(|(p, _)| [p.x, p.y])
            .collect::<Vec<_>>();
        let data = serde_json::json!({"rooms":rooms,"tiles":tiles,"racks":racks,"marks":MARKS,"datum":[datum().x, datum().y]});
        std::fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
    }
}

use crate::editor::board::{CellKind, cell, center};
use crate::editor::combat::facility::zone;
fn hazard(x: f32, y: f32, w: i32) {
    rect(x, y, w as f32, 5., INK);
    for i in (0..w - 6).step_by(8) {
        for j in 0..5 {
            rect(x + (i + 4 - j) as f32, y + j as f32, 3., 1., GOLD);
        }
    }
}
fn lamp(x: f32, y: f32, c: Color) {
    for i in [5., 10., 16., 23.] {
        draw_circle(x, y, i, with_alpha(c, 0.045));
    }
    rect(x - 9., y - 2., 18., 5., INK);
    rect(x - 8., y - 1., 16., 3., c);
    rect(x - 6., y, 12., 1., WHITE);
}
fn tiles(v: Rect, language: Language) {
    let lo = cell(v.point()).max(IVec2::ZERO);
    let hi = cell(v.point() + v.size()).min(IVec2::splat(43));
    for j in lo.y..=hi.y {
        for i in lo.x..=hi.x {
            let t = ivec2(i, j);
            let room = zone(center(t));
            let (x, y) = ((i * 32) as f32, (j * 32) as f32);
            let n = (i * 131 + j * 73 + i * j * 19) % 31;
            let (r, g, b) = [
                (68, 91, 107),
                (52, 61, 73),
                (36, 40, 61),
                (95, 95, 91),
                (77, 89, 96),
            ][room];
            let k = (n % 7) as u8;
            rect(x, y, 32., 32., color_u8!(r + k, g + k, b + k, 255));
            let seam = color_u8!(5, 14, 24, 55);
            let light = color_u8!(191, 218, 224, 36);
            rect(x, y, 32., 1., seam);
            rect(x, y, 1., 32., seam);
            rect(x + 1., y + 1., 30., 1., light);
            match room {
                0 => {
                    for a in 0..4 {
                        rect(
                            x + 3. + ((n + a * 3) % 8) as f32,
                            y + 5. + a as f32 * 7.,
                            12. + (n % 10) as f32,
                            1.,
                            with_alpha(IVORY, 0.045),
                        );
                    }
                    for a in [3., 27.] {
                        rect(x + a, y + 3., 2., 2., seam);
                    }
                    if j == 9 {
                        rect(x, y + 16., 32., 6., EDGE);
                        rect(x, y + 18., 32., 1., GOLD);
                        if i % 4 == 1 {
                            lamp(x + 16., y + 18., GOLD);
                        }
                    }
                }
                1 => {
                    for a in 0..3 {
                        rect(x + 4. + 8. * a as f32, y + 27., 5., 1., seam);
                    }
                    if matches!(i, 26 | 40) {
                        rect(x, y, 2., 32., with_alpha(GOLD, 0.6));
                        if j % 4 == 0 {
                            rect(x - 1., y + 2., 4., 8., GOLD);
                            rect(x, y + 3., 2., 6., IVORY);
                        }
                    }
                    if matches!(i, 28 | 30 | 32 | 34) && (16..19).contains(&j) {
                        rect(x, y, 32., 32., with_alpha(GOLD, 0.07));
                        rect(x, y, 1., 32., GOLD);
                    }
                }
                2 => {
                    for a in [8., 16., 24.] {
                        rect(x + a, y, 1., 32., seam);
                        rect(x, y + a, 32., 1., seam);
                    }
                }
                _ => {
                    for a in 0..6 {
                        rect(
                            x + ((n * 7 + a * 17) % 30) as f32,
                            y + ((n * 11 + a * 7) % 30) as f32,
                            2.,
                            1.,
                            if a % 2 == 0 { light } else { seam },
                        );
                    }
                    if room == 3 && (j == 29 || j == 41) {
                        rect(x, y, 27., 2., GOLD);
                    }
                    if room == 4 && (29..=40).contains(&j) && (27..=37).contains(&i) {
                        if matches!(j, 29 | 40) {
                            hazard(x, y, 32);
                        }
                        if matches!(i, 27 | 37) {
                            rect(x + 14., y, 3., 26., GOLD);
                        }
                    }
                }
            }
            if (i == 22 && matches!(j, 6 | 7))
                || (i == 19 && matches!(j, 23 | 24))
                || (j == 14 && matches!(i, 3 | 4))
                || (j == 27 && matches!(i, 9 | 10 | 39 | 40))
                || (i == 22 && matches!(j, 38 | 39))
            {
                rect(x, y, 32., 32., EDGE);
                hazard(x, y, 32);
                lamp(x + 16., y + 26., AQUA);
            }
        }
    }
    for r in [32., 48., 52.] {
        draw_circle_lines(304., 656., r, 1.5, with_alpha(COLORS[2], 0.65));
    }
    for (x, y, en, zh) in [
        (120., 980., "A  01", "A  01"),
        (480., 980., "A  02", "A  02"),
        (120., 1220., "B  03", "B  03"),
        (480., 1220., "B  04", "B  04"),
        (995., 970., "Blast Test", "爆破试验"),
        (960., 1180., "Throw Line", "投掷线"),
        (830., 610., "Range <", "长道 <"),
        (1104., 608., "Track ^", "跟枪 ^"),
    ] {
        if v.contains(vec2(x, y)) {
            outlined_label(language.text(en, zh), x, y, 0.85, GOLD);
        }
    }
    for x in [952., 1008., 1064.] {
        rect(x, 1172., 48., 2., IVORY);
    }
    // Terminal and stacked supply bins are painted into the walkable rack pads.
    for (x, y) in [(48., 185.), (660., 219.)] {
        rect(x - 9., y - 8., 21., 18., PANEL);
        rect(x - 7., y - 6., 17., 12., EDGE);
        for a in 0..4 {
            rect(x - 5., y - 4. + a as f32 * 2., (4 + a * 2) as f32, 1., AQUA);
        }
        rect(x - 5., y + 7., 11., 1., GOLD);
    }
    for x in [424., 434.] {
        for y in [164., 173.] {
            rect(x, y, 10., 9., INK);
            rect(x + 1., y + 1., 8., 6., color_u8!(128, 137, 89, 255));
            rect(x + 2., y + 2., 6., 1., GOLD);
        }
    }
}
pub(super) fn wall(game: &Game, _: &Facility, t: IVec2, k: CellKind, hp: u16) {
    let x = t.x as f32 * 32.;
    let y = t.y as f32 * 32.;
    let board = &game.battle.as_ref().unwrap().board;
    let room = zone(center(t));
    if k.destructible() {
        barricade(t, k, hp, 0, game.time);
        hazard(x + 4., y + 18., 24);
        return;
    }
    if k == CellKind::StoneLow && t.x == 13 {
        rect(x, y, 32., 32., INK);
        for j in [1., 16.] {
            rect(x + 1., y + j, 30., 13., MUTED);
            rect(x + 1., y + j, 30., 2., IVORY);
            rect(x + 5., y + j + 6., 22., 3., EDGE);
        }
        return;
    }
    if k == CellKind::StoneLow {
        rect(x, y + 2., 32., 30., PANEL);
        if room == 4 {
            for a in [9., 23.] {
                draw_circle(x + a, y + 16., 8., INK);
                draw_circle(x + a, y + 15., 7., CORAL);
                draw_circle(x + a, y + 15., 5., GOLD);
                draw_circle(x + a, y + 15., 3., MUTED);
            }
        } else {
            for j in 0..3 {
                for i in 0..2 {
                    let a = x + 1. + i as f32 * 15.;
                    let b = y + 2. + j as f32 * 9.;
                    rect(a, b, 14., 8., color_u8!(162, 143, 103, 255));
                    rect(a + 2., b, 10., 2., GOLD);
                    rect(a + 4., b + 5., 7., 1., EDGE);
                }
            }
        }
        return;
    }
    if board.glass(t) {
        rect(x, y, 32., 32., color_u8!(89, 206, 230, 80));
        for a in [0., 28.] {
            rect(x + a, y, 4., 32., INK);
            rect(x + a + 1., y, 1., 32., AQUA);
        }
        for a in [0., 5.] {
            draw_line(
                x + 6.,
                y + 25. - a,
                x + 26.,
                y + 5. - a,
                2.,
                with_alpha(WHITE, 0.55),
            );
        }
        return;
    }
    let n = (t.x * 3 + t.y * 7) % 11;
    rect(x, y - 8., 32., 40., INK);
    rect(x + 1., y - 7., 30., 30., EDGE);
    rect(x + 1., y - 7., 30., 2., MUTED);
    rect(x + 1., y + 25., 30., 5., PANEL);
    rect(x + 2., y + 30., 28., 1., MUTED);
    if room == 2 && k != CellKind::Boundary {
        for i in 0..4 {
            for j in 0..4 {
                let p = vec2(x + 5. + i as f32 * 7., y - 2. + j as f32 * 7.);
                draw_poly(p.x, p.y, 4, 4., 0., PANEL);
                rect(p.x - 1., p.y - 2., 2., 1., COLORS[2]);
            }
        }
    } else {
        let steel = if k == CellKind::Boundary {
            color_u8!(92, 109, 123, 255)
        } else {
            color_u8!(77, 94, 111, 255)
        };
        rect(x + 3., y - 3., 26., 23., steel);
        rect(x + 4., y - 2., 24., 1., MUTED);
        for a in [4., 25.] {
            for b in [0., 16.] {
                rect(x + a, y + b, 2., 2., INK);
                rect(x + a, y + b, 1., 1., IVORY);
            }
        }
        match n {
            0 | 5 => {
                for a in 0..6 {
                    rect(x + 8., y + a as f32 * 3., 16., 2., PANEL);
                }
            }
            1 => {
                rect(x + 9., y, 14., 17., CORAL);
                rect(x + 15., y + 3., 2., 10., IVORY);
                rect(x + 11., y + 7., 10., 2., IVORY);
            }
            2 => {
                rect(x + 10., y + 3., 12., 10., INK);
                rect(x + 8., y + 2., 16., 5., IVORY);
                draw_circle(x + 16., y + 11., 3., AQUA);
            }
            3 | 7 => {
                for a in [0., 5., 10.] {
                    rect(x + 2., y + a, 28., 4., PANEL);
                    rect(x + 2., y + a, 28., 1., MUTED);
                }
            }
            4 => hazard(x + 4., y + 6., 24),
            _ => {
                rect(x + 14., y - 4., 4., 26., PANEL);
                rect(x + 15., y - 4., 1., 26., MUTED);
            }
        }
    }
    // Heavy corner shoes and reinforced door jambs sit entirely on solid tiles.
    if (t.x == 0 || t.x == 43) && (t.y % 6 == 0 || t.y == 43) {
        rect(x + 2., y - 5., 28., 32., MUTED);
        rect(x + 5., y - 4., 22., 28., EDGE);
        for a in [7., 21.] {
            rect(x + a, y - 3., 3., 27., INK);
        }
        hazard(x + 4., y + 17., 24);
    }
    if (t.x == 22 && matches!(t.y, 5 | 8))
        || (t.x == 19 && matches!(t.y, 22 | 25))
        || (t.y == 27 && matches!(t.x, 8 | 11 | 38 | 41))
        || (t.x == 22 && matches!(t.y, 37 | 40))
        || (t.y == 14 && matches!(t.x, 2 | 5))
    {
        rect(x + 2., y - 4., 28., 28., PANEL);
        hazard(x + 3., y - 3., 26);
        hazard(x + 3., y + 17., 26);
        lamp(x + 16., y + 9., AQUA);
        return;
    }
    if room == 3 && t.x == 6 {
        rect(x + 2., y - 4., 28., 24., PANEL);
        for a in 0..6 {
            let dx = a as f32 * 4.;
            draw_line(x + 4. + dx, y - 3., x + 8. + dx, y + 18., 1., MUTED);
        }
        for a in [0., 8., 16.] {
            rect(x + 1., y + a, 30., 2., MUTED);
        }
    }
    if room == 3 && t.x == 16 {
        rect(x + 2., y - 4., 28., 26., EDGE);
        for a in [3., 24.] {
            rect(x + a, y - 4., 4., 26., MUTED);
        }
        rect(x + 8., y + 4., 16., 4., INK);
        hazard(x + 4., y + 14., 24);
    }
    if matches!(t.x, 23 | 25) && (28..=35).contains(&t.y) {
        for n in [850, 950, 995, 1000, 1006, 1050] {
            let mark = 80 + n;
            if (mark + 8) / 32 == t.y && t.x == if n == 1000 { 23 } else { 25 } {
                let top = mark as f32 - if n == 1006 { 0. } else { 10. };
                rect(x + 1., top - 1., 30., 10., INK);
                label(&n.to_string(), x + 4., top, 0.86, GOLD);
            }
        }
        return;
    }
    if n % 3 == 0 {
        lamp(
            x + 16.,
            y + 25.,
            if room == 2 {
                COLORS[2]
            } else if n == 0 {
                GOLD
            } else {
                AQUA
            },
        );
    }
}

#[test]
fn training_map_scaled_input() {
    let p = crate::profile::Profile::factory();
    let mut game = Game::with_tuning(Map::Training, p.tuning, p.targets, p.weapons);
    for mode in crate::menu::config::ScaleMode::ALL {
        let (origin, scale) = crate::client_app::fit_viewport(mode, vec2(1366., 800.));
        for i in 0..5 {
            for r in [nav(i, true), nav(i, false)] {
                let mut open = true;
                let click = |pt: Vec2| ((origin + pt * scale).round() - origin) / scale;
                let (nav, j) = hit(game.drill().unwrap(), click(r.center()), open).unwrap();
                assert!(activate(&mut game, nav, j, &mut open));
                assert_eq!(game.player.pos, dock(i));
                assert!(!open);
                assert!(hit(game.drill().unwrap(), click(r.center()), open).is_none());
                for k in [6, 7] {
                    open = true;
                    let (nav, j) =
                        hit(game.drill().unwrap(), click(option(k).center()), open).unwrap();
                    assert!(!activate(&mut game, nav, j, &mut open));
                    assert!(open);
                }
            }
        }
    }
    assert!(!game.drill().unwrap().ammo && !game.drill().unwrap().throws);
}
