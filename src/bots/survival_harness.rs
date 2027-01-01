//! Headless 24-contestant Survival Battle Royale benchmark & multi-AI tournament harness.
//!
//! Run from workspace root (Windows PowerShell):
//! ```powershell
//! # Benchmark a single drop-in bot against built-in Hard AI (Solo / Duo / Squad):
//! $env:SURVIVAL_BOT='my_bot'; $env:SURVIVAL_MODE='squad'; $env:SURVIVAL_MAP='delta'; $env:SURVIVAL_SEEDS='4'
//! cargo test --release --lib survival_bench -- --ignored --nocapture
//!
//! # Full multi-AI 24-contestant Survival tournament (all `bots/survival/` + `hard_baseline`):
//! $env:SURVIVAL_MODE='squad'; $env:SURVIVAL_MAP='all'; $env:SURVIVAL_SEEDS='3'
//! cargo test --release --lib survival_tournament -- --ignored --nocapture
//! ```

#[cfg(test)]
mod tests {
    use crate::{
        arena::Map,
        bots::survival_sdk::*,
        editor::{
            board::{MAX_SLOTS, RADIUS},
            combat::{Battle, Level, PlayMode, Role, Slot, TeamPreset, guards, survival},
            ruins::Ruin,
        },
        game::Game,
        net::protocol::SIM_STEP,
        sim_math::*,
    };
    use std::collections::HashMap;
    use std::time::Instant;

    #[derive(Default, Clone)]
    struct BotAccum {
        matches: usize,
        wins: usize,
        top4: usize,
        rank_sum: f64,
        kills: usize,
        damage: u64,
        survival_time: f64,
        armed_count: usize,
    }

    fn parse_mode() -> TeamPreset {
        match std::env::var("SURVIVAL_MODE")
            .unwrap_or_else(|_| "squad".into())
            .to_ascii_lowercase()
            .as_str()
        {
            "solo" => TeamPreset::Solo,
            "duo" => TeamPreset::Duo,
            _ => TeamPreset::Squad,
        }
    }

    fn parse_maps() -> Vec<Ruin> {
        match std::env::var("SURVIVAL_MAP")
            .unwrap_or_else(|_| "delta".into())
            .to_ascii_lowercase()
            .as_str()
        {
            "archipelago" | "islands" => vec![Ruin::Archipelago],
            "frost" | "snow" => vec![Ruin::Frost],
            "all" => vec![Ruin::Delta, Ruin::Archipelago, Ruin::Frost],
            _ => vec![Ruin::Delta],
        }
    }

