use super::common::{BaselineBot, BaselineMode};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(BaselineBot::new(ctx, BaselineMode::Loadout))
}
