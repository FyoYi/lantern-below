//! Airdrop mode (`LootDeathmatch`): dagger start, crates spawn weapons/armor, kills decide rank.

use super::common::*;
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(Tactician::new(ctx, Mode3::Loot))
}
