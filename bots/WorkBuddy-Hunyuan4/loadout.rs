use super::common::{HyBot, ModeKind};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(HyBot::new(ctx, ModeKind::Loadout))
}