    fn build_24_bot_match(
        ruin: Ruin,
        preset: TeamPreset,
        seed: u64,
        assignments: &[Option<&'static SurvivalBotEntry>; guards::FIRST],
    ) -> Box<Game> {
        let Map::Skirmish(mut setup) = survival::solo_on(ruin) else {
            unreachable!()
        };
        setup.seed = seed;
        setup.rules.play_mode = PlayMode::Survival;
        setup.rules.team_preset = preset;
        for i in 0..guards::FIRST {
            setup.slots[i] = Slot {
                tile: ivec2(192, 192),
                role: Role::Bot(Level::Hard),
                weapon: WeaponKind::Carbine,
                armor: ArmorLevel::None,
            };
        }
        let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
        let b = g.battle.as_mut().unwrap();
        b.enable_server_authoritative();
        for (slot, &entry) in assignments.iter().enumerate() {
            b.set_survival_bot_plugin(slot, entry);
        }
        b.begin_airlift();
        g
    }

    fn run_match_and_collect(
        ruin: Ruin,
        preset: TeamPreset,
        seed: u64,
        assignments: &[Option<&'static SurvivalBotEntry>; guards::FIRST],
        max_seconds: f32,
        stats: &mut HashMap<String, BotAccum>,
    ) -> (f64, f32) {
        let mut g = build_24_bot_match(ruin, preset, seed, assignments);
        let b: &mut Battle = g.battle.as_mut().unwrap();
        let max_ticks = (max_seconds / SIM_STEP).round() as usize;
        let t0 = Instant::now();
        let mut armed_recorded = [false; guards::FIRST];
        let mut ticks_run = 0usize;

        for tick in 0..max_ticks {
            b.update(None, SIM_STEP);
            ticks_run = tick + 1;
            if tick == 5400 {
                for i in 0..guards::FIRST {
                    if b.fighters[i]
                        .as_ref()
                        .is_some_and(|f| f.loadout.active_weapon().is_some())
                    {
                        armed_recorded[i] = true;
                    }
                }
            }
            if b.is_finished() {
                break;
            }
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let mut order = [0usize; MAX_SLOTS];
        let count = b.rankings_into(&mut order);
        let winning_team = b.winning_team();

        for (rank_idx, &slot) in order[..count].iter().enumerate() {
            if slot >= guards::FIRST {
                continue;
            }
            let key = assignments[slot]
                .map(|e| e.id.to_owned())
                .unwrap_or_else(|| "hard_baseline".to_owned());
            let acc = stats.entry(key).or_default();
            acc.matches += 1;
            let place = rank_idx + 1;
            acc.rank_sum += place as f64;
            if b.is_finished() && (winning_team == Some(b.team_of(slot)) || place == 1) {
                acc.wins += 1;
            }
            if place <= 4 {
                acc.top4 += 1;
            }
            let st = b.stats[slot];
            acc.kills += st.eliminations as usize;
            acc.damage += u64::from(st.damage);
            let alive_now = b.fighters[slot].as_ref().is_some_and(|f| f.alive());
            let surv_t = if alive_now {
                b.time
            } else {
                st.eliminated_by
                    .map(|(_, t)| t)
                    .or_else(|| st.environment.map(|(_, t)| t))
                    .unwrap_or(b.time)
            };
            acc.survival_time += f64::from(surv_t);
            if armed_recorded[slot]
                || b.fighters[slot]
                    .as_ref()
                    .is_some_and(|f| f.loadout.active_weapon().is_some())
            {
                acc.armed_count += 1;
            }
        }
        let us_per_tick = (elapsed_ms * 1000.0) / ticks_run.max(1) as f64;
        (us_per_tick, b.time)
    }

    fn print_leaderboard(title: &str, stats: &HashMap<String, BotAccum>, avg_tick_us: f64) {
        let mut rows: Vec<(&String, &BotAccum)> = stats.iter().collect();
        rows.sort_by(|a, b| {
            let ra = a.1.rank_sum / a.1.matches.max(1) as f64;
            let rb = b.1.rank_sum / b.1.matches.max(1) as f64;
            ra.total_cmp(&rb)
                .then_with(|| b.1.kills.cmp(&a.1.kills))
                .then_with(|| b.1.damage.cmp(&a.1.damage))
        });
        println!("\n=== {title} (avg full-lobby tick: {avg_tick_us:.0} us / 24 bots + 20 guards) ===");
        println!(
            "{:<24} {:>5} {:>7} {:>7} {:>8} {:>7} {:>8} {:>7} {:>7}",
            "Bot ID", "Seats", "Win%", "Top4%", "AvgRank", "Kills", "Damage", "Surv(s)", "Arm%"
        );
        for (name, a) in rows {
            let n = a.matches.max(1) as f64;
            println!(
                "{:<24} {:>5} {:>6.1}% {:>6.1}% {:>8.2} {:>7.2} {:>8.0} {:>7.1} {:>6.1}%",
                name,
                a.matches,
                a.wins as f64 * 100.0 / n,
                a.top4 as f64 * 100.0 / n,
                a.rank_sum / n,
                a.kills as f64 / n,
                a.damage as f64 / n,
                a.survival_time / n,
                a.armed_count as f64 * 100.0 / n,
            );
        }
    }

    /// Always-on smoke test validating the pluggable Survival Bot SDK & every file in `bots/survival/`.
    #[test]
    fn survival_plugin_sdk_and_registry_smoke() {
        // 1. Validate every auto-discovered drop-in bot under `bots/survival/` (if any exist).
        for entry in list_survival_bots() {
            let prof = (entry.profile)();
            assert!(
                !prof.display_name.trim().is_empty(),
                "bot {} must declare a non-empty display_name",
                entry.id
            );
            let assignments = [Some(entry); guards::FIRST];
            let mut g = build_24_bot_match(Ruin::Delta, TeamPreset::Squad, 5150, &assignments);
            let b = g.battle.as_mut().unwrap();
            assert_eq!(b.slot_skins[0], prof.skin);
            assert!(b.slot_name(0).unwrap().starts_with(prof.display_name));
            for _ in 0..120 {
                b.update(None, SIM_STEP);
            }
        }

        // 2. Validate custom plugin lifecycle via an inline reference controller implementing the full SDK!
        struct SmokePlugin {
            target: Option<Vec2>,
            heard_any: bool,
        }
        impl SurvivalBotController for SmokePlugin {
            fn profile(&self) -> SurvivalBotProfile {
                SurvivalBotProfile {
                    display_name: "Smoke-Astra",
                    skin: HeroSkin::GptAstra,
                    author: "EngineTest",
                    tagline: "SDK contract smoke test",
                }
            }
            fn plan_drop(&mut self, ctx: &AirliftPlanView<'_>) -> Option<Vec2> {
                let pad = ctx.homes.first().map(|h| h.pad);
                self.target = pad;
                pad
            }
            fn drive_ground(&mut self, obs: &SurvivalView<'_>) -> SurvivalAction {
                let to_center = (obs.zone.target - obs.pos).normalize_or_zero();
                let mut act = SurvivalAction {
                    auto_loot: true,
                    radio: Some(SquadRadio {
                        sender: obs.slot,
                        tag: 7,
                        target_slot: None,
                        p0: obs.pos,
                        p1: obs.zone.target,
                    }),
                    ..Default::default()
                };
                act.input.movement = to_center;
                act.input.aim = to_center;
                if let Some(&(door, closed)) = obs.nearby_doors.first()
                    && closed
                    && center(door).distance(obs.pos) <= 42.0
                {
                    act.toggle_door = Some(door);
                }
                act
            }
            fn on_sound(&mut self, _event: SoundEvent, _my_pos: Vec2) {
                self.heard_any = true;
            }
        }
        fn smoke_profile() -> SurvivalBotProfile {
            SurvivalBotProfile {
                display_name: "Smoke-Astra",
                skin: HeroSkin::GptAstra,
                author: "EngineTest",
                tagline: "SDK contract smoke test",
            }
        }
        fn smoke_factory(_ctx: SurvivalBotContext) -> Box<dyn SurvivalBotController> {
            Box::new(SmokePlugin {
                target: None,
                heard_any: false,
            })
        }
        static SMOKE_ENTRY: SurvivalBotEntry = SurvivalBotEntry {
            id: "smoke_astra",
            profile: smoke_profile,
            factory: smoke_factory,
        };

        let mut assignments: [Option<&'static SurvivalBotEntry>; guards::FIRST] =
            [None; guards::FIRST];
        for slot in 0..4 {
            assignments[slot] = Some(&SMOKE_ENTRY);
        }
        let mut g = build_24_bot_match(Ruin::Delta, TeamPreset::Squad, 6060, &assignments);
        let b = g.battle.as_mut().unwrap();
        for slot in 0..4 {
            assert_eq!(b.slot_skins[slot], HeroSkin::GptAstra);
            assert!(b.slot_name(slot).unwrap().starts_with("Smoke-Astra"));
        }
        // Step through airlift + 10s ground gameplay -> all 4 custom plugin bots must land cleanly!
        let mut ticks = 0;
        while b.flight().is_some() && ticks < 4500 {
            b.update(None, SIM_STEP);
            ticks += 1;
        }
        assert!(b.flight().is_none());
        for _ in 0..600 {
            b.update(None, SIM_STEP);
        }
        for slot in 0..4 {
            let f = b.fighters[slot].as_ref().unwrap();
            if f.alive() {
                assert!(!b.board.blocked(f.pos, RADIUS));
            }
        }
    }

    #[test]
    #[ignore = "headless 24-contestant Survival benchmark for bot tuning"]
    fn survival_bench() {
        let bot_id = std::env::var("SURVIVAL_BOT").unwrap_or_else(|_| "hard_baseline".into());
        let entry = if bot_id.eq_ignore_ascii_case("hard_baseline") {
            None
        } else {
            Some(
                find_survival_bot(&bot_id).unwrap_or_else(|| {
                    panic!(
                        "Unknown SURVIVAL_BOT={bot_id:?}. Discovered in bots/survival/: {:?}",
                        list_survival_bots().iter().map(|e| e.id).collect::<Vec<_>>()
                    )
                }),
            )
        };
        let preset = parse_mode();
        let maps = parse_maps();
        let seeds: u64 = std::env::var("SURVIVAL_SEEDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3);
        let max_secs: f32 = std::env::var("SURVIVAL_MAX_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(survival::END + 35.0);

        let mut stats = HashMap::new();
        let mut tick_us_sum = 0.0;
        let mut runs = 0usize;
        for ruin in maps {
            for s in 0..seeds {
                let seed = 0x51a0_0001u64.wrapping_add(s * 9973);
                let mut assignments: [Option<&'static SurvivalBotEntry>; guards::FIRST] =
                    [None; guards::FIRST];
                // Half the teams run the candidate bot, half run `hard_baseline` (rotated by seed)!
                let group = match preset {
                    TeamPreset::Solo => 1,
                    TeamPreset::Duo => 2,
                    TeamPreset::Squad | TeamPreset::Custom => 4,
                };
                for slot in 0..guards::FIRST {
                    let team_idx = slot / group;
                    if (team_idx + s as usize) % 2 == 0 {
                        assignments[slot] = entry;
                    }
                }
                let (us, dur) =
                    run_match_and_collect(ruin, preset, seed, &assignments, max_secs, &mut stats);
                println!(
                    "  [{ruin:?} {preset:?} seed={seed}] finished at t={dur:.1}s ({us:.0} us/tick)"
                );
                tick_us_sum += us;
                runs += 1;
            }
        }
        print_leaderboard(
            &format!("SURVIVAL BENCH ({bot_id} vs hard_baseline, {preset:?})"),
            &stats,
            tick_us_sum / runs.max(1) as f64,
        );
    }

    #[test]
    #[ignore = "full multi-AI 24-contestant Survival Battle Royale tournament"]
    fn survival_tournament() {
        let preset = parse_mode();
        let maps = parse_maps();
        let seeds: u64 = std::env::var("SURVIVAL_SEEDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3);
        let max_secs: f32 = std::env::var("SURVIVAL_MAX_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(survival::END + 35.0);

        let mut pool: Vec<Option<&'static SurvivalBotEntry>> = vec![None]; // hard_baseline
        pool.extend(list_survival_bots().iter().map(Some));

        let mut stats = HashMap::new();
        let mut tick_us_sum = 0.0;
        let mut runs = 0usize;
        let group = match preset {
            TeamPreset::Solo => 1,
            TeamPreset::Duo => 2,
            TeamPreset::Squad | TeamPreset::Custom => 4,
        };
        for ruin in maps {
            for s in 0..seeds {
                let seed = 0x7770_0001u64.wrapping_add(s * 13337);
                let mut assignments: [Option<&'static SurvivalBotEntry>; guards::FIRST] =
                    [None; guards::FIRST];
                for slot in 0..guards::FIRST {
                    let team_idx = slot / group;
                    assignments[slot] = pool[(team_idx + s as usize) % pool.len()];
                }
                let (us, dur) =
                    run_match_and_collect(ruin, preset, seed, &assignments, max_secs, &mut stats);
                println!(
                    "  [TOURNAMENT {ruin:?} {preset:?} seed={seed}] t={dur:.1}s ({us:.0} us/tick)"
                );
                tick_us_sum += us;
                runs += 1;
            }
        }
        print_leaderboard(
            &format!("SURVIVAL MULTI-AI TOURNAMENT ({preset:?})"),
            &stats,
            tick_us_sum / runs.max(1) as f64,
        );
    }
}
