//! The keyboard adapter and headless loopback share everything after raw button sampling.
use super::*;
use crate::net::protocol::{MechanicalCue, SIM_STEP};

#[derive(Clone, Copy)]
pub(super) struct Trigger {
    pub(super) held: bool,
    pub(super) pressed: bool,
    pub(super) released: bool,
}

impl Trigger {
    pub(super) fn sample(down: bool, pressed: bool, blocked: bool, previous: &mut bool) -> Self {
        let held = down && !blocked;
        let result = Self {
            held,
            pressed: !blocked && (pressed || (held && !*previous)),
            released: !held && *previous,
        };
        *previous = held;
        result
    }
    pub(super) fn flags(self) -> u16 {
        u16::from(self.held) * INPUT_HELD | u16::from(self.pressed) * INPUT_PRESSED
    }
}

pub(super) fn submit_input(
    c: &mut NetClient,
    elapsed: &mut f32,
    dt: f32,
    edge: bool,
    input: NetInput,
) {
    *elapsed += dt;
    if *elapsed >= SIM_STEP || edge {
        *elapsed %= SIM_STEP;
        c.send_input(input);
    }
}

#[derive(PartialEq)]
pub(super) enum GunFeedback {
    None,
    Dry,
    Shot,
}

impl FirePrediction {
    pub(super) fn display_ammo(&self, snap: &WorldSnapshot, weapon: WeaponKind) -> u8 {
        let debit = self
            .pending
            .iter()
            .filter(|&&(id, seq, kind)| {
                kind == weapon && id > snap.local_shots && seq > snap.ack_input_seq
            })
            .count();
        snap.local_ammo.saturating_sub(debit as u16).min(255) as u8
    }

    pub(super) fn sync_flights(
        &mut self,
        flights: &mut flights::Flights,
        snap: &WorldSnapshot,
        spectator: bool,
    ) {
        self.reconcile(snap.local_shots, snap.ack_input_seq);
        flights.reconcile(self);
        flights.receive(snap, spectator);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sample_gun(
        &mut self,
        game: &mut Game,
        movement: &mut motion::Prediction,
        flights: &mut flights::Flights,
        seed: u64,
        slot: u8,
        seq: u32,
        now: f32,
        aim: Vec2,
        input: Trigger,
    ) -> GunFeedback {
        let p = &mut game.player;
        let Some(w) = p.weapon else {
            return GunFeedback::None;
        };
        let (settings, mode, rounds, blocked) = match w {
            WeaponKind::Shotgun => (
                p.shotgun.settings,
                p.shotgun.fire_control.mode(),
                p.shotgun.rounds,
                false,
            ),
            WeaponKind::Crossbow => (
                p.crossbow.settings,
                p.crossbow.fire_control.mode(),
                p.crossbow.rounds,
                p.crossbow.reload_progress().is_some(),
            ),
            _ if w.magazine_fed() => (
                p.carbine.settings,
                p.carbine.fire_control.mode(),
                p.carbine.rounds(),
                p.carbine.reload_progress().is_some() && !p.carbine.loading_singly,
            ),
            _ => return GunFeedback::None,
        };
        let Some(mode) = mode.filter(|_| !blocked && !p.is_switching()) else {
            return GunFeedback::None;
        };
        if !self.trigger(
            seq,
            now,
            w,
            mode,
            settings,
            rounds.into(),
            input.held,
            input.pressed,
        ) {
            if rounds == 0 && input.pressed && w.magazine_fed() {
                self.cue(MechanicalCue::CarbineDryFire, now);
                return GunFeedback::Dry;
            }
            return GunFeedback::None;
        }
        match w {
            WeaponKind::Shotgun => {
                p.shotgun.rounds -= 1;
                movement.on_immediate_recoil(-aim * settings[Field::Recoil]);
            }
            WeaponKind::Crossbow => {
                p.crossbow.rounds -= 1;
                movement.on_immediate_recoil(-aim * (0.45 * settings[Field::Recoil]));
            }
            _ => {
                p.carbine.cancel_reload();
                p.carbine.set_rounds(rounds - 1);
                movement.on_predicted_shot(aim);
            }
        }
        let id = self.pending.back().unwrap().0;
        flights.predict(game, seed, slot, id, seq, w, aim);
        GunFeedback::Shot
    }
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct Probe {
    prediction: FirePrediction,
    movement: motion::Prediction,
    pub(crate) flights: flights::Flights,
    previous: bool,
    elapsed: f32,
    pub(crate) predicted: Vec<(u32, u32)>,
}

#[cfg(test)]
impl Probe {
    pub(crate) fn poll(&mut self, game: &mut Game, snap: &WorldSnapshot, spectator: bool) {
        if !spectator {
            let p = &mut game.player;
            let w = p.weapon.unwrap();
            let ammo = self.prediction.display_ammo(snap, w);
            match w {
                WeaponKind::Crossbow => p.crossbow.rounds = ammo,
                WeaponKind::Shotgun => p.shotgun.set_rounds(ammo),
                _ => p.carbine.set_rounds(ammo),
            }
            if let Some(mode) = fire_mode_from_u8(snap.local_fire_mode) {
                match w {
                    WeaponKind::Crossbow => {
                        p.crossbow.fire_control.set_mode(mode, p.crossbow.settings)
                    }
                    WeaponKind::Shotgun => {
                        p.shotgun.fire_control.set_mode(mode, p.shotgun.settings)
                    }
                    _ => p.carbine.set_fire_mode(mode),
                };
            }
        }
        self.prediction
            .sync_flights(&mut self.flights, snap, spectator);
    }

    pub(crate) fn sample(
        &mut self,
        game: &mut Game,
        c: &mut NetClient,
        down: bool,
        now: f32,
        dt: f32,
    ) {
        let snap = c.latest_snapshot.as_ref().unwrap();
        let slot = snap.local_slot;
        let Some(own) = snap.fighters.iter().find(|f| f.slot == slot && f.hp > 0.) else {
            return;
        };
        let Some(target) = snap.fighters.iter().find(|f| f.slot != slot) else {
            return;
        };
        let pointer = vec2(target.x, target.y - GRIP_HEIGHT);
        let p = &mut game.player;
        p.pos = vec2(own.x, own.y);
        p.track_pointer(pointer, dt, 1.);
        let aim = p.aim;
        let trigger = Trigger::sample(down, down && !self.previous, false, &mut self.previous);
        let seq = c.input_seq.wrapping_add(1);
        submit_input(
            c,
            &mut self.elapsed,
            dt,
            trigger.pressed || trigger.released,
            NetInput {
                flags: trigger.flags() | crate::net::protocol::INPUT_POINTER,
                aim_x: aim.x,
                aim_y: aim.y,
                throw_tx: pointer.x,
                throw_ty: pointer.y,
                ..Default::default()
            },
        );
        if self.prediction.sample_gun(
            game,
            &mut self.movement,
            &mut self.flights,
            1234567,
            slot,
            seq,
            now,
            aim,
            trigger,
        ) == GunFeedback::Shot
        {
            let &(id, seq, _) = self.prediction.pending.back().unwrap();
            self.predicted.push((id, seq));
        }
    }

    pub(crate) fn confirm(&mut self, id: u32, weapon: WeaponKind) {
        assert!(
            self.prediction.confirm(id, weapon),
            "unexpected echo {id} {weapon:?}"
        );
    }

    pub(crate) fn settled(&self) -> bool {
        self.prediction.pending.is_empty()
    }
}
