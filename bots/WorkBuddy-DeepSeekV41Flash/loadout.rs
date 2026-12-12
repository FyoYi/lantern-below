use super::common::{Mode3, Tactician};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(Tactician::new(ctx, Mode3::Loadout))
}
