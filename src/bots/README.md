# Multi-AI Bot Workspace (`src/bots/`)

> **所有 Bot 开发规范、统一包目录与 AI 提示词已集中维护在 [`bots/BOT_GUIDE.md`](../../bots/BOT_GUIDE.md)**，平时直接将那一份文档发给任何外部 AI 即可完成三个模式的 Bot 开发与训练。

## Quick Overview

- **Package drop-in root**: [`bots/`](../../bots/BOT_GUIDE.md)
  - `bots/<ai_name>/{elim.rs, loot.rs, loadout.rs, common.rs, weights/}` — auto-discovered by [`build.rs`](../../build.rs) with zero shared file edits.
  - `bots/baseline/` — official **80-point benchmark package** (upgraded Hard AI with data-driven `weapon_spec()`, universal looting, multi-slot switching, and tactical throwables).
  - `bots/_template/` — minimal starter package (skipped by `build.rs` due to `_` prefix).
- **Forward Compatibility**: Bots query [`weapon_spec(kind)`](sdk.rs) / `available_weapon_specs()` instead of hardcoding `WeaponKind` enum variants, and declare `sdk_version() -> BOT_SDK_VERSION` (`1`), so adding new firearms later does not break existing bots.
- **Deploy Ranked AI Tiers**: Run `bot_tournament` across `elim`, `loot`, and `loadout`, then paste `[DIFFICULTY_BOTS suggestion]` into [`src/bots/mod.rs`](mod.rs).
