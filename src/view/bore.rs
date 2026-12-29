//! Near-cover warning, independent of targets, damage and spread RNG.
//! Show only the centre line through the held barrel and the first half
//! tile past its tip. This is deliberately not a rangefinder.
use super::*;
use crate::{
    game::{bolt_clearance, round_clearance},
    weapon::GRIP_HEIGHT,
};

fn obstruction(g: &Game) -> Option<Vec2> {
    let p = &g.player;
    let kind = p.weapon?;
    let map = g.live_map();
    let h = GRIP_HEIGHT + p.height;
    let tip = p.muzzle(kind).muzzle + Vec2::Y * h;
    let axis = p.aim.try_normalize()?;
    let check = |from: Vec2, dir: Vec2, len: f32| {
        let open = if kind == WeaponKind::Crossbow {
            bolt_clearance(map, from, dir, len, h).0
        } else {
            round_clearance(map, from, dir, len, h).0
        };
        (open + 0.001 < len).then_some(from + dir * open)
    };
    let contact = match kind {
        // The shell trace and bolt both start at the body. Return the
        // last clear sample so the cross stays on the shooter's side.
        WeaponKind::Shotgun | WeaponKind::Crossbow => {
            let line = tip - p.pos;
            check(p.pos, line.normalize_or_zero(), line.length())
        }
        k if k.magazine_fed() => {
            let (start, len) = p.bore_path(tip, axis);
            check(start, axis, len)
        }
        _ => return None,
    };
    contact
        .or_else(|| check(tip, axis, 16.))
        .map(|v| v - Vec2::Y * h)
}

pub(super) fn warning(game: &Game, view: MapView, cursor: Vec2) {
    if game.smoke_veil > 0.05 {
        return;
    }
    let Some(point) = obstruction(game) else {
        return;
    };
    let contact = view.screen_at(point).round();
    let c = cursor.round();
    // Keep the white plus and its centre. The amber gate below the sight
    // echoes a small X at the point where the bore meets solid cover.
    let amber = color_u8!(255, 162, 54, 255);
    for (border, color) in [(1., INK), (0., amber)] {
        let size = 1. + 2. * border;
        for x in -2_i32..=2 {
            let y = x.abs() as f32;
            for sign in [-1., 1.] {
                rect(
                    contact.x + x as f32 - border,
                    contact.y + y * sign - border,
                    size,
                    size,
                    color,
                );
            }
        }
        for x in [-4., 4.] {
            rect(
                c.x + x - border,
                c.y + 6. - border,
                size,
                3. + border * 2.,
                color,
            );
        }
        rect(
            c.x - 4. - border,
            c.y + 8. - border,
            9. + 2. * border,
            size,
            color,
        );
    }
}

#[test]
fn sight_bore_pillar_and_clear() {
    let mut g = Game::new();
    for kind in [
        WeaponKind::Carbine,
        WeaponKind::Shotgun,
        WeaponKind::Crossbow,
    ]
    .into_iter()
    .chain(crate::weapon::FIREARMS.iter().map(|a| a.kind))
    {
        g.player.equip(kind);
        g.player.pos = vec2(82., 104.);
        g.player.aim = Vec2::X;
        let at = obstruction(&g).unwrap_or_else(|| panic!("missing {kind:?}"));
        assert!(at.x <= 98. && at.x > 82., "{kind:?} {at:?}");
        g.player.aim = -Vec2::X;
        g.player.facing_left = true;
        // The long rifle can actually reach the left boundary of this
        // small chamber. Check that wall too, then use a clear lane.
        let left = g.player.muzzle(kind).muzzle.x - 16.;
        // Chamber bounds clip the projectile centre, as distinct from
        // radius-aware intersection with an interior obstacle.
        let edge = 24.;
        assert_eq!(
            obstruction(&g).is_some(),
            left < edge,
            "{kind:?} tip margin {left}"
        );
        g.player.pos = vec2(240., 187.);
        assert!(obstruction(&g).is_none(), "{kind:?} left");
        g.player.facing_left = false;
    }
}
