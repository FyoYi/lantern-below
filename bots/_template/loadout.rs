use super::common::{ModeKind, StarterBot};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(StarterBot::new(ctx, ModeKind::Loadout))
}
