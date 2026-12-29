use crate::{
    arena::{Map, PLAYER_RADIUS},
    carbine::Recoil,
    game::{Controls, Player},
    gun_settings::Field,
    net::protocol::{LocalMotion, SIM_STEP},
    sim_math::Vec2,
};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
struct Step {
    seq: u32,
    velocity: Vec2,
    recoil: Vec2,
    jump: bool,
}

impl Step {
    fn apply(self, p: &mut Player, map: Map) -> Vec2 {
        p.step_vertical(map, self.jump, self.velocity, SIM_STEP);
        self.translate(p, map)
    }

    fn translate(self, p: &mut Player, map: Map) -> Vec2 {
        let delta = p.move_intent(map, self.velocity, SIM_STEP);
        if self.recoil != Vec2::ZERO {
            p.pos = map.move_body(p.pos, self.recoil, PLAYER_RADIUS, p.height);
        }
        p.remember_floor(map);
        delta
    }
}

/// History is in simulation steps, not packet or render counts. Replaying a step
/// cannot pull a trigger, use an item, advance an animation or emit a sound.
#[derive(Default)]
pub(super) struct Prediction {
    steps: VecDeque<Step>,
    remainder: f32,
    correction: Vec2,
    sample: Vec2,
    camera_offset: Vec2,
    recovery: Vec2,
    last_tick: Option<u32>,
    last_movement: Vec2,
    recoil: Option<Recoil>,
    impulse: Vec2,
}

impl Prediction {
    // Confirmed fallback effects already have a position in the snapshot.
    // Only a speculative local shot starts a new displacement here.
    pub fn on_predicted_shot(&mut self, aim: Vec2) {
        self.recoil = Some(Recoil::new(aim));
    }

    pub fn on_immediate_recoil(&mut self, delta: Vec2) {
        self.impulse += delta;
    }

    pub fn cancel_recoil(&mut self) {
        self.recoil = None;
        self.impulse = Vec2::ZERO;
    }

