use super::common::{Bot, ModeKind};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(Bot::new(ctx, ModeKind::Loadout))
}
