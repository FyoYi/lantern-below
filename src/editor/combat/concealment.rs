use super::*;
use crate::game::{Controls, Player};

#[derive(Default)]
pub(crate) struct Cover {
    still: f64,
    action: bool,
    facing: Vec2,
    ads: f32,
    charging: bool,
    busy: bool,
    transitioning: bool,
    position: Option<Vec2>,
    pub(crate) hidden: bool,
}

impl Cover {
    pub(crate) fn reveal(&mut self) {
        self.action = true;
        self.hidden = false;
    }

    pub(crate) fn sample(&mut self, p: &Player, input: Controls, attacked: bool) {
        let (reload, ads, melee) = match p.weapon {
            Some(WeaponKind::Crossbow) => (
                p.crossbow.reload_progress(),
                p.crossbow.aim.pose_progress(),
                false,
            ),
            Some(WeaponKind::Shotgun) => (
                p.shotgun.reload_progress(),
                p.shotgun.aim.pose_progress(),
                false,
            ),
            Some(WeaponKind::Spear) => (None, 0., p.spear.busy()),
            Some(WeaponKind::Dagger | WeaponKind::Saber) => (
                None,
                0.,
                p.dagger.slash_phase().is_some() || p.dagger_throw.busy(),
            ),
            Some(_) => (
                p.carbine.reload_progress(),
                p.carbine.aim.pose_progress(),
                false,
            ),
            None => (None, 0., false),
        };
        let busy = melee
            || reload.is_some()
            || p.is_switching()
            || p.grenade_hand.pulling_pin
            || p.grenade_hand.pin_pulled
            || p.grenade_hand.aiming;
        // A finishing animation occupies its final simulation step too.
        let finished = std::mem::replace(&mut self.busy, busy);
        if attacked
            || busy
            || finished
            || input.attack_released
            || input.attack_pressed
            || input.attack
            || input.aim_pressed
            || input.cycle_fire_mode
            || input.charge != self.charging
            || (ads - self.ads).abs() > 0.001
        {
            self.reveal();
        }
        self.charging = input.charge;
        self.ads = ads;
    }
}

impl Fighter {
    pub fn concealed(&self) -> bool {
        self.alive() && (self.diving || self.cover.hidden)
    }
}

impl Battle {
    pub(crate) fn reveal_inventory_owner(&mut self) {
        if let Some(i) = self.inventory_owner()
            && let Some(f) = &mut self.fighters[i]
        {
            f.cover.reveal();
        }
    }

    pub fn hidden_from(&self, viewer: usize, target: usize) -> bool {
        !self.same_team(viewer, target)
            && self.fighters[target]
                .as_ref()
                .is_some_and(Fighter::concealed)
    }

    pub(crate) fn advance_cover(&mut self, dt: f32) {
        if !matches!(self.board.side(), 193 | 255 | 384) || dt <= 0. {
            return;
        }
        for f in self.fighters.iter_mut().flatten() {
            let t = crate::editor::board::cell(f.pos);
            if !f.alive()
                || !crate::editor::delta::cover(self.board.side(), t)
                || self.board.cell_kind(t) != CellKind::Floor
            {
                f.cover = Cover::default();
                continue;
            }
            let c = &mut f.cover;
            // Compare with the last meaningful direction so slow turns accumulate.
            let turn = c.facing.distance_squared(f.facing) > 0.003f32.powi(2);
            let moved = c
                .position
                .is_none_or(|p| p.distance_squared(f.pos) > 0.001f32.powi(2));
            if turn {
                c.facing = f.facing;
            }
            if moved {
                c.position = Some(f.pos);
            }
            let transition = f.lift > 0.
                || f.switch_cooldown > 0.
                || f.grenade_hand.pulling_pin
                || f.grenade_hand.pin_pulled
                || f.grenade_hand.aiming;
            let finishing = std::mem::replace(&mut c.transitioning, transition);
            if std::mem::take(&mut c.action) || turn || moved || transition || finishing {
                c.still = 0.;
            } else {
                c.still += f64::from(dt);
            }
            c.hidden = c.still >= 2.;
        }
    }
}
