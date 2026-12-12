use super::common::{ModeKind, NeonBot};
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(NeonBot::new(ctx, ModeKind::Loadout))
}
