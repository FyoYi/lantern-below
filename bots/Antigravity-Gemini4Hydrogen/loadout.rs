use super::common::{HydrogenBot, HydrogenMode};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(HydrogenBot::new(ctx, HydrogenMode::Loadout))
}
