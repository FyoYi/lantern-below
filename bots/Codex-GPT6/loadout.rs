use super::common::{CodexBot, CodexMode};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(CodexBot::new(ctx, CodexMode::Loadout))
}