    pub fn reconcile(
        &mut self,
        p: &mut Player,
        map: Map,
        pos: Vec2,
        lift: f32,
        state: LocalMotion,
        tick: u32,
        ack: u32,
        reset: bool,
    ) {
        let previous_sample = std::mem::take(&mut self.sample);
        let shown = p.pos - previous_sample;
        let gap = self.last_tick.replace(tick).is_some_and(|t| tick.saturating_sub(t) > 120);
        p.pos = pos;
        p.height = lift;
        p.vertical_speed = state.vertical_speed;
        p.vault_glide = 0.0;
        if lift <= 0. {
            p.air_velocity = Vec2::ZERO;
        }
        p.ice_velocity=Vec2::from_array(state.ice);
        p.last_clear_pos = if lift > 0. {
            Vec2::from_array(state.last_clear)
        } else {
            pos
        };
        if reset || gap || lift == 0. {
            p.airborne_velocity = None;
        }
        if reset {
            p.air_velocity = Vec2::ZERO;
            *self = Self { last_tick: Some(tick), ..Self::default() };
            return;
        }
        if gap {
            p.air_velocity = Vec2::ZERO;
            // The server has outrun the whole replay window. In particular an
            // old unacknowledged jump must not become a new rising edge.
            *self = Self {
                last_tick: Some(tick),
                camera_offset: shown - pos,
                recovery: map.move_body(pos, shown - pos, PLAYER_RADIUS, lift) - pos,
                ..Self::default()
            };
            return;
        }

        // One input can be held by the server across several steps. During
        // flight the accepted takeoff gives an exact phase anchor even when
        // a retry carried the edge or several packets arrived in one tick.
        let flight = (lift > 0. && state.jump_seq != 0)
            .then(|| {
                self.steps
                    .iter()
                    .position(|s| s.jump && s.seq == state.jump_seq)
            })
            .flatten();
        if let Some(i) = flight
            && let Some(takeoff) = self.steps.get(i)
        {
            p.air_velocity = takeoff.velocity;
        }
        let consumed = self.steps.partition_point(|s| s.seq <= ack);
        let repeated = if consumed == 0 {
            0
        } else {
            tick.saturating_sub(state.ack_tick) as usize
        };
        // Never skip an unacknowledged rising edge during a packet gap.
        let extra = self
            .steps
            .iter()
            .skip(consumed)
            .take(repeated)
            .take_while(|s| !s.jump)
            .count();
        let movement = consumed + extra;
        // A busy server can coalesce many movement samples into one tick.
        // Flight age still advances by ticks, but replaying those acknowledged
        // translations again would walk the player past the release position.
        let vertical = flight.map_or(movement, |i| {
            i + 1 + tick.saturating_sub(state.jump_tick) as usize
        });
        if movement > vertical && flight.is_some() {
            // Acknowledged translations were coalesced. Do not infer launch
            // velocity from the stale client pose when replaying only lift.
            p.airborne_velocity = Some(Vec2::ZERO);
        }
        for (i, step) in self.steps.iter().enumerate().skip(movement.min(vertical)) {
            if i >= vertical {
                p.step_vertical(map, step.jump && step.seq > ack, step.velocity, SIM_STEP);
            }
            if i >= movement {
                step.translate(p, map);
            }
        }

        // Smooth only the traversable part. move_body sweeps the whole path,
        // so neither large corrections nor a rejected jump can cross a wall.
        let corrected = p.pos;
        let error = shown - corrected;
        if error.length() > 36. {
            self.camera_offset += error;
            self.recovery = map.move_body(corrected, error, PLAYER_RADIUS, lift) - corrected;
            self.correction = Vec2::ZERO;
            return;
        }
        p.pos = map.move_body(corrected, error, PLAYER_RADIUS, p.height);
        self.correction = p.pos - corrected;
        // A snapshot and release can arrive together. Preserve the previous
        // sample until advance sees this frame's direction change.
        self.sample = map.move_body(p.pos, previous_sample, PLAYER_RADIUS, p.height) - p.pos;
        p.pos += self.sample;
    }

    pub fn camera_focus(&mut self, pos: Vec2, dt: f32) -> Vec2 {
        self.camera_offset *= (-8. * dt).exp();
        pos - self.recovery + self.camera_offset
    }

