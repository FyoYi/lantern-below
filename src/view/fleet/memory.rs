//! Carry public deck geometry into unknown water without opening world fog.
//! The offscreen pass receives one scheduled ship, not a scene texture.
use super::*;
use crate::editor::fog::{FogOfWar, Visibility};

const N: i32 = 36;
const UNIT: f32 = 16.;
const SIZE: f32 = N as f32 * UNIT;

/// Horizontal runs of unknown cells in the ship's local texture.
fn runs(fog: &FogOfWar, base: IVec2, mut emit: impl FnMut(Rect)) {
    let grid = fog.grid() as i32;
    for y in 0..N {
        let row = base.y + y;
        if !(0..grid).contains(&row) {
            continue;
        }
        let mut start = None;
        for x in 0..=N {
            let col = base.x + x;
            let unknown = x < N
                && (0..grid).contains(&col)
                && matches!(
                    fog.cell_state((row * grid + col) as usize),
                    Visibility::Unexplored
                );
            if unknown {
                start.get_or_insert(x);
            } else if let Some(a) = start.take() {
                emit(Rect::new(
                    a as f32 * UNIT,
                    y as f32 * UNIT,
                    (x - a) as f32 * UNIT,
                    UNIT,
                ));
            }
        }
    }
}

pub(in crate::view) fn draw(
    cache: &mut Option<RenderTarget>,
    fog: &FogOfWar,
    boats: &[Boat],
    eye: Vec2,
    time: f32,
) {
    if !fog.fog_enabled() || fog.grid() != 768 {
        return;
    }
    let Some(ship) = boats.iter().find(|v| {
        if v.line.is_none() {
            return false;
        }
        let deck = v.deck();
        deck.holds(eye) || deck.walkway(eye) || (v.wait > 0. && eye.distance(v.pier()) < 64.)
    }) else {
        return;
    };
    let base = (ship.pos() / UNIT).floor().as_ivec2() - IVec2::splat(N / 2);
    let origin = base.as_vec2() * UNIT;
    let mut regions = Vec::new();
    runs(fog, base, |r| regions.push(r));
    if regions.is_empty() {
        return;
    }
    let target = cache.get_or_insert_with(|| {
        let t = render_target(SIZE as u32, SIZE as u32);
        t.texture.set_filter(FilterMode::Nearest);
        t
    });
    let mut camera = Camera2D::from_display_rect(Rect::new(origin.x, origin.y, SIZE, SIZE));
    camera.render_target = Some(target.clone());
    push_camera_state();
    set_camera(&camera);
    clear_background(BLANK);
    super::ship(ship, time, Some(eye));
    super::rail(ship);
    pop_camera_state();
    for region in regions {
        let p = origin + region.point();
        draw_texture_ex(
            &target.texture,
            p.x,
            p.y,
            Color::new(0.44, 0.45, 0.48, 1.),
            DrawTextureParams {
                source: Some(Rect::new(
                    region.x,
                    SIZE - region.y - region.h,
                    region.w,
                    region.h,
                )),
                dest_size: Some(region.size()),
                flip_y: true,
                ..Default::default()
            },
        );
    }
}

#[test]
fn landscapes_public_deck_preserves_fog() {
    use crate::editor::{board::center, ruins::Ruin};
    let board = Ruin::Archipelago.board();
    let mut fog = FogOfWar::new(true);
    fog.update(&board, 0, center(ivec2(93, 90)), Vec2::NEG_Y, false);
    fog.update(&board, 0, center(ivec2(93, 85)), Vec2::X, false);
    for base in [ivec2(170, 150), ivec2(-8, -9), ivec2(760, 759)] {
        let mut covered = [[false; N as usize]; N as usize];
        runs(&fog, base, |r| {
            for x in (r.x / UNIT) as usize..(r.right() / UNIT) as usize {
                let row = (r.y / UNIT) as usize;
                assert!(!covered[row][x]);
                covered[row][x] = true;
            }
        });
        for (y, row) in covered.iter().enumerate() {
            for (x, &flag) in row.iter().enumerate() {
                let p = base + ivec2(x as i32, y as i32);
                assert_eq!(
                    flag,
                    p.min_element() >= 0
                        && p.max_element() < 768
                        && matches!(
                            fog.cell_state(p.y as usize * 768 + p.x as usize),
                            Visibility::Unexplored
                        )
                );
            }
        }
    }
}
