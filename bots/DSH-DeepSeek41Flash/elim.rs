//! Survival mode (`Elimination`): one life, no respawn — survival ranks above kills.

use super::common::*;
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(Tactician::new(ctx, Mode3::Elim))
}