    pub fn advance(
        &mut self,
        p: &mut Player,
        map: Map,
        input: Controls,
        seq: u32,
        dt: f32,
    ) -> (bool, bool) {
        // Remove the render-only fractional displacement before integrating.
        let changed = self.last_movement != input.movement;
        if changed && self.recovery == Vec2::ZERO {
            // Keep the last displayed fraction at a stop, instead of stepping
            // backwards by a fraction of the old velocity on release.
            self.correction += self.sample;
            self.sample = Vec2::ZERO;
            self.remainder = self.remainder.min(0.);
        }
        p.pos -= std::mem::take(&mut self.sample);
        self.last_movement = input.movement;
        let (speed, running) = p.movement_speed(
            input.run && (p.on_deck || !matches!(&map, Map::Skirmish(s) if s.board.water(p.pos))),
            input.movement,
        );
        let mut intent = Step {
            seq,
            velocity: input.movement * speed,
            recoil: Vec2::ZERO,
            jump: input.jump,
        };
        let mut total = Vec2::ZERO;
        self.remainder += dt.clamp(0., 0.125);
        // Let the press consume its first step immediately, including at 120 Hz.
        // The next frame repays the fractional step instead of advancing twice.
        let mut first = true;
        while self.remainder + f32::EPSILON >= SIM_STEP || (first && input.jump && p.height == 0.) {
            self.remainder -= SIM_STEP;
            if !p.weapon.is_some_and(|w| w.magazine_fed()) {
                self.recoil = None;
            }
            intent.recoil = Recoil::step(
                &mut self.recoil,
                SIM_STEP,
                p.carbine.settings[Field::Recoil] * p.carbine.recoil_mult,
                p.carbine.settings,
            );
            intent.recoil += std::mem::take(&mut self.impulse);
            total += intent.apply(p, map);
            self.steps.push_back(intent);
            if self.steps.len() > 120 {
                self.steps.pop_front();
            }
            intent.jump = false;
            first = false;
        }
        // Large coalesced movement errors need to settle even at rest.
        // Slow down for the final few units and finish subpixel residuals.
        let (rate, decay) = if self.correction.length_squared() > 16. {
            (120., 24.)
        } else {
            (32., 16.)
        };
        let mut portion = (self.correction * (1. - (-decay * dt).exp())).clamp_length_max(rate * dt);
        if self.correction.length_squared() < 0.0001 {
            portion = self.correction;
        }
        if changed || (input.movement.dot(portion) > 0. && portion.length() > speed * dt * 0.4) {
            portion = Vec2::ZERO;
        }
        p.pos = map.move_body(p.pos, -portion, PLAYER_RADIUS, p.height);
        self.correction -= portion;
        let fraction = if !p.on_deck && p.height <= 0. && matches!(&map, Map::Skirmish(s) if s.board.deep(p.pos))
        {
            1. / 3.
        } else {
            1.
        };
        let sampled = map.move_body(
            p.pos,
            intent.velocity * self.remainder.max(0.) * fraction,
            PLAYER_RADIUS,
            p.height,
        );
        let moving = total.length_squared() > 0.0001 || sampled.distance_squared(p.pos) > 0.0001;
        // Simulation is already on the server floor. Only bridge the visible
        // distance when the full path remains traversable at the new height.
        self.recovery -= self.recovery.clamp_length_max(180. * dt);
        let visible = map.move_body(sampled, self.recovery, PLAYER_RADIUS, p.height);
        self.recovery = visible - sampled;
        self.sample = visible - p.pos;
        p.pos = visible;
        let facing = if p.facing_left { -1. } else { 1. };
        p.animation.advance_with_motion(
            dt,
            moving,
            running,
            p.height > 0.,
            moving && intent.velocity.x * facing < -0.05,
        );
        (moving, changed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn survival_predicted_sill() {
        use crate::editor::{board::center, combat::survival::solo};
        let mut game = Game::for_map(solo());
        let t = crate::sim_math::ivec2(28, 46);
        game.battle.as_mut().unwrap().shatter(t, 0.);
        let map = game.live_map();
        for dir in [Vec2::X, -Vec2::X] {
            let mut pred = Prediction::default();
            let p = &mut game.player;
            p.pos = center(t) - dir * 32.;
            p.remember_floor(map);
            for tick in 1..=44 {
                pred.advance(
                    p,
                    map,
                    Controls {
                        jump: tick == 1,
                        movement: dir,
                        ..Default::default()
                    },
                    tick,
                    SIM_STEP,
                );
            }
            assert!(p.height == 0. && (p.pos - center(t)).dot(dir) > 21.);
        }
    }

    #[test]
    fn unified_play_replay_airborne_across_delayed_and_repeated_snapshots() {
        let map = Map::Combat;
        let mut game = Game::for_map(map);
        let p = &mut game.player;
        let spawn = p.pos;
        let mut pred = Prediction::default();
        let mut reference = Game::for_map(map);
        let mut history = vec![(spawn, 0., LocalMotion::default())];
        let mut takeoff = 0;
        for tick in 1..=120_u32 {
            let jump = matches!(tick, 1 | 60);
            let input = Controls {
                jump,
                movement: if tick < 12 { Vec2::X } else { Vec2::ZERO },
                ..Default::default()
            };
            if jump {
                takeoff = tick;
            }
            if tick % 2 == 0 {
                let at = tick.saturating_sub(8);
                let (pos, lift, state) = history[at as usize];
                pred.reconcile(p, map, pos, lift, state, at, at.saturating_sub(2), false);
            }
            pred.advance(p, map, input, tick, SIM_STEP);
            reference.advance_frame(SIM_STEP, input, |_| {});
            let r = &reference.player;
            history.push((
                r.pos,
                r.height,
                LocalMotion {
                    jump_tick: takeoff,
                    jump_seq: takeoff,
                    vertical_speed: r.vertical_speed,
                    last_clear: r.last_clear_pos.to_array(),
                    ack_tick: tick.saturating_sub(2),
                    ..Default::default()
                },
            ));
            assert_eq!(p.height, r.height, "tick {tick}");
            assert_eq!(p.vertical_speed, r.vertical_speed);
            if jump {
                assert!((p.height - 2.0333335).abs() < 0.00001);
            }
            assert!(!map.blocked(p.pos, PLAYER_RADIUS, p.height));
        }
        assert_eq!(p.height, 0.);
        assert_eq!(p.vertical_speed, 0.);
    }

    #[test]
    fn unified_play_coalesced_movement_does_not_replay_acked_translation() {
        let map = Map::Combat;
        let mut game = Game::for_map(map);
        let p = &mut game.player;
        let mut pred = Prediction::default();
        for seq in 1..=18 {
            let input = Controls {
                jump: seq == 1,
                movement: Vec2::X,
                ..Default::default()
            };
            pred.advance(p, map, input, seq, SIM_STEP);
        }
        let shown = p.pos;
        let height = p.height;
        let mut first = Game::for_map(map);
        first.player.step_vertical(map, true, Vec2::ZERO, SIM_STEP);
        let r = first.player;
        let state = LocalMotion {
            last_clear: r.pos.to_array(),
            vertical_speed: r.vertical_speed,
            jump_tick: 1,
            jump_seq: 1,
            ack_tick: 1,
            ..Default::default()
        };
        pred.reconcile(p, map, r.pos, r.height, state, 1, 18, false);
        assert_eq!(p.height, height);
        assert!(p.pos.distance(shown) < 0.001);
        assert!((p.pos - pred.correction).distance(r.pos) < 0.001);
        for seq in 19..=60 {
            pred.advance(p, map, Controls::default(), seq, SIM_STEP);
        }
        // Jump inertia carries forward along takeoff Vec2::X until touchdown, and correction decays to zero.
        assert!(pred.correction.length() < 0.001);
        assert!(p.pos.x > r.pos.x);
        assert_eq!(p.height, 0.);
    }

    #[test]
    fn unified_play_body_displacement_replays_without_retriggering_feedback() {
        let map = Map::Combat;
        let mut game = Game::for_map(map);
        let p = &mut game.player;
        p.equip(crate::weapon::WeaponKind::Carbine);
        let mut pred = Prediction::default();
        let origin = p.pos;
        let rounds = p.carbine.rounds();
        let mut expected = origin;
        pred.on_predicted_shot(Vec2::X);
        p.carbine.trigger_shot_visual(Vec2::X);
        for seq in 1..=12 {
            let recoil = p.carbine.advance(SIM_STEP).recoil;
            expected = map.move_body(expected, recoil, PLAYER_RADIUS, 0.);
            pred.advance(p, map, Controls::default(), seq, SIM_STEP);
            assert_eq!(p.pos, expected);
            // A late pre-shot snapshot must replay displacement only.
            pred.reconcile(p, map, origin, 0., LocalMotion::default(), 0, 0, false);
            assert_eq!(p.pos, expected);
            assert_eq!(pred.correction, Vec2::ZERO);
            assert_eq!(p.carbine.rounds(), rounds);
        }
        assert!(expected.x < origin.x);
    }

    #[test]
    fn unified_play_blocked_input_finishes_jump_on_last_open_floor() {
        let map = Map::Combat;
        let mut game = Game::for_map(map);
        let p = &mut game.player;
        let open = Vec2::new(123., 165.);
        let cover = Vec2::new(155., 165.);
        assert!(map.blocked(cover, PLAYER_RADIUS, 0.));
        assert!(!map.blocked(cover, PLAYER_RADIUS, 8.));
        let mut pred = Prediction::default();
        let state = LocalMotion {
            last_clear: open.to_array(),
            vertical_speed: -90.,
            ..Default::default()
        };
        pred.reconcile(p, map, cover, 8., state, 36, 30, true);
        for i in 0..12 {
            // Menu open: no repeated input, gravity still applies.
            pred.advance(p, map, Controls::default(), 31 + i, SIM_STEP);
            assert!(!map.blocked(p.pos, PLAYER_RADIUS, p.height));
        }
        assert_eq!((p.pos, p.height, p.vertical_speed), (open, 0., 0.));
    }

    #[test]
    fn unified_play_immediate_press_rejection_and_respawn() {
        let map = Map::Combat;
        let mut game = Game::for_map(map);
        let p = &mut game.player;
        let start = p.pos;
        let mut pred = Prediction::default();
        let jump = Controls {
            jump: true,
            ..Default::default()
        };
        pred.advance(p, map, jump, 7, SIM_STEP / 2.);
        let first = p.height;
        assert!(first > 2.);
        pred.advance(p, map, Controls::default(), 8, SIM_STEP / 2.);
        assert_eq!(p.height, first);
        pred.reconcile(p, map, start, 0., LocalMotion::default(), 12, 6, false);
        assert_eq!(p.height, first);
        pred.reconcile(p, map, start, 0., LocalMotion::default(), 13, 7, false);
        assert_eq!((p.height, p.vertical_speed), (0., 0.));
        pred.advance(p, map, jump, 9, SIM_STEP);
        pred.reconcile(p, map, start, 0., LocalMotion::default(), 14, 8, true);
        pred.advance(p, map, Controls::default(), 10, SIM_STEP);
        assert_eq!((p.pos, p.height, p.vertical_speed), (start, 0., 0.));
        assert_eq!(pred.steps.len(), 1);
    }

    #[test]
    fn server_authoritative_gap_discards_jump_and_separates_camera() {
        let map = Map::Combat;
        let mut game = Game::for_map(map);
        let p = &mut game.player;
        let origin = p.pos;
        let mut pred = Prediction::default();
        pred.reconcile(p, map, origin, 0., LocalMotion::default(), 1, 0, true);
        pred.advance(p, map, Controls { jump: true, ..Default::default() }, 1, SIM_STEP);
        p.pos.x += 46.;
        pred.reconcile(p, map, origin, 0., LocalMotion::default(), 183, 0, false);
        assert_eq!((p.pos, p.height), (origin, 0.));
        assert!(pred.camera_focus(origin + pred.recovery, SIM_STEP).x > origin.x + 35.);
        let mut last = origin + pred.recovery;
        for seq in 2..62 {
            pred.advance(p, map, Controls::default(), seq, SIM_STEP);
            assert_eq!(p.height, 0.);
            assert!(last.distance(p.pos) <= 3.01);
            last = p.pos;
            pred.camera_focus(p.pos, SIM_STEP);
        }
        assert!(pred.camera_offset.length() < 0.1);
    }

    #[test]
    fn server_authoritative_fractional_motion_stops_and_reverses_at_render_rate() {
        for hz in [60, 120, 144] {
            let map = Map::Combat;
            let mut game = Game::for_map(map);
            let p = &mut game.player;
            let mut pred = Prediction::default();
            for seq in 1..=15 {
                let movement = match seq {
                    1..=7 => Vec2::X,
                    8 => Vec2::ZERO,
                    _ => -Vec2::X,
                };
                let x = p.pos.x;
                if seq == 8 {
                    let server = p.pos - pred.sample;
                    pred.reconcile(p, map, server, 0., LocalMotion::default(), seq, seq - 1, false);
                }
                let (moving, _) = pred.advance(p, map, Controls { movement, ..Default::default() },
                    seq, 1. / hz as f32);
                if seq == 8 {
                    assert_eq!(x, p.pos.x);
                    assert!(!moving);
                } else {
                    assert!(moving && (p.pos.x - x) * movement.x > 0., "hz={hz}, seq={seq}");
                }
            }
        }
    }
}
