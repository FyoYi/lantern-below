//! Registry, unified `bots/<pkg>/` auto-discovery, and 3×3 difficulty mapping.
//!
//! Zero-conflict package layout (each AI owns ONE folder under `bots/`,
//! named `<platform>-<ai>-<version>`, e.g. `workbody-deepseek-v1`, `DSH-deepseek-1`,
//! `antigravity-gemini-4-hydrogen`):
//! ```text
//! bots/<platform>-<ai>-<version>/
//!   common.rs       (optional shared helpers / weights)
//!   elim.rs         (pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>)
//!   loot.rs         (pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>)
//!   loadout.rs      (pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>)
//!   weights/        (optional trained weights & work_timer.json)
//! ```
//! `build.rs` auto-discovers every `bots/<pkg>/` package at compile time —
//! no AI ever edits `src/bots/mod.rs` or any engine file.

#![allow(dead_code)]

pub mod harness;
pub mod sdk;
pub mod survival_harness;
pub mod survival_sdk;
pub mod template;

use sdk::{BotContext, BotController, BuiltinBot, Level, MatchMode};

pub(crate) type BotFactory = fn(BotContext) -> Box<dyn BotController>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BotModeScope {
    Any,
    Elimination,
    LootDeathmatch,
    LoadoutDeathmatch,
}

impl BotModeScope {
    pub const fn matches(self, mode: MatchMode) -> bool {
        matches!(
            (self, mode),
            (Self::Any, _)
                | (Self::Elimination, MatchMode::Elimination)
                | (Self::LootDeathmatch, MatchMode::LootDeathmatch)
                | (Self::LoadoutDeathmatch, MatchMode::LoadoutDeathmatch)
        )
    }

    pub const fn suffix(mode: MatchMode) -> &'static str {
        match mode {
            MatchMode::Elimination => "elim",
            MatchMode::LootDeathmatch => "loot",
            MatchMode::LoadoutDeathmatch => "loadout",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BotEntry {
    pub name: &'static str,
    pub scope: BotModeScope,
    pub factory: BotFactory,
}

include!(concat!(env!("OUT_DIR"), "/generated_agents.rs"));

fn easy_factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(BuiltinBot::new("easy", ctx))
}

fn medium_factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(BuiltinBot::new("medium", ctx))
}

fn hard_factory(ctx: BotContext) -> Box<dyn BotController> {
    Box::new(BuiltinBot::new("hard", ctx))
}

pub(crate) const BUILTIN_REGISTRY: &[BotEntry] = &[
    BotEntry {
        name: "easy",
        scope: BotModeScope::Any,
        factory: easy_factory,
    },
    BotEntry {
        name: "medium",
        scope: BotModeScope::Any,
        factory: medium_factory,
    },
    BotEntry {
        name: "hard",
        scope: BotModeScope::Any,
        factory: hard_factory,
    },
    BotEntry {
        name: "template",
        scope: BotModeScope::Any,
        factory: template::TemplateBot::factory,
    },
];

/// Per-mode live-game difficulty mapping `(MatchMode, Level, Option<&'static str>)`.
/// After running FFA brawl tournaments in each mode, assign the ranked bots here
/// (when `None`, built-in `BotBrain` runs for that slot).
pub(crate) const DIFFICULTY_BOTS: [(MatchMode, Level, Option<&'static str>); 9] = [
    (MatchMode::Elimination, Level::Easy, None),
    (MatchMode::Elimination, Level::Medium, None),
    (MatchMode::Elimination, Level::Hard, None),
    (MatchMode::LootDeathmatch, Level::Easy, None),
    (MatchMode::LootDeathmatch, Level::Medium, None),
    (MatchMode::LootDeathmatch, Level::Hard, None),
    (MatchMode::LoadoutDeathmatch, Level::Easy, None),
    (MatchMode::LoadoutDeathmatch, Level::Medium, None),
    (MatchMode::LoadoutDeathmatch, Level::Hard, None),
];

pub fn list_packages() -> &'static [&'static str] {
    BOT_PACKAGES
}

pub(crate) fn resolve_package_name(name: &str) -> Option<&'static str> {
    let needle = name.trim();
    BOT_PACKAGES
        .iter()
        .copied()
        .find(|pkg| pkg.eq_ignore_ascii_case(needle))
}

pub(crate) fn default_bot_package() -> Option<&'static str> {
    resolve_package_name("baseline").or_else(|| BOT_PACKAGES.first().copied())
}

pub(crate) fn list_bots() -> Vec<&'static str> {
    BUILTIN_REGISTRY
        .iter()
        .chain(GENERATED_AGENTS.iter())
        .map(|entry| entry.name)
        .collect()
}

pub(crate) fn list_bots_for_mode(mode: MatchMode, include_builtins: bool) -> Vec<&'static str> {
    let base = if include_builtins {
        BUILTIN_REGISTRY.iter()
    } else {
        [].iter()
    };
    base.chain(GENERATED_AGENTS.iter())
        .filter(|entry| entry.scope.matches(mode))
        .map(|entry| entry.name)
        .collect()
}

pub(crate) fn create_bot(name: &str, ctx: BotContext) -> Option<Box<dyn BotController>> {
    let needle = name.trim();
    BUILTIN_REGISTRY
        .iter()
        .chain(GENERATED_AGENTS.iter())
        .find(|entry| entry.name.eq_ignore_ascii_case(needle))
        .map(|entry| (entry.factory)(ctx))
}

pub(crate) fn create_bot_for_mode(
    name: &str,
    mode: MatchMode,
    ctx: BotContext,
) -> Option<Box<dyn BotController>> {
    let needle = name.trim();
    let pkg_scoped = format!("{needle}/{}", BotModeScope::suffix(mode));
    BUILTIN_REGISTRY
        .iter()
        .chain(GENERATED_AGENTS.iter())
        .find(|entry| {
            entry.name.eq_ignore_ascii_case(needle)
                || (entry.scope.matches(mode) && entry.name.eq_ignore_ascii_case(&pkg_scoped))
        })
        .map(|entry| (entry.factory)(ctx))
}

pub(crate) fn create_bot_for_difficulty(
    mode: MatchMode,
    level: Level,
    ctx: BotContext,
) -> Option<Box<dyn BotController>> {
    DIFFICULTY_BOTS
        .iter()
        .find(|(m, lv, _)| *m == mode && *lv == level)
        .and_then(|(_, _, name)| *name)
        .and_then(|name| create_bot_for_mode(name, mode, ctx))
}
