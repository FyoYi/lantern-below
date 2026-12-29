use super::*;
use crate::game::{Controls, Player};

#[derive(Default)]
pub(crate) struct Cover {
    still: f64,
    action: bool,
    position: Option<Vec2>,
    pub(crate) hidden: bool,
}

impl Cover {
    pub(crate) fn reveal(&mut self) {
        self.action = true;
        self.hidden = false;
    }

    pub(crate) fn sample(&mut self, p: &Player, input: Controls, attacked: bool) {
        let scoped = match p.weapon {
            Some(WeaponKind::Crossbow) => p.crossbow.aim.pose_progress(),
            Some(WeaponKind::Shotgun) => p.shotgun.aim.pose_progress(),
            Some(WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear) | None => 0.,
            _ => p.carbine.aim.pose_progress(),
        };
        let ranged = !matches!(
            p.weapon,
            None | Some(WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear)
        );
        if attacked || scoped > 0. || (input.aim_pressed || input.charge) && ranged {
            self.reveal();
        }
    }
}

impl Fighter {
    pub fn concealed(&self) -> bool {
        self.alive() && (self.diving || self.cover.hidden)
    }
}

impl Battle {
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
        let route=self.survival.as_ref().and_then(|r|r.flight.as_ref());
        for (i,f) in self.fighters.iter_mut().enumerate() {
            let Some(f)=f else{continue};
            if route.is_some_and(|r|r.rider(i).is_some()) {
                f.cover=Cover::default();
                continue;
            }
            let t = crate::editor::board::cell(f.pos);
            if !f.alive()
                || self.scorched.contains(&t)
                || !self.board.cover(t)
                || self.scorched.contains(&t)
                || self.board.cell_kind(t) != CellKind::Floor
            {
                f.cover = Cover::default();
                continue;
            }
            let c = &mut f.cover;
            let moved = c
                .position
                .is_none_or(|p| p.distance_squared(f.pos) > 0.001f32.powi(2));
            if moved {
                c.position = Some(f.pos);
            }
            if std::mem::take(&mut c.action) || moved || f.lift > 0. {
                c.still = 0.;
            } else {
                c.still += f64::from(dt);
            }
            c.hidden = c.still >= 2.;
        }
    }
}
