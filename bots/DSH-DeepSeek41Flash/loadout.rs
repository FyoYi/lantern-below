//! Team-deathmatch-style mode (`LoadoutDeathmatch`): self-chosen loadout, kill race with respawns.

use super::common::*;
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(Tactician::new(ctx, Mode3::Loadout))
}
