use crate::bots::sdk::*;
use super::common::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(HunyuanBot::new(ctx, ModeKind::Loadout))
}
