pub mod ai;
pub mod board;
pub mod deck;
pub mod ruins;
pub mod delta;
pub mod combat;
#[cfg(test)]
mod endurance;
pub mod fog;
#[cfg(feature = "client")]
pub mod preset;

#[cfg(feature = "client")]
mod ui;
#[cfg(feature = "client")]
pub use ui::*;

use crate::sim_math::Vec2;
use board::{Board, MAX_SLOTS, center};
pub use combat::{Level, MatchConfig, MatchMode, MatchRules, PlayMode, Role, Slot, TeamPreset};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    pub seed: u64,
    pub board: Board,
    pub slots: [Slot; MAX_SLOTS],
    pub fog_of_war: bool,
    pub config: MatchConfig,
    pub rules: MatchRules,
}

impl Setup {
    pub fn human(self) -> Option<usize> {
        self.slots.iter().position(|s| s.role == Role::Human)
    }

    pub fn human_pos(self) -> Vec2 {
        let i = self.human().unwrap_or_else(|| {
            self.slots
                .iter()
                .position(|s| s.role != Role::Empty)
                .unwrap_or(0)
        });
        center(self.slots[i].tile)
    }
}
