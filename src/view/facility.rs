use super::*;
use crate::editor::combat::{
    DropItem,
    facility::{Facility, MARKS, NAMES, datum, dock},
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
        let (x, y, w, h) = [
            (0., 0., 19., 14.),
            (19., 0., 25., 27.),
            (0., 14., 19., 13.),
            (0., 27., 22., 17.),
            (22., 27., 22., 17.),
        ][i];
        Rect::new(130. + x * 5., 18. + y * 5., w * 5. - 2., h * 5. - 2.)
    } else {
        Rect::new(5. + i as f32 * 58., 6., 56., 17.)
    }
}
fn lane() -> Rect {
    Rect::new(130. + 23. * 5., 18. + 27. * 5., 15., 50.)
}
fn option(i: usize) -> Rect {
    Rect::new(5. + i as f32 * 60., 30., 58., 16.)
}
fn choices(d: &Facility) -> Vec<String> {
    let e = &d.ear;
    match d.room {
        0 => vec!["补满弹药".into(), "清空背包".into(), "满血满甲".into()],
        1 => vec![
            format!("人偶甲 {}", d.tier),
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
    if map && lane().contains(p) {
        return Some((true, 1));
    }
    (0..5)
        .find(|&i| nav(i, map).contains(p))
        .map(|i| (true, i))
        .or_else(|| {
            if map {
                None
            } else {
                (0..choices(d).len())
                    .find(|&i| option(i).contains(p))
                    .map(|i| (false, i))
            }
        })
}
fn chip(r: Rect, s: &str, c: Color, p: Vec2) {
    draw_vgrad_rect(r, if r.contains(p) { EDGE } else { PANEL }, INK);
    draw_hairline_rect(r, c);
    let scale = ((r.w - 6.) / width(s, 1.).max(1.)).min(if r.h > 20. { 0.95 } else { 0.69 });
    label(
        s,
        r.x + (r.w - width(s, scale)) * 0.5,
        r.y + r.h * 0.5 - 4.,
        scale,
        c,
    );
}
pub fn hud(game: &Game, d: &Facility, p: Vec2, map: bool, v: MapView) {
    if map {
        rect(0., 0., WIDTH, HEIGHT, color_u8!(5, 12, 20, 214));
    }
    for i in 0..5 {
        chip(
            nav(i, map),
            NAMES[i],
            if d.room == i || map { COLORS[i] } else { IVORY },
            p,
        )
    }
    if map {
        let r = lane();
        rect(r.x, r.y, r.w, r.h, COLORS[1]);
        let pos = vec2(130., 18.) + game.player.pos * (5. / 32.);
        draw_circle(pos.x, pos.y, 3., GOLD);
        center_label("灯下综合训练基地  ·  点击区域直达", 244., 0.8, IVORY);
        return;
    }
    for (i, s) in choices(d).iter().enumerate() {
        chip(option(i), s, COLORS[d.room], p)
    }
    let mut lines = Vec::new();
    match d.room {
        0 => lines.push("F 取用 · I 附近列表 · M 导览".into()),
        1 => {
            let m = &d.meter;
            let dist = game.player.pos.distance(datum());
            lines.push(format!("人偶 {dist:.1} px · 向北对正金线"));
            let a = &d.flight;
            if a.id != 0 {
                if a.pending {
                    lines.push("飞行中".into());
                } else if a.raw == 0 {
                    lines.push(format!("未中人偶 · 飞行 {:.1} px", a.distance));
                } else {
                    lines.push(format!(
                        "飞行 {:.1} px · 原伤 {:.2}",
                        a.distance,
                        a.raw as f32 / 100.
                    ));
                    lines.push(format!("该发实扣 {:.2}", a.hp as f32 / 100.));
                }
            }
            let f = game.battle.as_ref().unwrap().fighters[1].as_ref().unwrap();
            lines.push(format!(
                "实伤 {:.2}  吸收 {:.2}  余甲 {:.2}",
                m.last as f32 / 100.,
                m.absorbed as f32 / 100.,
                f.armor.durability_units as f32 / 100.
            ));
            lines.push(format!(
                "DPS 1秒 {:.2}  5秒 {:.2}",
                m.dps(game.time, 1.),
                m.dps(game.time, 5.)
            ));
            lines.push(format!(
                "累计 {:.2}  命中 {}发  击杀 {}",
                m.total as f32 / 100.,
                m.hits,
                m.kills
            ));
            lines.push(format!(
                "TTK {}  破甲 {}",
                m.ttk
                    .map_or("—".into(), |(s, n)| format!("{s:.2}s / {n}发")),
                m.broken.map_or("—".into(), |n| format!("{n}发"))
            ));
        }
        2 => {
            let e = &d.ear;
            lines.push("指向声源按 V 判定 · 两人取最近".into());
            if e.reveal > 0. {
                for path in &e.paths {
                    for pair in path.windows(2) {
                        let a = v.screen_at(pair[0]);
                        let b = v.screen_at(pair[1]);
                        draw_line(a.x, a.y, b.x, b.y, 1.4, AQUA)
                    }
                    let x = v.screen_at(*path.last().unwrap());
                    draw_circle_lines(x.x, x.y, 6., 1.5, GOLD);
                }
                let x = v.screen_at(e.mark);
                draw_circle_lines(x.x, x.y, 4., 1., IVORY);
                lines.push(format!(
                    "{}  {:.1}px  {:.1}°",
                    e.grade(),
                    e.error,
                    e.degrees
                ));
            }
            if e.rounds > 0 {
                lines.push(format!(
                    "连胜 {}  平均 {:.1}px",
                    e.streak,
                    e.sum / e.rounds as f32
                ))
            }
        }
        3 if d.flash > 0. => lines.push(
            if d.counter == 1 {
                "空包弹 · 受到压制"
            } else {
                "实弹来袭"
            }
            .into(),
        ),
        4 => lines.push("木障每20秒复原 · 东侧跑道".into()),
        _ => {}
    }
    for (i, s) in lines.iter().enumerate() {
        let y = 51. + i as f32 * 12.;
        let scale = (143. / width(s, 1.).max(1.)).min(0.63);
        rect(5., y, 150., 12., color_u8!(8, 16, 24, 207));
        label(s, 9., y + 2., scale, IVORY)
    }
}
pub fn floor(game: &Game, d: &Facility, visible: Rect, language: Language) {
    // A subtle per-room tint, clipped to the visible world.
    let tint = Color {
        a: if d.room == 2 { 0.09 } else { 0.045 },
        ..COLORS[d.room]
    };
    rect(visible.x, visible.y, visible.w, visible.h, tint);
    for (x, y, s) in [
        (17, 6, "> 靶场"),
        (20, 6, "< 军械"),
        (3, 13, "暗室 v"),
        (3, 15, "军械 ^"),
        (17, 23, "> 靶场"),
        (20, 23, "< 暗室"),
        (9, 26, "赛场 v"),
        (9, 28, "暗室 ^"),
        (39, 26, "道具 v"),
        (39, 28, "靶场 ^"),
        (20, 38, "> 道具"),
        (23, 38, "< 赛场"),
    ] {
        let p = crate::editor::board::center(ivec2(x, y));
        if visible.contains(p) {
            outlined_label(s, p.x - 12., p.y, 0.65, IVORY)
        }
    }
    for (i, name) in NAMES.iter().enumerate() {
        let p = dock(i) + vec2(-36., 35.);
        if !visible.contains(p) {
            continue;
        }
        rect(p.x - 4., p.y - 4., 92., 19., INK);
        rect(p.x - 4., p.y - 4., 3., 19., COLORS[i]);
        label(name, p.x + 4., p.y, 0.9, COLORS[i]);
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
                DropItem::Backpack(_) => "背包",
                DropItem::Ammo { caliber, .. } => caliber.short_name(language),
                DropItem::Attachment(a) => a.short_name(language),
            };
            rect(p.x - 21., p.y - 10., 42., 18., PANEL);
            rect(p.x - 21., p.y + 8., 42., 1., AQUA);
            let scale = (42. / width(name, 1.).max(1.)).min(0.62);
            outlined_label(
                name,
                p.x - width(name, scale) * 0.5,
                p.y + 11.,
                scale,
                IVORY,
            );
        }
        for (x, y, s) in [
            (54., 55., "近战"),
            (209., 55., "手枪 / 冲锋"),
            (304., 55., "步枪 / 霰弹"),
            (414., 55., "狙击 / 弩"),
            (68., 132., "口径补给"),
            (372., 132., "防护"),
            (72., 204., "投掷物"),
            (372., 204., "背包"),
            (
                60.,
                300.,
                "枪口         倍镜                  握把      弹匣           枪托    下挂",
            ),
        ] {
            outlined_label(s, x, y, 0.72, AQUA)
        }
    }
    if d.room == 1 {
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
            outlined_label(
                &format!("{n} px"),
                p.x + if n == 1000 { -54. } else { 18. },
                y - 10.,
                0.68,
                GOLD,
            )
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
    let mut rooms = vec![];
    for i in 0..5 {
        game.teleport(i);
        game.advance_frame(1. / 60., Default::default(), |_| {});
        let d = game.drill().unwrap();
        for map in [false, true] {
            let r = nav(i, map);
            assert_eq!(hit(d, r.center(), map), Some((true, i)));
        }
        for j in 0..choices(d).len() {
            assert_eq!(hit(d, option(j).center(), false), Some((false, j)));
        }
        let b = game.battle.as_ref().unwrap();
        let points = b
            .fighters
            .iter()
            .flatten()
            .filter(|f| f.hp > 0.)
            .map(|f| [f.pos.x, f.pos.y])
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
