//! Preserve a short, opaque impression of the public topographic chart
//! while the view changes from the parachute to ground-level line of sight.
//! This pass runs after opaque fog on still-unexplored cells. It cannot sample the
//! live scene, actors, doors, smoke, drops, spawns or changes to cover.
use crate::editor::{
    delta::Survey,
    fog::{FogOfWar, Visibility},
};
use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Approach {
    pub survey: Survey,
    pub seed: u64,
    pub slot: usize,
    pub pos: Vec2,
    pub time: f32,
}

#[derive(Clone, Copy)]
pub(super) struct LandingFx {
    pub seed: u64,
    pub slot: usize,
    pub pos: Vec2,
    pub vel: Vec2,
    pub bank: f32,
    pub skin: crate::hero::HeroSkin,
    pub snow: bool,
    pub time: f32,
}

const HOLD: f32 = 0.55;
const FADE: f32 = 2.35;
fn alpha(age: f32) -> f32 {
    if !(0.0..HOLD + FADE).contains(&age) {
        return 0.;
    }
    let t = ((age - HOLD) / FADE).max(0.);
    1. - t * t * (3. - 2. * t)
}

impl Approach {
    pub fn draw(self, fog: &FogOfWar, now: f32, chart: &Texture2D) {
        let unit = chart.width() / fog.grid() as f32;
        self.cells(fog, now, |x, y, mix| {
            draw_texture_ex(
                chart,
                x as f32 * 16.,
                y as f32 * 16.,
                Color::new(0.45, 0.48, 0.55, mix * 0.88),
                DrawTextureParams {
                    source: Some(Rect::new(x as f32 * unit, y as f32 * unit, unit, unit)),
                    dest_size: Some(Vec2::splat(16.)),
                    ..Default::default()
                },
            );
        })
    }
    fn cells(self, fog: &FogOfWar, now: f32, mut draw: impl FnMut(i32, i32, f32)) {
        let opacity = alpha(now - self.time);
        let n = fog.grid();
        if opacity <= 0. || n != 384 * 2 {
            return;
        }
        let p = self.pos / 16.;
        let center = p.as_ivec2();
        let lo = (center - IVec2::splat(19)).max(IVec2::ZERO);
        let hi = (center + IVec2::splat(20)).min(IVec2::splat(n as i32));
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                let idx = y as usize * n + x as usize;
                if !matches!(fog.cell_state(idx), Visibility::Unexplored) {
                    continue;
                }
                let distance = (vec2(x as f32 + 0.5, y as f32 + 0.5) - p).length();
                let mix = opacity * ((19. - distance) / 9.).clamp(0., 1.);
                if mix == 0. {
                    continue;
                }
                draw(x, y, mix);
            }
        }
    }
}

#[test]
fn airlift_touchdown_memory_cannot_open_fog() {
    use crate::editor::{board::center, ruins::Ruin};
    for r in [Ruin::Archipelago, Ruin::Delta, Ruin::Frost] {
        let b = r.board();
        let pos = center(b.house_doors()[0]);
        let mut fog = FogOfWar::new(true);
        fog.update(&b, 0, pos, Vec2::X, false);
        let cover = Approach {
            slot: 0,
            seed: 1,
            survey: b.survey().unwrap(),
            time: 0.,
            pos,
        };
        let base: Vec<_> = (0..fog.grid().pow(2))
            .map(|i| match fog.cell_state(i) {
                Visibility::Unexplored => [5, 8, 13, 255],
                Visibility::Explored => [7, 11, 18, 150],
                Visibility::Visible => [5, 8, 13, 0],
            })
            .collect();
        for t in [-0.01, 0., 1., 3.] {
            let mut result = base.clone();
            cover.cells(&fog, t, |x, y, mix| {
                let index = y as usize * fog.grid() + x as usize;
                assert!(mix > 0. && mix <= 1.);
                assert_eq!(result[index][3], 255);
                result[index][0] = 100;
            });
            if t < 0. || t >= 3. {
                assert_eq!(base, result);
            } else {
                let mut changes = 0;
                for (index, (before, after)) in base.iter().zip(result).enumerate() {
                    if before != &after {
                        assert_eq!(before[3], 255);
                        assert_eq!(after[3], 255);
                        assert!(matches!(fog.cell_state(index), Visibility::Unexplored));
                        changes += 1;
                    }
                }
                assert!(changes > 0 && changes < 1200);
            }
        }
    }
}
