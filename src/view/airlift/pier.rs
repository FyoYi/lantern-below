//! The tiny service dots are the same quays as on the ground chart.
//! A pin is on the dry approach, never on a ramp or moving deck.
use super::*;
use crate::editor::combat::survival::fleet::{at, call, chart};
use crate::view::fleet::timetable::{name, nearest};

fn pier(i: usize) -> Vec2 {
    at(chart().gangways[i])
}

fn pad(i: usize) -> Vec2 {
    let path = &chart().routes[i / 2].2;
    let berth = at(if i % 2 == 0 {
        path[0]
    } else {
        *path.last().unwrap()
    });
    let land = (pier(i) - berth).normalize();
    pier(i) + (3. * land + land.perp()) * 32.
}

fn hover(p: Vec2, map: Rect) -> Option<usize> {
    if !atlas::FIELD.contains(p) {
        return None;
    }
    let scale = map.w / (384. * 32.);
    let i = nearest((p - map.point()) / scale);
    (p.distance(map.point() + pier(i) * scale) <= 3.5).then_some(i)
}

pub(in crate::view) fn pin_at(b: &Battle, p: Vec2, map: Rect) -> Option<Vec2> {
    if b.survival.as_ref()?.boats.is_empty() {
        return None;
    }
    hover(p, map).map(pad)
}

pub(super) fn show(b: &Battle, slot: usize, pointer: Vec2, map: Rect, lang: Language) {
    let Some(s) = b.survival.as_ref().filter(|s| !s.boats.is_empty()) else {
        return;
    };
    let Some(r) = b.flight() else { return };
    let Some(j) = r.rider(slot) else { return };
    let selected = b.marks[slot].and_then(|p| {
        let i = nearest(p);
        (p.distance(pad(i)) < 1.).then_some(i)
    });
    let over = hover(pointer, map).filter(|_| intel::site_at(b, pointer, map).is_none());
    let dark = Color::new(0.03, 0.09, 0.14, 0.95);
    let x = 9.;
    let text = |t: &str, y: f32, ink: Color| {
        label(t, x + 5., y, (98. / width(t, 1.).max(1.)).min(0.60), ink)
    };
    let Some(i) = over.or(selected) else {
        draw_rectangle(x, 231., 108., 23., dark);
        text(
            lang.text("Hover a port for sailings", "悬停港口圆点查看船期"),
            233.,
            col(0x92e3fa),
        );
        text(
            lang.text("RMB: pin dry approach", "右键标记岸上落点"),
            243.,
            WHITE,
        );
        return;
    };
    let Some(c) = call(&s.boats, i) else { return };
    let accent = if i < 16 { col(0x76eff7) } else { ACCENT_GOLD };
    let p = |q: Vec2| map.point() + q * (map.w / b.board.size());
    atlas::clip(Some(atlas::FIELD));
    let path = &chart().routes[i / 2].2;
    let length: f32 = path.windows(2).map(|w| at(w[0]).distance(at(w[1]))).sum();
    let mut remaining = length * 0.5;
    for w in path.windows(2) {
        let (from, to) = (at(w[0]), at(w[1]));
        let span = from.distance(to);
        line(p(from), p(to), 1.15, accent);
        if span > 0. && (0. ..span).contains(&remaining) {
            let axis = (to - from) / span * if i % 2 == 0 { 1. } else { -1. };
            let mid = p(from.lerp(to, remaining / span));
            for (scale, color) in [(3.8, INK), (2.6, WHITE)] {
                draw_triangle(
                    mid + axis * scale,
                    mid + (axis.perp() - axis) * scale * 0.75,
                    mid - (axis.perp() + axis) * scale * 0.75,
                    color,
                );
            }
        }
        remaining -= span;
    }
    for (k, radius) in [(i, 5.), (i ^ 1, 3.5)] {
        let v = p(pier(k));
        draw_circle_lines(v.x, v.y, radius + 1., 1.6, INK);
        draw_circle_lines(v.x, v.y, radius, 1., accent);
    }
    atlas::clip(None);
    draw_rectangle(x, 201., 108., 53., dark);
    draw_rectangle(x, 201., 1.5, 53., accent);
    let service = if i < 16 {
        format!("R{} {}", i / 2 + 1, lang.text("Liner", "邮轮"))
    } else {
        format!("C{} {}", i / 2 - 7, lang.text("Cargo", "货轮"))
    };
    text(
        &format!("{service}  {} > {}", name(c.from, lang), name(c.to, lang)),
        204.,
        accent,
    );
    let course = Course::plan(r, *j, pad(i));
    if let Some(land) = course.touchdown(*j) {
        // Allow four seconds for the walk, board crossing and human response.
        let (opens, closes) = c.window_after(land + 4.);
        let eta = format!(
            "{} {:.0}s  /  {} {:.0}s",
            lang.text("Land", "预计落地"),
            land,
            lang.text("Wait", "候船"),
            (opens - land - 1.).max(0.)
        );
        text(&eta, 216., WHITE);
        let call = if closes > c.closes {
            lang.text("Later ramp", "下班开板")
        } else {
            lang.text("Next ramp", "本班开板")
        };
        text(
            &format!("{call}  {:.0} - {:.0}s", opens.ceil(), closes.floor()),
            228.,
            accent,
        );
    } else {
        text(lang.text("Ramp closes in", "本班收板倒计时"), 216., WHITE);
        text(
            &format!("{:.1}s  /  {}", c.closes, advice(&course, j, lang).0),
            228.,
            ACCENT_GOLD,
        );
    }
    if selected == Some(i) {
        text(
            lang.text("Pinned on shore", "已标记岸上落点"),
            240.,
            TEXT_SECONDARY,
        );
    } else {
        let hint = advice(&course, j, lang).0;
        text(
            &format!("{}  {hint}", lang.text("RMB pin", "右键标记")),
            240.,
            WHITE,
        );
    }
}

