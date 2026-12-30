<div align="center">

# 🏮 Lantern Below · 灯下遗迹

**A 2D Top-Down Pixel Tactical Battle Royale & Multi-Mode Arena Shooter Built in Rust + Macroquad**

[![Version](https://img.shields.io/badge/version-v0.3.0--beta.1-f4b749?style=for-the-badge)](CHANGELOG.md)
[![Status](https://img.shields.io/badge/status-Active%20Beta-3b82f6?style=for-the-badge)](#roadmap--future-direction)
[![Rust](https://img.shields.io/badge/Rust-Edition%202024-e05d44?style=for-the-badge&logo=rust&logoColor=white)](Cargo.toml)
[![Protocol](https://img.shields.io/badge/UDP%20Protocol-v39-10b981?style=for-the-badge)](docs/SERVER_ROOMS.md)

[简体中文](README.md) · **English**

[Core Gameplay](#core-gameplay) · [Maps & Content](#whats-inside) · [Arsenal & Gunsmith](#arsenal--6-slot-gunsmith) · [Build & Run](#build--run) · [Roadmap](#roadmap--future-direction)

</div>

---

<p align="center">
  <img src="docs/showcase/three_landscapes.png" alt="Three 384x384 Survival Landscapes Showcase" width="100%" />
</p>

## 📖 Overview

**Lantern Below** is a 2D top-down pixel tactical shooter focused on **authentic gunplay, physical world interaction, acoustic stealth, and crisp pixel-art craft**. Written in pure Rust with Macroquad, it delivers a complete battle royale loop—**shared transport airlift → building looting & 6-slot Gunsmith customization → maritime vessels, diving & ice physics → PUBG-style airdrops → final circle showdowns**—while keeping binaries fast and lightweight.

**Solo play, LAN rooms, and Dedicated Servers** all run on the exact same authoritative physics, ballistics, and synchronization architecture.

---

## 🎮 Core Gameplay

### 1. Three Distinct `384×384` Survival Landscapes
Switch seamlessly between three full-scale survival maps from both Solo and Multiplayer lobbies, supporting Solo and 4-player Squads:

| Map | Scale | Terrain & Signature Mechanics |
| :--- | :---: | :--- |
| **Mist Valley** *(雾汀河谷)* | `384×384` · 56 buildings | Winding central river, interconnected village road networks, northern **stealth rice paddies & wadeable irrigation canals** |
| **Azure Archipelago** *(苍溟群岛)* | `384×384` · 64 buildings | Water-dominant island warfare: 16 broadside quays, **4 walkable ring cruise liners + 4 cargo shuttles** (with solid deck cover & gangways), **15 drivable 2-seat speedboats**, stilt water-village & underwater flanking |
| **Frost Mirror** *(霜镜雪原)* | `384×384` · 60 buildings | Frozen settlements, mining rail trestles, ski slopes & logging camps featuring **realistic ice sliding momentum & counter-braking** with distinct snow/ice footsteps |

### 2. Deep Battle Royale Loop & World Physics
- **Shared Transport Airlift & Parachuting**: All players ride a 28-second seeded flight path with tactical map pinning (`CapsLock`), public high-loot A/B markers, freefall diving (`Left Shift`), manual/auto canopy deployment (`Space`), mid-air drift control, and numbered 4-player squad telemetry.
- **Layered Environmental Mechanics**:
  - **Water & Diving**: Shallow turquoise shoals allow walking, jumping, and primary weapons; deep water drops speed to 1/3, stows primaries for sidearm/melee, and enables underwater diving (`C`) with an oxygen gauge (auto-restoring your primary back on shore).
  - **Destruction & Fire**: Interactive doors (`F`), breakable windows you can shoot through while jumping, grenade-destructible house walls & trees, hit-count destructible furniture, and **Molotov fire that spreads 2× across wooden floors and bridges** (burning locks out healing, reloading, and jumping).
  - **Acoustics & Stealth**: Gunshots and footsteps attenuate and diffract around walls by material; staying still for 2 seconds in grass, paddies, or reeds conceals you until you move or fire.
- **PUBG-Style Airdrops**: Stages 1–4 dispatch transport planes with visible flight routes, ground shadows, reinforced red-and-blue pixel crates, parachutes, and drifting red signal smoke—guaranteed Lv3 Armor, Lv3 Backpack, 2 Medkits, high-tier attachment, and an airdrop-exclusive weapon (`Frost` / `Groza` / `Mk14`).
- **Medical & Boost System**: Bandages and Medkits heal up to 70 HP (non-lethal storm damage does not interrupt healing), while Energy Drinks fill a PUBG-style boost bar to regenerate up to 100 HP.

### 3. Training Base, Custom Arenas & Developer Workshop
- **Unified Training Base** *(Solo & Co-op Multiplayer)*: Dual-row armory racks stocking all 20 weapons and 16 attachments (auto-replenishing), 4-tier armor damage-testing dummies, moving lanes, and sparring AI.
- **Custom Modes & Guard Editor**: Team Deathmatch, Control Point, hand-drawn map editor, and custom guard patrol/garrison deployment editor.
- **Developer Balance Suite & Config Hub**: Live-edit per-weapon ballistics, damage curves, fire modes, stance spreads, and all 26 independent tuning dimensions across 16 attachments—with one-click profile sharing.

---

## 🔫 What's Inside

### Arsenal & 6-Slot Gunsmith

<p align="center">
  <img src="docs/showcase/arsenal_showcase.png" alt="16-Firearm Native Pixel Arsenal" width="100%" />
</p>

<p align="center">
  <img src="docs/showcase/armory_and_combat.png" alt="Gunsmith Armory & Live Range Combat" width="100%" />
</p>

- **20 Playable Weapons**:
  - **Assault Rifles**: `Carbine (5.56)`, `AKM (7.62)`, `M16A4 (5.56 Burst/Single)`, `Groza (7.62 · Airdrop)`
  - **DMRs**: `Mini 14 (5.56)`, `SLR (7.62)`, `Mk14 (7.62 Full-Auto/Single · Airdrop)`
  - **Bolt-Action Snipers**: `Sniper (7.62)`, `Frost (.300 Magnum · Airdrop)`
  - **Shotguns**: `Pump Shotgun (12G)`, `S686 (12G Break-Action Double Barrel)`, `S12K (12G Mag-Fed)`
  - **SMGs & Sidearms**: `V-9 (9mm)`, `PP-19 Bizon (9mm 53-rd Helical)`, `MP5 (9mm)`, `Pistol (9mm)`
  - **Crossbow & Melee**: `Crossbow`, `Dagger`, `Saber`, `Spear (Thrust / Braced Charge / Charged Throw)`
- **16 Unique Real-World Firearm Recordings & Per-Weapon Suppressor Audio**: Every single firearm features its own distinct real-world gunshot sample plus a real-time acoustically filtered suppressed signature derived from its native wave. 12 firearms include animated magazine swaps, mirrored shell ejection, and break-action loading for the `S686`.
- **6-Slot Dynamic Gunsmith (16 Attachments)**:
  - Muzzle (`Muzzle Brake / Flash Hider / Suppressor / Choke`), Optic (`Red Dot / 2x / 4x / 8x`), Foregrip (`Vertical / Angled / Light`), Magazine (`Extended / Quick`), Stock (`Tactical / Light`), and Tactical (`Visible Laser Sight`).
  - Realistic per-gun attachment whitelists (freely overridable in the Developer Panel), dynamic pixel-level folding (`M16A4` detaches carry handle for optics; `Groza` mounts atop its carry handle), and sub-pixel 360° barrel/laser/flash alignment.

---

## ⌨️ Controls

| Key | Action | Key | Action |
| :--- | :--- | :--- | :--- |
| `WASD` | Move / Parachute Steer / Boat Helm | `LMB` / `RMB` | Fire (Attack) / Aim Down Sights (Charge) |
| `Left Shift` | Sprint / Freefall Dive | `R` / `B` | Reload / Switch Fire Mode (`A` · `B` · `S`) |
| `Space` | Jump & Vault / Exit Plane / Open Chute | `F` | Loot / Open Door / Airdrop / Board Boat |
| `Tab` | Backpack & Nearby Loot Panel | `CapsLock` | Full Tactical Map (Scroll Zoom · RMB Pin) |
| `C` | Dive Underwater (Uses Oxygen) | `1`–`9` | Switch Weapon & Throwable Slots |
| `Esc` | Pause Menu / Developer Settings | `F11` / `F12` | Toggle Fullscreen / Save Screenshot |

---

## 🚀 Build & Run

Requires **Rust (Edition 2024)**.

```bash
# Clone the repository (stable beta showcase on `main`, active work on `dev`)
git clone https://github.com/FyoYi/lantern-below.git
cd lantern-below

# Run the client in debug mode
cargo run --bin lantern-below

# Build optimized Release client (target/release/lantern-below.exe on Windows)
cargo build --release --bin lantern-below

# Build headless Dedicated Server (target/release/lantern-server.exe on Windows)
cargo build --release --no-default-features --features server --bin lantern-server
```

- LAN Multiplayer Guide: [`docs/LAN_PLAY.md`](docs/LAN_PLAY.md)
- Dedicated Server & Rooms: [`docs/SERVER_ROOMS.md`](docs/SERVER_ROOMS.md)
- Full Release History: [`CHANGELOG.md`](CHANGELOG.md)

---

## 🗺️ Roadmap & Future Direction

> *Lantern Below* is currently in **Active Beta** (`v0.3.0-beta.1`). Upcoming milestones:

### Phase 1 · `v0.3.x-beta` (Polish, Balance & Combat Feel)
- [ ] **Arsenal & Ammo Economy Tuning**: Balance `7.62mm` backpack stacking, TTK curves, recoil pacing, and spawn weights across all 20 weapons and 3 landscapes.
- [ ] **HUD & Armory Polish**: Add weapon category filters & golden Airdrop badges in the Armory; enrich headshot, armor-shatter, and knock feedback audio/visuals.
- [ ] **Maritime Pacing & High-Latency Smoothing**: Fine-tune Archipelago pier departure phases and online interpolation under real-world WAN jitter.

### Phase 2 · `v0.4.0-beta` (Tactical Depth, Vehicles & Weather)
- [ ] **Expanded Tactical Throwables**: Flashbangs / stun grenades and utility gear to deepen room-clearing, smoke plays, and bridge defenses.
- [ ] **Land Vehicles**: Authoritative 2-seat motorcycles / snowmobiles for *Mist Valley* and *Frost Mirror*, built on the unified multiplayer physics layer.
- [ ] **Dynamic Weather & Lighting**: Coastal fog banks, snowstorms, and dusk visibility shifts impacting sightlines and acoustic range.

### Phase 3 · `v0.5.0-beta` → `v1.0.0` (Community Ecosystem & Full Release)
- [ ] **Moddable Maps & Workshop Sharing**: One-click sharing and automatic server-to-client distribution of custom maps, guard layouts, and weapon rule packs.
- [ ] **Career Stats, Match Replay & Free-Cam Spectating**: Post-match kill timelines, replay playback, and spectator camera tools.
- [ ] **Cross-Platform Packaging & `v1.0.0` Launch**: Streamlined matchmaking, full bilingual QA pass, and official `v1.0.0` release.

---

## 🌿 Git Branching & Versioning Policy

To keep the repository clean and predictable during active beta development:

- **`main` (Public Showcase & Tested Beta Releases)**
  - Always reflects a clean, verified milestone build.
  - **Version numbers only change when `main` is updated** (using SemVer pre-release tags `0.<minor>.<patch>-beta.<n>` in `Cargo.toml`, `CHANGELOG.md`, and Git Tags such as `v0.3.0-beta.1`).
- **`dev` (Active Development Branch)**
  - All ongoing features and fixes land on `dev` (short-lived `feat/*` or `fix/*` branches are pruned once merged back into `dev`), without bumping public release version numbers.

---

## 📄 Credits & Attributions

- Embedded Simplified Chinese typography uses a subset of **Noto Sans SC** ([`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)).
- Firearm, mechanical reload, and ambient audio assets are curated from open-source game communities and CC0 / public-domain libraries. Powered by [Macroquad](https://docs.rs/macroquad/latest/macroquad/).