#[test]
fn airlift_quay_pins_and_transfer_windows() {
    use crate::editor::{
        combat::survival::{airlift::Stick, fleet::fresh, solo_on},
        ruins::Ruin,
    };
    for ruin in [Ruin::Frost, Ruin::Delta, Ruin::Archipelago] {
        let mut g = Box::new(Game::for_map(solo_on(ruin)));
        let b = g.battle.as_mut().unwrap();
        b.begin_airlift();
        let map = atlas::FIELD;
        let snapshot = bincode::serialize(b.flight().unwrap()).unwrap();
        let mut count = [0; 4];
        let mut worst = 0f32;
        let departures = fresh();
        for i in (0..16).step_by(2).chain(16..24) {
            let pointer = map.point() + pier(i) * (map.w / b.board.size());
            let goal = pin_at(b, pointer, map);
            if ruin != Ruin::Archipelago {
                assert!(goal.is_none());
                continue;
            }
            assert_eq!(goal, Some(pad(i)));
            let goal = goal.unwrap();
            assert_eq!(nearest(goal), i);
            for k in 0..=80 {
                let p = goal.lerp(pier(i), k as f32 / 80.);
                assert!(
                    !b.board.water(p) && !b.board.blocked(p, 10.),
                    "quay {i} at {p:?}"
                );
            }
            let schedule = call(&departures, i).unwrap();
            let mut waits = Vec::new();
            let mut late = 0;
            for seed in 0..256 {
                let mut r = Flight::new(&b.board, seed);
                r.board(0);
                let mut a = r.crew[0];
                let c = Course::plan(&r, a, goal);
                count[c.strategy as usize] += 1;
                let Some(eta) = c.touchdown(a) else {
                    assert!(c.entry.is_none());
                    continue;
                };
                let entry = c.entry.unwrap();
                a.xy = entry.to_array();
                let mut landed = false;
                for tick in 0..3000 {
                    let input = Stick {
                        jump: tick == 0 || (tick == 28 && c.strategy == Strategy::Glide),
                        dive: c.strategy == Strategy::Dive,
                        axis: (goal - a.pos() - Vec2::from_array(a.velocity) * 0.1)
                            .clamp_length_max(52.)
                            / 52.,
                        aim: None,
                    };
                    if a.advance(1. / 60., entry, false, input, &b.board, &[]) {
                        let error = (eta - c.wait - tick as f32 / 60.).abs();
                        assert!(
                            a.pos().distance(goal) < 1.,
                            "stop {i} seed {seed} at {:?} vs {goal:?}",
                            a.pos()
                        );
                        assert!(error < 0.5, "{i} {seed} {error}");
                        worst = worst.max(error);
                        // Evaluate the advertised sailing against actual flight time.
                        // Keep the measured walk and a margin for crossing the ramp.
                        let actual = c.wait + tick as f32 / 60.;
                        let (opens, closes) = schedule.window_after(eta + 4.);
                        assert!(closes >= actual + 3.5 && closes > opens);
                        let wait = (opens - actual - 1.).max(0.);
                        assert!(wait < 60.);
                        waits.push(wait);
                        let docking = closes + schedule.arrives - schedule.closes;
                        late += usize::from(docking >= 105.);
                        landed = true;
                        break;
                    }
                }
                assert!(landed);
            }
            assert_eq!(waits.len(), 256, "unreachable pier {i}");
            waits.sort_by(f32::total_cmp);
            println!(
                "pier {i} wait median {:.2} p95 {:.2} max {:.2}, dock after circle {late}/256",
                waits[127], waits[243], waits[255]
            );
        }
        assert_eq!(snapshot, bincode::serialize(b.flight().unwrap()).unwrap());
        if ruin == Ruin::Archipelago {
            println!("4096 approaches {count:?}, max ETA error {worst}s");
        }
    }
    let mut ships = fresh();
    let mut samples = 0;
    let mut pending = Vec::new();
    for tick in 0..=230 * 60 {
        if tick < 90 * 60 && tick % 30 == 0 {
            for i in (0..16).step_by(2).chain(16..24) {
                let c = call(&ships, i).unwrap();
                for arrival in [8., 24., 38., 66.] {
                    let (open, close) = c.window_after(arrival + 4.);
                    assert!(close >= arrival + 4. && close > open);
                    let time = open.max(arrival + 1.);
                    pending.push((tick + (time * 60.).ceil() as i32 + 3, i, true));
                    pending.push((tick + (close * 60.).floor() as i32 - 3, i, true));
                    pending.push((tick + (close * 60.).ceil() as i32 + 3, i, false));
                }
            }
        }
        pending.retain(|&(due, i, on)| {
            if tick != due {
                return true;
            }
            let ramp = ships
                .iter()
                .any(|v| v.line.is_some() && v.ramp() == 1. && v.pier() == pier(i));
            assert_eq!(ramp, on, "tick {tick} quay {i}");
            samples += 1;
            false
        });
        for ship in ships.iter_mut().filter(|v| v.line.is_some()) {
            ship.shuttle(1. / 60.);
        }
    }
    assert!(pending.is_empty());
    assert_eq!(samples, 180 * 16 * 4 * 3);
}
