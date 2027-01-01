//! Shared survival simulation. Geometry in world pixels, times in authority seconds.
use super::*;
use crate::editor::{Setup, board::TILE, delta, ruins::Ruin};

#[cfg(test)]
thread_local!{pub(crate) static TEST_BERTH:std::cell::Cell<Option<IVec2>>=const{std::cell::Cell::new(None)};}
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_LANE_SEEDS: std::cell::Cell<[Option<u64>; 2]> = const { std::cell::Cell::new([None; 2]) };
    pub(crate) static TEST_AIRLIFT_SEED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}
pub fn seed() -> u64 {
    #[cfg(test)]
    {
        let [first, rematch] = TEST_LANE_SEEDS.take();
        TEST_LANE_SEEDS.set([rematch, None]);
        if let Some(seed) = first { return seed; }
    }
    #[cfg(test)]
    if let Some(seed) = TEST_AIRLIFT_SEED.get() { return seed; }
    #[cfg(test)]
    if TEST_BERTH.get().is_some() && let Ok(value)=std::env::var("LANTERN_QUAY_SEED") {
        return value.parse().expect("quay replay seed");
    }
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0; 8];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("system entropy");
    u64::from_le_bytes(bytes)
}
pub fn bot_skin(slot: usize, seed: u64) -> HeroSkin {
    let idx = (slot.wrapping_mul(3) ^ ((seed as usize) & 0xff)) % HeroSkin::ALL.len();
    HeroSkin::ALL[idx]
}

pub fn bot_callsign(slot: usize, _seed: u64) -> String {
    format!("AI-{:02}", slot + 1)
}

/// Fills every unoccupied Survival contestant seat (`0..guards::FIRST`, skipping `blocked`)
/// with a Hard-difficulty Battle Royale contestant bot.
pub fn backfill_survival_slots(slots: &mut [Slot; MAX_SLOTS], blocked: &[bool; MAX_SLOTS]) {
    for i in 0..guards::FIRST {
        if slots[i].role == Role::Empty && !blocked[i] {
            slots[i] = Slot {
                tile: ivec2(192, 192),
                role: Role::Bot(Level::Hard),
                weapon: WeaponKind::Carbine,
                armor: ArmorLevel::None,
            };
        }
    }
}

pub fn solo() -> Map {
    solo_on(Ruin::Delta)
}
pub fn solo_on(ruin: Ruin) -> Map {
    let mut slots = [Slot::empty(IVec2::ZERO); MAX_SLOTS];
    slots[0] = Slot {
        tile: ivec2(192, 192),
        role: Role::Human,
        weapon: WeaponKind::Carbine,
        armor: ArmorLevel::None,
    };
    Map::Skirmish(Setup {
        slots,
        seed: seed(),
        board: ruin.board(),
        fog_of_war: true,
        config: Default::default(),
        rules: MatchRules {
            play_mode: PlayMode::Survival,
            ..Default::default()
        },
    })
}

/// Live Solo Survival entry: 1 human + 23 Hard rival bots = 24 full contestants
/// (excluding up to 20 stationary guards).
pub fn solo_filled(ruin: Ruin) -> Map {
    let Map::Skirmish(mut setup) = solo_on(ruin) else {
        unreachable!()
    };
    backfill_survival_slots(&mut setup.slots, &[false; MAX_SLOTS]);
    Map::Skirmish(setup)
}

struct Roll(u64);
impl Roll {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((x ^ (x >> 31)) >> 32) as usize
    }
    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.next() % list.len()]
    }
}

fn reachable(survey: delta::Survey, p: IVec2) -> bool {
    static SNOW: std::sync::OnceLock<Vec<u16>>=std::sync::OnceLock::new();
    if survey==delta::Survey::Frost{return SNOW.get_or_init(||delta::with_open_doors(survey.map().board).distances(ivec2(192,192)))[crate::editor::board::index(p)]!=u16::MAX;}
    static ISLANDS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    if survey == delta::Survey::Archipelago {
        return ISLANDS
            .get_or_init(|| delta::with_open_doors(survey.map().board).distances(ivec2(184, 174)))
            [crate::editor::board::index(p)]
            != u16::MAX;
    }
    static DIST: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    DIST.get_or_init(|| delta::with_open_doors(survey.map().board).distances(ivec2(192, 192)))
        [crate::editor::board::index(p)]
        != u16::MAX
}

fn sectors(board: &Board, r: &mut Roll, count: usize) -> ([Vec2; 2], Vec<IVec2>) {
    let survey = board.survey().unwrap();
    if survey != delta::Survey::Delta {
        let mut points = survey.points(32);
        for i in 1..points.len() {
            points.swap(i, r.next() % (i + 1));
        }
        points.truncate(count - 2);
        let mut sites = survey
            .map()
            .homes
            .iter()
            .map(|&(x, y, w, h)| ivec2(x + w / 2, y + h / 2))
            .filter(|p| {
                (p.x - 192).abs().max((p.y - 192).abs()) > 110
                    && !points.contains(p)
                    && !board.blocked(center(*p), RADIUS)
                    && !board.water(center(*p))
                    && reachable(survey, *p)
            })
            .collect::<Vec<_>>();
        let rich = std::array::from_fn(|_| center(sites.swap_remove(r.next() % sites.len())));
        points.extend(rich.map(crate::editor::board::cell));
        for i in 1..points.len() {
            points.swap(i, r.next() % (i + 1));
        }
        return (rich, points);
    }
    let mut points = Vec::new();
    // Sample each of twenty strata before drawing additional sites.
    for k in 0..count {
        let x = (k % 5) as i32 * 76 + 3;
        let y = (k % 20 / 5) as i32 * 94 + 3;
        let sites = survey
            .map()
            .homes
            .iter()
            .map(|&(a, b, w, h)| ivec2(a + w / 2, b + h / 2))
            .filter(|p| {
                (x + 4..x + 72).contains(&p.x)
                    && (y + 4..y + 90).contains(&p.y)
                    && !points.contains(p)
            })
            .collect::<Vec<_>>();
        // Keep a reed-bank insertion alongside the indoor and upland sectors.
        let mut p = if k == 7 {
            ivec2(164 + (r.next() % 2) as i32, 125)
        } else if sites.is_empty() {
            ivec2(
                x + 5 + (r.next() % 65) as i32,
                y + 5 + (r.next() % 83) as i32,
            )
        } else {
            r.pick(&sites)
        };
        while !reachable(survey, p)
            || board.blocked(center(p), RADIUS)
            || board.water(center(p))
            || points.iter().any(|q| (p - *q).length_squared() < 100)
        {
            p = ivec2(
                x + 5 + (r.next() % 65) as i32,
                y + 5 + (r.next() % 83) as i32,
            );
        }
        points.push(p);
    }
    let mut edge = points
        .iter()
        .copied()
        .filter(|p| {
            (p.x - 192).abs().max((p.y - 192).abs()) > 110
                && survey
                    .map()
                    .homes
                    .iter()
                    .any(|&(x, y, w, h)| *p == ivec2(x + w / 2, y + h / 2))
        })
        .collect::<Vec<_>>();
    assert!(edge.len() >= 2);
    let rich = std::array::from_fn(|_| center(edge.swap_remove(r.next() % edge.len())));
    for i in 1..points.len() {
        points.swap(i, r.next() % (i + 1));
    }
    (rich, points)
}

pub mod fleet;
pub mod airlift;
pub mod bots;
#[cfg(test)]
thread_local!{pub(crate) static TEST_GROUND_START:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
mod supply;
pub use supply::*;
pub struct Round {
    pub flight:Option<airlift::Flight>,
    pub bot_ai: [bots::SurvivalBot; guards::FIRST],
    pub bot_helms: [Vec2; guards::FIRST],
    pub custom_bots: [Option<Box<dyn crate::bots::survival_sdk::SurvivalBotController>>; guards::FIRST],
    pub squad_radio_prev: Vec<(u8, crate::bots::survival_sdk::SquadRadio)>,
    pub boats:Vec<fleet::Boat>,
    pub helm:Vec2,
    pub air: Airspace,
    pending: Vec<(f32,Vec2)>,
    launched: usize,
    pub posts:Vec<guards::Post>,
    pub revision:u32,
    pub editable:bool,

    pub debug_routes: bool,
    pub warnings: Vec<(u8,u8,u8)>,
    pub guard_positions: Vec<[f32;2]>,
    pub seed:u64,
    pub online_alive: Option<u8>,
    pub rich: [Vec2; 2],
    pub players: usize,
    pub focus: Vec2,
    pulse: f32,
}
pub struct Zone {
    pub center: Vec2,
    pub radius: f32,
    pub target: Vec2,
    pub next: f32,
    pub seconds: f32,
    pub moving: bool,
    pub damage: u32,
    pub progress: f32,
    pub stage: usize,
}
// wait, move, destination radius in tiles, damage per second
const STAGES: [(f32, f32, f32, u32); 6] = [
    (105., 115., 135., 1),
    (60., 80., 74., 2),
    (40., 55., 36., 4),
    (20., 30., 12., 7),
    (12., 20., 4., 12),
    (15., 15., 0., 25),
];
pub const END: f32 = {
    let mut i = 0;
    let mut seconds = 0.;
    while i < STAGES.len() {
        seconds += STAGES[i].0 + STAGES[i].1;
        i += 1;
    }
    seconds
};
impl Round {
    pub fn zone(&self, mut time: f32) -> Zone {
        let start = Vec2::splat(delta::N as f32 * TILE / 2.);
        let mut radius = 272. * TILE;
        let mut center = start;
        for (i, (wait, duration, tiles, damage)) in STAGES.into_iter().enumerate() {
            let next = tiles * TILE;
            let target = start.lerp(self.focus, 1. - tiles / 272.);
            if time < wait + duration || i + 1 == STAGES.len() {
                let t = ((time - wait) / duration).clamp(0., 1.);
                return Zone {
                    progress: if time < wait { time / wait } else { t },
                    stage: i + 1,
                    center: center.lerp(target, t),
                    radius: radius + (next - radius) * t,
                    target,
                    next,
                    seconds: (if time < wait { wait } else { wait + duration } - time).max(0.),
                    moving: time >= wait,
                    damage,
                };
            }
            time -= wait + duration;
            radius = next;
            center = target;
        }
        unreachable!()
    }
}
impl Battle {
    pub(super) fn init_survival(&mut self, seed: u64) {
        let mut r = Roll(seed);
        let players = self.fighters[..guards::FIRST].iter().flatten().count();
        let (rich, points) = sectors(&self.board, &mut r, players.max(20));
        self.spawn_points = points;
        self.selected_spawn.fill(None);
        self.prep_timer = 20.;
        let survey = self.board.survey().unwrap_or(delta::Survey::Delta);
        let mut custom_bots: [Option<Box<dyn crate::bots::survival_sdk::SurvivalBotController>>;
            guards::FIRST] = std::array::from_fn(|_| None);
        for (i, seat) in self.fighters.iter_mut().enumerate() {
            let Some(f) = seat.as_mut() else { continue };
            if i >= guards::FIRST && f.slot.role.is_bot() {
                f.hp = 0.;

                let caliber = AmmoCaliber::for_weapon(f.slot.weapon).unwrap();
                f.inventory
                    .add_item(crate::inventory::InvItemKind::Ammo { caliber, count: 60 });
                continue;
            }
            if f.slot.role.is_bot() && i < guards::FIRST {
                let team = self.rules.teams[i];
                if let Some(entry) = crate::bots::survival_sdk::pick_survival_bot_for_seat(
                    i,
                    team,
                    self.rules.team_preset,
                    seed,
                ) {
                    let ctrl = (entry.factory)(crate::bots::survival_sdk::SurvivalBotContext {
                        slot: i,
                        team,
                        seed,
                        preset: self.rules.team_preset,
                        survey,
                    });
                    let prof = ctrl.profile();
                    self.slot_skins[i] = prof.skin;
                    if self.slot_names[i].is_none() {
                        self.slot_names[i] = Some(format!("{}-{:02}", prof.display_name, i + 1));
                    }
                    custom_bots[i] = Some(ctrl);
                } else if self.slot_names[i].is_none() {
                    self.slot_names[i] = Some(bot_callsign(i, seed));
                    self.slot_skins[i] = bot_skin(i, seed);
                }
            }
            f.loadout = Loadout::empty();
            f.armor = ArmorState::NONE;
            f.inventory.clear();
        }
        let islands = self.board.survey() == Some(delta::Survey::Archipelago);
        let mut focus = center(if islands {
            ivec2(184, 174)
        } else {
            ivec2(192, 192)
        });
        for _ in 0..256 {
            let p = ivec2(32 + (r.next() % 319) as i32, 32 + (r.next() % 319) as i32);
            if !self.board.ice(p) && !self.board.water(center(p))
                && !self.board.blocked(center(p), TILE * 1.5)
                && (!islands
                    || (-5..=5)
                        .flat_map(|x| (-5..=5).map(move |y| p + ivec2(x, y)))
                        .filter(|&q| !self.board.water(center(q)) && !self.board.wall(q))
                        .count()
                        >= 80)
            {
                focus = center(p);
                break;
            }
        }
        let boats = if islands && self.board.cell_kind(ivec2(0,0))==crate::editor::board::CellKind::StoneHigh {
            fleet::fresh()
        } else {
            vec![]
        };
        // Pre-round and first-snapshot queries already use the ship poses.
        fleet::sync_decks(&mut self.board, &boats);
        self.survival = Some(Round {
            flight:None,
            bot_ai: std::array::from_fn(|_| bots::SurvivalBot::default()),
            bot_helms: [Vec2::ZERO; guards::FIRST],
            custom_bots,
            squad_radio_prev: Vec::new(),
            boats, helm:Vec2::ZERO,
            air: Default::default(),
            pending: vec![],
            launched: 0,
            posts: if self.board.survey()!=Some(delta::Survey::Delta) {
                guards::defaults(&self.board, seed)
            } else {
                crate::profile::current(|p| p.guards.clone()).unwrap_or_else(crate::profile::local)
            },
            revision: 0,
            editable: self.board.survey()==Some(delta::Survey::Delta),
            debug_routes: false,
            warnings: vec![],
            guard_positions: vec![],
            seed,
            online_alive: None,
            rich,
            players,
            focus,
            pulse: 0.,
        });
        self.stock_homes(&mut r, rich);
    }

    /// Explicitly assigns a pluggable Survival bot plugin (or `None` for built-in Hard AI)
    /// to contestant seat `slot`, syncing its declared `HeroSkin` and `display_name`.
    pub fn set_survival_bot_plugin(
        &mut self,
        slot: usize,
        entry: Option<&crate::bots::survival_sdk::SurvivalBotEntry>,
    ) {
        if slot >= guards::FIRST {
            return;
        }
        let Some(survey) = self.board.survey() else {
            return;
        };
        let team = self.team_of(slot);
        let preset = self.rules.team_preset;
        let Some(round) = self.survival.as_mut() else {
            return;
        };
        let seed = round.seed;
        if let Some(entry) = entry {
            let ctrl = (entry.factory)(crate::bots::survival_sdk::SurvivalBotContext {
                slot,
                team,
                seed,
                preset,
                survey,
            });
            let prof = ctrl.profile();
            self.slot_skins[slot] = prof.skin;
            self.slot_names[slot] = Some(format!("{}-{:02}", prof.display_name, slot + 1));
            round.custom_bots[slot] = Some(ctrl);
        } else {
            round.custom_bots[slot] = None;
            self.slot_skins[slot] = bot_skin(slot, seed);
            self.slot_names[slot] = Some(bot_callsign(slot, seed));
        }
    }

    pub(super) fn deploy_survival(&mut self, dt: f32) {
        let islands=self.board.survey()==Some(delta::Survey::Archipelago);
        self.prep_timer = (self.prep_timer - dt).max(0.);
        if self.prep_timer > 0. && !self.all_active_prep_ready() {
            return;
        }
        self.prep_timer = 0.;
        let mut landed: Vec<IVec2> = Vec::new();
        let round=self.survival.as_ref().unwrap();
        let mut rng=Roll(round.seed);
        let mut starts=vec![];
        for post in &round.posts{
            let mut tiles=if post.zone{post.floors(&self.board)}else if post.spread{post.preview(&self.board)}else{vec![post.tile(0)]};
            for j in 0..post.count as usize{
                let t=if post.zone{let index=rng.next()%tiles.len();tiles.swap_remove(index)}else{tiles[tiles.len()*j/post.count as usize]};
                starts.push(t);
            }
        }
        for i in 0..MAX_SLOTS {
            let Some(f) = self.fighters[i].as_mut() else {
                continue;
            };
            if i>=guards::FIRST && f.slot.role.is_bot(){
                if let Some(post)=guards::roster(&self.survival.as_ref().unwrap().posts).nth(i-guards::FIRST){
                    let rank=guards::roster(&self.survival.as_ref().unwrap().posts).take(i-guards::FIRST).filter(|q|std::ptr::eq(*q,post)).count();
                    use crate::inventory::{Medicine,InvItemKind as Item,BagEntry};
                    let m=post.members.get(rank).copied().unwrap_or_default();
                    f.patrol.depart=if post.spread || post.zone{0.}else{rank as f32};
                    f.pos=center(starts[i-guards::FIRST]);f.previous=f.pos;f.hp=m.hp as f32;
                    f.patrol.hp=m.hp; f.patrol.damage=m.damage;
                    self.slot_skins[i]=HeroSkin::ALL[m.skin as usize];
                    f.armor=ArmorState::from_level([ArmorLevel::None,ArmorLevel::Lv1,ArmorLevel::Lv2,ArmorLevel::Lv3][m.armor as usize]);
                    f.inventory.clear();
                    f.inventory.backpack=BackpackKind::ALL.get((m.pack as usize).wrapping_sub(1)).copied();
                    f.loadout=Loadout::empty();
                    let mut give=|kind|{let id=1+f.inventory.items.len() as u32;f.inventory.items.push(BagEntry{id,kind});};
                    for (a,w) in m.guns.iter().enumerate(){
                        if let Some(w)=*w{
                            f.loadout.slots[a*2]=Some(SlotEntry::weapon(w));
                            if let Some(caliber)=AmmoCaliber::for_weapon(w) && m.ammo[a]>0{give(Item::Ammo{caliber,count:m.ammo[a]});}
                        }
                    }
                    for j in 0..3{
                        if m.meds[j]>0{give(Item::Med(Medicine::ALL[j],m.meds[j]));}
                        if m.throws[j]>0{give(Item::Throwable{kind:GrenadeKind::ALL[j],count:m.throws[j]});}
                    }
                    f.loadout.active=if m.guns[0].is_some(){0}else{2};
                    f.slot.weapon=f.loadout.active_weapon().unwrap_or(WeaponKind::Dagger);
                    f.arm=Arm::new(f.slot.weapon,&self.tuning,&self.profiles);
                    if post.zone{f.patrol.stops=post.floors(&self.board);let len=f.patrol.stops.len();f.patrol.stops.rotate_left(rng.next()%len);}
                    if post.spread && !post.zone{f.patrol.next=(rank*post.points.len()/post.count as usize+1)%post.points.len();}
                    f.camera_offset=initial_camera_offset(f.pos,self.board.size());
                }
                continue;
            }
            let k = match self.selected_spawn[i] {
                Some(SpawnChoice::Point(k)) => k,
                _ => (0..self.spawn_points.len())
                    .map(|j| (j + i * 7) % self.spawn_points.len())
                    .find(|&k| !self.selected_spawn.contains(&Some(SpawnChoice::Point(k))))
                    .unwrap(),
            };
            self.selected_spawn[i] = Some(SpawnChoice::Point(k));
            let anchor = self.spawn_points[k];
            let p = (0i32..=383)
                .flat_map(|d| {
                    (-d..=d).flat_map(move |x| {
                        [-(d - x.abs()), d - x.abs()].map(|y| anchor + ivec2(x, y))
                    })
                })
                .find(|&p| {
                    self.board.in_bounds(p)
                        && !self.board.blocked(center(p), RADIUS)
                        && !self.board.ice(p) && !self.board.water(center(p))
                        // A passable edge of a tree tile is not a navigable landing cell.
                        && (!islands || (!self.board.shallow(center(p))
                            && reachable(delta::Survey::Archipelago,p)))
                        && ((p-anchor).length_squared()>144 || starts.iter().all(|q|(p-*q).length_squared()>=64))
                        && landed.iter().all(|q| (p - *q).length_squared() >= 16)
                })
                .unwrap();
            #[cfg(test)]
            let p=TEST_BERTH.get().unwrap_or(p);
            landed.push(p);
            f.pos = center(p);
            f.previous = f.pos;
            f.hp = max_hp();
            f.camera_offset = initial_camera_offset(f.pos, self.board.size());
            f.facing = (self.survival.as_ref().unwrap().focus - f.pos)
                .try_normalize()
                .unwrap_or(Vec2::X);
        }
    }
    pub(crate) fn forfeit(&mut self, i: usize) {
        if let Some(r)=self.survival.as_mut() && let Some(f)=r.flight.as_mut(){
            f.crew.retain(|a| a.slot as usize!=i);
            if f.crew.is_empty() { r.flight=None; }
        }
        self.selected_spawn[i] = None;
        self.score_hit_with_cause(
            i,
            i,
            u32::MAX,
            Vec2::ZERO,
            DamageSource::Bullet,
            Some(KillCause::Storm),
            false,
        );
    }
    // Storm resolves first. Only a living diver can take the second pulse.
    pub(super) fn drowning_damage(&mut self, dt: f32) {
        for i in 0..guards::FIRST {
            let Some(f) = self.fighters[i].as_mut() else { continue };
            let surfaced = self.server_authoritative && !self.human_inputs[i].is_some_and(|input| input.dive);
            if !f.alive() || !f.diving || f.oxygen > 0. || surfaced {
                f.drown = 0.;
                continue;
            }
            f.drown += dt;
            if f.drown + 0.00001 >= 0.5 {
                f.drown = (f.drown - 0.5).max(0.);
                let damage = self.score_hit_with_cause(
                    i, i, 12 * u32::from(HEALTH_UNITS_PER_POINT), Vec2::ZERO,
                    DamageSource::Bullet, Some(KillCause::Drowning), false,
                );
                if damage > 0 {
                    self.impacts.push((i, i, damage));
                }
            }
        }
    }
    pub(super) fn storm_damage(&mut self, dt: f32) {
        let round = self.survival.as_mut().unwrap();
        round.pulse += dt;
        if round.pulse + 0.00001 < 1. {
            return;
        }
        round.pulse -= 1.;
        let z = round.zone(self.time);
        for i in 0..guards::FIRST {
            if self.fighters[i].as_ref().is_some_and(|f| {
                f.hp > 0. && (z.radius <= 0. || f.pos.distance(z.center) > z.radius)
            }) {
                self.score_hit_with_cause(
                    i,
                    i,
                    z.damage * u32::from(HEALTH_UNITS_PER_POINT),
                    Vec2::ZERO,
                    DamageSource::Bullet,
                    Some(KillCause::Storm),
                    false,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editor::board::{cell, index},
        game::{Controls, Game, Phase},
        net::protocol::SIM_STEP,
        profile::Profile,
    };
    fn game(seed: u64, online: bool) -> Box<Game> {
        let Map::Skirmish(mut setup) = solo() else {
            unreachable!()
        };
        setup.seed = seed;
        if online {
            setup.slots[1] = setup.slots[0];
        }
        let p = Profile::legacy();
        let mut g = Box::new(Game::with_tuning(
            Map::Skirmish(setup),
            p.tuning,
            p.targets,
            p.weapons,
        ));
        if online {
            g.battle.as_mut().unwrap().enable_server_authoritative();
        }
        g
    }
    #[test]
    fn survival_pickup_preview_matches_authority() {
        let mut world = game(117, true);
        let b = world.battle.as_mut().unwrap();
        b.begin_airlift();
        let held = Loadout::single_weapon(WeaponKind::Carbine);
        let pos = b.fighters[0].as_ref().unwrap().pos;
        assert!(b.interaction_at(pos, &held).is_none());
        assert!(b.take_nearest_human_interact().is_none());
        b.survival.as_mut().unwrap().flight = None;
        b.set_inventory_slot(Some(0));
        let pos = center(ivec2(6, 6));
        b.board = Board::blank();
        let actor = b.fighters[0].as_mut().unwrap();
        actor.pos = pos;
        actor.loadout = held;
        let gun = DropItem::Slot(SlotEntry::weapon(WeaponKind::Shotgun));
        let compatible = DropItem::Ammo {
            caliber: AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap(), count: 30,
        };
        let other = DropItem::Ammo { caliber: AmmoCaliber::Gauge12, count: 8 };
        for ordered in [[gun, compatible, other], [other, compatible, gun], [compatible, gun, other]] {
            b.drops.clear();
            for item in ordered {
                b.push_ground_drop(pos, item);
                b.drops.last_mut().unwrap().ttl = 10.;
            }
            for expected in [gun, compatible, other] {
                let Some(Interaction::Ground(i)) = b.interaction_at(pos, &held) else { panic!() };
                assert_eq!(b.drops[i].item, expected);
                assert_eq!(b.take_nearest_human_interact().unwrap().1, Some(expected));
            }
            assert!(b.interaction_at(pos, &held).is_none());
        }
    }

    #[test]
    fn airlift_last_squad_survives() {
        for (preset, count, size) in [
            (TeamPreset::Solo, 16, 1),
            (TeamPreset::Duo, 4, 2),
            (TeamPreset::Squad, 7, 2),
            (TeamPreset::Squad, 8, 4),
            (TeamPreset::Squad, 16, 4),
        ] {
            let Map::Skirmish(mut setup) = solo() else { unreachable!() };
            setup.rules.team_preset = preset;
            let first = setup.slots[0];
            setup.slots[..count].fill(first);
            let mut game = Box::new(Game::for_map(Map::Skirmish(setup)));
            let b = game.battle.as_mut().unwrap();
            b.enable_server_authoritative();
            b.begin_airlift();
            assert_eq!(b.survivors(), count);
            assert_eq!(b.has_multi_member_teams(), size > 1);
            for i in 0..count {
                assert_eq!(b.team_of(i) as usize, i / size);
                assert!(!b.same_team(i, guards::FIRST));
            }
            for i in (size..count).rev() {
                assert!(!b.is_finished());
                b.forfeit(i);
                assert!(!b.airborne(i));
            }
            assert_eq!(b.survivors(), size);
            assert!(b.is_finished());
            assert_eq!(b.winning_team(), Some(0));
            b.survival.as_mut().unwrap().online_alive = Some((size + 1) as u8);
            assert!(!b.is_finished());
        }
    }

    #[test]
    fn landscapes_ice_stops_and_history() {
        for (ruin, at) in [
            (Ruin::Frost, ivec2(180, 188)),
            (Ruin::Delta, ivec2(157, 175)),
            (Ruin::Archipelago, ivec2(184, 174)),
        ] {
            let mut g = Game::for_map(solo_on(ruin));
            let player = &mut g.player;
            player.pos = center(at);
            let board = ruin.board();
            assert_eq!(board.ice(at), ruin == Ruin::Frost);
            for _ in 0..20 {
                player.move_intent(g.map, Vec2::X * 132., SIM_STEP);
            }
            let start = player.pos;
            for _ in 0..60 {
                player.move_intent(g.map, Vec2::ZERO, SIM_STEP);
            }
            let coast = start.distance(player.pos);
            println!("{ruin:?} coast {coast}px");
            if ruin == Ruin::Frost {
                assert!((36.0..62.0).contains(&coast), "Frost coast {coast}");
            } else {
                assert_eq!(coast, 0.);
            }
            assert_eq!(
                Board::decode(&board.encode()).unwrap().survey(),
                board.survey()
            );
        }
    }
    #[test]
    fn landscapes_geometry_and_supply() {
        use delta::Survey::*;
        for (r, s) in [
            (Ruin::Frost, Frost),
            (Ruin::Delta, Delta),
            (Ruin::Archipelago, Archipelago),
        ] {
            let load = std::time::Instant::now();
            let (board, points) = r.packet().decode().unwrap();
            let load = load.elapsed();
            assert_eq!(board.survey(), Some(s));
            let b = delta::with_open_doors(board);
            let dist = b.distances(points[0]);
            for t in points {
                assert!(
                    !b.blocked(center(t), RADIUS)
                        && !b.water(center(t))
                        && !b.ice(t)
                        && dist[index(t)] != u16::MAX,
                    "{r:?} {t:?}"
                );
            }
            for &(x, y, _) in &s.towns() {
                assert!(
                    (-6..=6).any(|u| (-6..=6).any(|v| dist[index(ivec2(x + u, y + v))] != u16::MAX))
                );
            }
            for &p in b.house_doors().iter().chain(b.house_panes()) {
                assert!(
                    [IVec2::X, IVec2::Y]
                        .iter()
                        .any(|&d| [p - d, p + d].iter().all(|&q| dist[index(q)] != u16::MAX)),
                    "{r:?} threshold {p:?}"
                );
            }
            let mut roads = 0;
            for y in 1..383 {
                for x in 1..383 {
                    let p = ivec2(x, y);
                    if !b.wall(p) {
                        assert_ne!(dist[index(p)], u16::MAX, "{r:?} {p:?}");
                    }
                    if matches!(s.art(x,y),b'r'|b'P'|b'p'|b'x'|b'K') {
                        assert!(!b.blocked(center(p),RADIUS) && !b.water(center(p)) && !b.ice(p),"{r:?} road {p:?}");
                        for d in [IVec2::X,IVec2::Y] {
                            if matches!(s.art(x+d.x,y+d.y),b'r'|b'P'|b'p'|b'x'|b'K') {
                                let mut q=center(p);
                                for _ in 0..16 { q=b.move_body(q,d.as_vec2()*2.); }
                                assert_eq!(q,center(p+d),"{r:?} road {p:?} heading {d:?}");
                            }
                        }
                    }
                    if matches!(s.art(x, y), b'r' | b'P') {
                        roads += 1;
                        assert!(
                            s.map()
                                .homes
                                .iter()
                                .all(|&(u, v, w, h)| !(u - 2..u + w + 2).contains(&x)
                                    || !(v - 2..v + h + 2).contains(&y))
                        );
                    }
                }
            }
            let start = std::time::Instant::now();
            let mut crates = 0;
            let mut max = 0f32;
            let mut worst = 0f32;
            let mut worst_first = 0f32;
            let open = delta::with_open_doors(board);
            // A soak adds seeds; it cannot shorten the standard matrix.
            let extra = std::env::var("LANDSCAPE_EXTRA_SEEDS").map_or(0, |v|v.parse::<u64>().unwrap());
            let rounds = 32 + extra;
            for seed in 0..rounds {
                let Map::Skirmish(mut setup) = solo_on(r) else {
                    unreachable!()
                };
                setup.seed = seed;
                let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
                let b = g.battle.as_mut().unwrap();
                if seed % 2 == 1 {
                    b.enable_server_authoritative();
                }
                let round = b.survival.as_ref().unwrap();
                assert!(
                    !board.water(round.focus)
                        && !board.ice(cell(round.focus))
                        && !board.blocked(round.focus, RADIUS)
                );
                assert!(
                    round.posts.iter().all(|p| p.valid(&board)),
                    "{r:?} seed {seed}"
                );
                let path = open.distances(cell(round.focus));
                for &p in &b.spawn_points {
                    // Follow a cardinal shortest route, including the cost of swimming.
                    let mut q = p;
                    let mut seconds = 0f32;
                    let mut first = 0f32;
                    while q != cell(round.focus) {
                        let zone = round.zone(seconds);
                        assert!(
                            center(q).distance(zone.center) <= zone.radius,
                            "{r:?} {seed} {p:?} behind storm at {seconds}s"
                        );
                        if center(q).distance(round.zone(0.).target) > round.zone(0.).next {
                            first = seconds;
                        }
                        seconds += TILE
                            / if board.deep(center(q)) {
                                44.
                            } else if board.shallow(center(q)) {
                                66.
                            } else {
                                132.
                            };
                        q = [IVec2::X, IVec2::Y, -IVec2::X, -IVec2::Y]
                            .into_iter()
                            .map(|d| q + d)
                            .find(|&v| path[index(v)] == path[index(q)] - 1)
                            .unwrap();
                    }
                    worst = worst.max(seconds);
                    worst_first = worst_first.max(first);
                    assert!(
                        !board.water(center(p)) && !board.ice(p) && !board.blocked(center(p), RADIUS)
                    );
                    let zone = round.zone(0.);
                    max = max.max((center(p).distance(zone.target) - zone.next).max(0.) / 132.);
                }
                for d in &b.drops {
                    let p = cell(d.pos);
                    assert_eq!(s.art(p.x, p.y), b'i');
                }
                b.deploy_survival(21.);
                assert!(
                    b.fighters
                        .iter()
                        .flatten()
                        .filter(|f| f.hp > 0.)
                        .all(|f| !board.water(f.pos)
                            && !board.ice(cell(f.pos))
                            && !board.blocked(f.pos, RADIUS)),
                    "landing {r:?} {seed}"
                );
                let mut time = 0.;
                for (i, (wait, moving, _, _)) in STAGES.into_iter().take(4).enumerate() {
                    b.time = time;
                    b.step_airspace();
                    let round = b.survival.as_ref().unwrap();
                    let z = round.zone(time);
                    assert_eq!(round.launched, i + 1);
                    assert!(!round.pending.is_empty(), "{r:?} {seed} {i}");
                    for &(_, p) in &round.pending {
                        assert!(
                            !board.water(p)
                                && !board.ice(cell(p))
                                && !board.blocked(p, TILE)
                                && p.distance(z.target) <= z.next
                                && p.distance(z.center) <= z.radius
                        );
                        crates += 1;
                    }
                    b.time += 31.;
                    b.step_airspace();
                    time += wait + moving;
                }
            }
            println!(
                "{r:?} first decode {load:?}, {rounds} rounds {:?}, {crates} crates, {roads} main tiles, doors {} windows {} open run {max:.2}s, route first {worst_first:.2}s, focus {worst:.2}s",
                start.elapsed(),
                b.house_doors().len(),
                b.house_panes().len()
            );
        }
    }
    #[test]
    fn landscapes_swimmers_outside_ramps_and_hulls(){
        let mut g=Box::new(Game::for_map(solo_on(Ruin::Archipelago)));
        let b=g.battle.as_mut().unwrap();
        b.deploy_survival(21.);
        b.step_fleet(SIM_STEP);
        let ship=&b.survival.as_ref().unwrap().boats[0];
        let d=ship.deck();
        let mid=ship.pier().lerp(ship.pos(),0.32);
        let side=(ship.pos()-ship.pier()).normalize().perp();
        let from=mid+side*33.;
        assert!(b.board.water(from)&&!d.walkway(from));
        for h in [0.,12.,27.]{
            let p=b.map_view().move_body(from,-side*55.,RADIUS,h);
            assert!(!d.walkway(p));
        }
        assert!(!d.walkway(d.part_water(mid)));
        let f=b.fighters[0].as_mut().unwrap();
        // Begin in deep water just beyond the enlarged stem.
        f.pos=d.world(vec2(crate::editor::deck::HULL_RADIUS+4.,0.));
        assert!(!d.holds(f.pos) && b.board.deep(f.pos));
        f.diving=true;
        for _ in 0..540 {
            b.step_fleet(SIM_STEP);
            let f=b.fighters[0].as_ref().unwrap();
            assert!(!b.board.on_cruise(f.pos));
            assert!(f.diving);
        }
    }
    #[test]
    fn landscapes_gangway_retraction() {
        // Four independent outcomes when a ship leaves. A player remaining
        // on the fixed wharf stays dry, one swims, one wades, one aboard sails.
        for server in [false,true] {
            for distance in [62.,96.,128.,192.] {
                let mut g=Box::new(Game::for_map(solo_on(Ruin::Archipelago)));
                let b=g.battle.as_mut().unwrap();
                if server { b.enable_server_authoritative(); }
                b.deploy_survival(21.);
                for v in b.survival.as_ref().unwrap().boats.iter().filter(|v|v.line.is_some()) {
                    assert!(b.aboard(v.gate()) && b.aboard(v.pier()));
                }
                let v=&mut b.survival.as_mut().unwrap().boats[0];
                v.wait=0.8;
                let start=v.pos()+(v.pier()-v.pos()).normalize()*distance;
                g.player.pos=start;
                b.fighters[0].as_mut().unwrap().pos=start;
                for _ in 0..155 {
                    if server {
                        g.battle.as_mut().unwrap().set_slot_input(0,BotInput{dive:true,..Default::default()});
                    }
                    step(&mut g,Controls{dive:true,..Default::default()});
                }
                let b=g.battle.as_ref().unwrap();
                let f=b.fighters[0].as_ref().unwrap();
                assert_eq!(b.aboard(f.pos),distance<80.);
                assert_eq!(b.board.water(f.pos) && !b.aboard(f.pos), matches!(distance,96.|128.));
                if distance==128. {assert!(!b.board.deep(f.pos));}
                if distance==96. {assert!(b.board.deep(f.pos));}
                assert_eq!(f.diving,distance==96.,"server={server} distance={distance} {:?}",f.pos);
                if distance>=80. { assert!(f.pos.distance(start)<0.1); }
            }
        }
    }

    #[test]
    fn landscapes_walk_off_refuse_reboard_and_loot(){
        let mut g=Box::new(Game::for_map(solo_on(Ruin::Archipelago)));
        let b=g.battle.as_mut().unwrap();
        b.deploy_survival(21.);
        b.step_fleet(SIM_STEP);
        let deck=b.survival.as_ref().unwrap().boats[0].deck();
        // Keep the original 53.3 px run-up from the stern as the hull grows.
        let start=deck.world(vec2(deck.hull()[0].0 + 53.3,0.));
        g.player.pos=start;
        b.fighters[0].as_mut().unwrap().pos=start;
        let med=DropItem::Med(crate::inventory::Medicine::Bandage,1);
        b.restore_human_drop(start,med);
        let id=b.drops.last().unwrap().id;
        assert!(b.take_ground_drop(id).is_some());
        for _ in 0..100 {step(&mut g,Controls{movement:-deck.axis(),dive:true,..Default::default()});}
        assert!(g.player.diving && g.player.oxygen<1. && !g.player.on_deck);
        for _ in 0..160 {step(&mut g,Controls{movement:deck.axis(),dive:true,..Default::default()});}
        assert!(!g.player.on_deck && g.player.diving);
        assert!(g.battle.as_ref().unwrap().vessel(0).is_none());
    }
    #[test]
    fn landscapes_no_swimming_on_deck() {
        for server in [false,true] {
            let mut g=Box::new(Game::for_map(solo_on(Ruin::Archipelago)));
            let b=g.battle.as_mut().unwrap();
            if server { b.enable_server_authoritative(); }
            b.deploy_survival(21.);
            let dock=center(fleet::chart().gangways[0].into());
            b.fighters[0].as_mut().unwrap().pos=dock;
            g.player.pos=dock;
            let mut jumped=false;
            for tick in 0..780 {
                let b=g.battle.as_ref().unwrap();
                let v=&b.survival.as_ref().unwrap().boats[0];
                let p=b.fighters[0].as_ref().unwrap().pos;
                let target=v.deck().world(vec2(0.,35.));
                let movement=if tick<320 && p.distance(target)>2.{(target-p).normalize()}else if (500..540).contains(&tick){Vec2::X}else{Vec2::ZERO};
                let jump=tick==470;
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(0,BotInput{movement,dive:true,jump,..Default::default()});
                }
                step(&mut g,Controls{movement,dive:true,jump,..Default::default()});
                let b=g.battle.as_ref().unwrap();
                let f=b.fighters[0].as_ref().unwrap();
                assert!(!f.diving && f.oxygen==1.,"{server} {tick} {:?}",f.pos);
                jumped|=f.lift()>0.;
                if tick>=300 {
                    let v=&b.survival.as_ref().unwrap().boats[0];
                    assert!(v.deck().holds(f.pos),"tick {tick} {:?}",v.deck().local(f.pos));
                    if tick>550 {assert!(v.deck().local(f.pos).x>15.);}
                }
                assert!(b.vessel(0).is_none());
                if !server {assert_eq!(g.player.pos,f.pos);}
            }
            assert!(jumped);
        }
    }
    #[test]
    fn landscapes_deck_and_traffic() {
        let Map::Skirmish(mut setup)=solo_on(Ruin::Archipelago) else { unreachable!() };
        for i in 1..7 { setup.slots[i]=setup.slots[0]; }
        let mut game=Box::new(Game::for_map(Map::Skirmish(setup)));
        let b=game.battle.as_mut().unwrap();
        b.deploy_survival(21.);
        b.step_fleet(SIM_STEP);
        let deck=b.survival.as_ref().unwrap().boats[0].deck();
        let spots=[(-89.,-25.),(-48.,-31.),(6.,-34.),(78.,6.),(-33.,33.),(15.,37.),(44.,26.)];
        for (i,(x,y)) in spots.into_iter().enumerate(){
            let f=b.fighters[i].as_mut().unwrap();
            f.pos=deck.world(vec2(x,y));
            assert!(!b.board.blocked(f.pos,RADIUS));
            assert!(b.toggle_boat(i).is_none());
        }
        for ship in &b.survival.as_ref().unwrap().boats{
            if ship.line.is_none(){
                let [_,_,x,y,u,v]=fleet::chart().ports[ship.home as usize];
                let pier=center(ivec2(x,y));
                assert!(b.boarding(pier,Vec2::X).is_some(),"launch {:?}",pier);
                // Surface swimming next to a moored small boat can also board (blocked only while diving).
                assert!(b.boarding(center(ivec2(u,v)),Vec2::X).is_some());
                continue;
            }
            let d=ship.deck();
            for r in d.covers(){
                let p=d.world(r.center());
                assert!(b.board.blocked(p,RADIUS));
                assert!(b.board.blocked_projectile(p,1.,10.).is_some());
                assert!(b.board.blocked_throwable(p,1.,10.).is_some());
                assert!(b.board.blocked_throwable(p,1.,50.).is_none());
                assert!(!crate::editor::fog::has_line_of_sight(&b.board,p-d.axis()*32.,p+d.axis()*32.,false));
            }
        }
        assert!(b.board.blocked(deck.pos(),RADIUS));
        assert!(b.board.blocked_projectile(deck.pos(),1.,12.).is_some());
        assert!(!crate::editor::fog::has_line_of_sight(&b.board,deck.world(vec2(0.,35.)),deck.world(vec2(0.,-35.)),false));
        b.fighters[6].as_mut().unwrap().inventory.add_item(crate::inventory::InvItemKind::Med(crate::inventory::Medicine::Bandage, 1));
        b.forfeit(6);
        let mut hull=f32::MAX;
        let count=fleet::fresh().iter().take_while(|b|b.line.is_some()).count();for tick in 0..36000 {
            b.step_fleet(SIM_STEP);
            let ships=&b.survival.as_ref().unwrap().boats;
            let deck=ships[0].deck();
            for (i,&(x,y)) in spots[..6].iter().enumerate(){
                let p=b.fighters[i].as_ref().unwrap().pos;
                assert!(p.distance(deck.world(vec2(x,y)))<0.75,"{tick} {:?}",deck.local(p));
                assert!(b.aboard(p));
            }
            assert!(b.drops.iter().any(|d|d.death.is_some()&&d.pos.distance(deck.world(vec2(44.,26.)))<0.75));
            for (i,a) in ships.iter().enumerate().take(count){
                for other in &ships[..i] {
                    let d=a.pos().distance(other.pos());
                    hull=hull.min(d);
                    assert!(d>2.*crate::editor::deck::HULL_RADIUS,"tick {tick} {:?} {:?} gap {d}",a.line,other.line);
                }
            }
        }
        println!("600s nearest liners {hull:.2}px, 6 standing players and death loot");
        let p=center(ivec2(79,71));
        for i in 0..2 {
            b.fighters[i].as_mut().unwrap().pos=p;
            b.toggle_boat(i).unwrap();
        }
        assert_eq!(b.vessel(0).unwrap().seats,[Some(0),Some(1)]);
        b.toggle_boat(0).unwrap();
        b.step_fleet(SIM_STEP);
        assert_eq!(b.vessel(1).unwrap().seats[0],Some(1));
    }
    #[test]
    fn landscapes_helm_and_passengers() {
        for server in [false, true] {
            let Map::Skirmish(mut setup) = solo_on(Ruin::Archipelago) else {
                unreachable!()
            };
            setup.slots[1] = setup.slots[0];
            setup.seed = 137;
            let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
            let b = g.battle.as_mut().unwrap();
            if server {
                b.enable_server_authoritative();
            }
            b.deploy_survival(21.);
            for slot in 0..2 {
                b.fighters[slot].as_mut().unwrap().pos = center(ivec2(79, 71));
                b.toggle_boat(slot).unwrap();
            }
            assert_eq!(b.vessel(0).unwrap().seats, [Some(0), Some(1)]);
            let before = b.vessel(0).unwrap().pos();
            b.survival.as_mut().unwrap().helm = Vec2::X;
            if server {
                b.set_slot_input(
                    0,
                    BotInput {
                        movement: Vec2::X,
                        ..Default::default()
                    },
                );
            }
            for _ in 0..90 {
                b.step_fleet(SIM_STEP);
            }
            assert!(before.distance(b.vessel(0).unwrap().pos()) > 60.);
            assert_ne!(
                b.fighters[0].as_ref().unwrap().pos,
                b.fighters[1].as_ref().unwrap().pos
            );
            let victim = b.fighters[0].as_mut().unwrap();
            let death = victim.pos;
            victim.inventory.add_item(crate::inventory::InvItemKind::Med(crate::inventory::Medicine::Bandage, 1));
            assert!(b.score_hit_with_cause(1, 0, 100, Vec2::X, DamageSource::Bullet, None, false) > 0);
            b.forfeit(0);
            assert!(b.drops.iter().any(|d| d.death.is_some() && d.pos == death &&
                matches!(d.item, DropItem::Med(crate::inventory::Medicine::Bandage, 1))));
            b.step_fleet(SIM_STEP);
            assert!(b.vessel(0).is_none());
            assert_eq!(b.vessel(1).unwrap().seats[0], Some(1));
            b.toggle_boat(1).unwrap();
            assert!(b.vessel(1).is_none());
            for _ in 0..2300 {
                b.step_fleet(SIM_STEP);
            }
            assert_eq!(
                b.survival.as_ref().unwrap().boats[fleet::fresh().iter().take_while(|b|b.line.is_some()).count()].pos(),
                before
            );
        }
    }
    #[test]
    fn archipelago_topology() {
        use crate::net::protocol::*;
        use delta::Survey::*;
        for (r, s) in [(Ruin::Delta, Delta), (Ruin::Archipelago, Archipelago)] {
            let b = r.board();
            assert_eq!(b.survey(), Some(s));
            assert_eq!(Ruin::identify(&b), Some(r));
            let (side, data) = encode_board_rle(&b);
            assert_eq!(decode_board_rle(side, &data).survey(), Some(s));
            let (decoded, points) = r.packet().decode().unwrap();
            assert_eq!(decoded.survey(), Some(s));
            assert_eq!(points, r.points(MAX_SLOTS));
        }
        let b = delta::with_open_doors(Archipelago.map().board);
        assert_eq!(b.house_doors().len(), 179);
        assert_eq!(b.house_panes().len(), 255);
        assert_eq!(Archipelago.map().homes.len(), 64);
        let dist = b.distances(ivec2(184, 174));
        let mut floors = 0;
        for y in 0..384 {
            for x in 0..384 {
                let p = ivec2(x, y);
                assert!(!b.snow(p));
                if !b.wall(p) {
                    assert_ne!(dist[index(p)], u16::MAX, "{p:?}");
                    floors += 1;
                }
                if b.material(x, y) == b'=' {
                    assert!(b.is_wood_floor(center(p)));
                }
            }
        }
        for &(x, y, w, h) in &Archipelago.map().homes {
            assert!(
                (x + 1..x + w - 1)
                    .any(|u| (y + 1..y + h - 1).any(|v| dist[index(ivec2(u, v))] != u16::MAX))
            );
        }
        for p in Archipelago.points(32) {
            assert!(!b.water(center(p)) && !b.blocked(center(p), RADIUS) && dist[index(p)] != u16::MAX);
        }
        println!("{floors} reachable tiles");
    }
    #[test]
    fn archipelago_survival() {
        use WeaponKind::*;
        let survey = delta::Survey::Archipelago;
        let mut guns = vec![];
        let mut crates = 0;
        for seed in 0..32 {
            let Map::Skirmish(mut setup) = solo_on(Ruin::Archipelago) else {
                unreachable!()
            };
            setup.seed = seed;
            let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
            let b = g.battle.as_mut().unwrap();
            if seed % 2 == 1 {
                b.enable_server_authoritative();
            }
            let board = &survey.map().board;
            let r = b.survival.as_ref().unwrap();
            assert!(!board.water(r.focus) && !board.blocked(r.focus, RADIUS));
            let focus=cell(r.focus);
            assert!((-5..=5).flat_map(|x|(-5..=5).map(move|y|focus+ivec2(x,y)))
                .filter(|&p|!board.water(center(p))&&!board.wall(p)).count()>=80);
            assert_eq!(r.posts.len(), 10);
            assert!(r.posts.iter().all(|p| p.valid(board)));
            assert_ne!(r.rich[0], r.rich[1]);
            assert!(r.rich.iter().all(|&p| b.spawn_points.contains(&cell(p))));
            for &p in &b.spawn_points {
                assert!(
                    reachable(survey, p)
                        && !board.water(center(p))
                        && !board.blocked(center(p), RADIUS)
                );
            }
            let mut count = 0;
            for &(x, y, w, h) in &survey.map().homes {
                let area = (x + 1..x + w - 1)
                    .flat_map(|u| (y + 1..y + h - 1).map(move |v| ivec2(u, v)))
                    .filter(|&p| reachable(survey, p) && !board.blocked(center(p), RADIUS))
                    .count();
                let tier = supply::tier(area, r.rich.contains(&center(ivec2(x + w / 2, y + h / 2))));
                let group: Vec<_> = b
                    .drops
                    .iter()
                    .filter(|d| {
                        let p = cell(d.pos);
                        (x + 1..x + w - 1).contains(&p.x) && (y + 1..y + h - 1).contains(&p.y)
                    })
                    .collect();
                count += group.len();
                assert!([2..=4, 6..=13, 13..=19][tier].contains(&group.len()));
                for (i, d) in group.iter().enumerate() {
                    assert!(!board.water(d.pos) && reachable(survey, cell(d.pos)));
                    match d.item {
                        DropItem::Armor(a) => assert_ne!(a.level, ArmorLevel::Lv3),
                        DropItem::Slot(e)
                            if let SlotItem::Weapon(w) = e.item
                                && let Some(caliber) = AmmoCaliber::for_weapon(w) =>
                        {
                            guns.push(w);
                            assert!(!matches!(w, Frost | Groza | Mk14));
                            assert_eq!(e.ammo, Some(0));
                            assert_eq!(
                                group[i + 1].item,
                                DropItem::Ammo {
                                    caliber,
                                    count: supply::paired(w, false)
                                }
                            );
                            assert_eq!(d.pos.distance(group[i + 1].pos), TILE);
                        }
                        _ => {}
                    }
                }
            }
            assert_eq!(count, b.drops.len());
            b.deploy_survival(21.);
            let alive = b
                .fighters
                .iter()
                .flatten()
                .filter(|f| f.hp > 0.)
                .collect::<Vec<_>>();
            assert_eq!(alive.len(), 11);
            assert!(
                alive
                    .iter()
                    .all(|f| !b.board.water(f.pos) && reachable(survey, cell(f.pos)))
            );
            let mut time = 0.;
            for (i, (wait, moving, _, _)) in STAGES.into_iter().take(4).enumerate() {
                b.time = time;
                b.step_airspace();
                let r = b.survival.as_ref().unwrap();
                assert_eq!(r.launched, i + 1);
                let zone = r.zone(time);
                assert!(!r.pending.is_empty());
                for &(_, p) in &r.pending {
                    let t = cell(p);
                    assert!(
                        !board.water(p)
                            && !board.blocked(p, TILE)
                            && p.distance(zone.center) <= zone.radius
                            && p.distance(zone.target) <= zone.next
                    );
                    assert!(!survey.map().homes.iter().any(|&(x,y,w,h)|(x..x+w).contains(&t.x)&&(y..y+h).contains(&t.y)));
                }
                b.time += 31.;
                b.step_airspace();
                let air = &b.survival.as_ref().unwrap().air;
                assert_eq!(
                    *air,
                    bincode::deserialize(&bincode::serialize(air).unwrap()).unwrap()
                );
                for c in air
                    .crates
                    .clone()
                    .into_iter()
                    .filter(|c| c.emptied.is_none())
                {
                    crates += 1;
                    b.fighters[0].as_mut().unwrap().pos = c.point.into();
                    assert!(b.nearby_airdrop(c.point.into()));
                    assert!(c.landed && c.smoke(b.time) > 0.);
                    let ids = b
                        .drops
                        .iter()
                        .filter(|d| d.death == Some(c.key))
                        .map(|d| d.id)
                        .collect::<Vec<_>>();
                    assert_eq!(ids.len(), 6);
                    for id in ids {
                        assert!(b.take_ground_drop(id).is_some());
                    }
                }
                b.step_airspace();
                assert!(
                    b.survival
                        .as_ref()
                        .unwrap()
                        .air
                        .crates
                        .iter()
                        .all(|c| c.emptied.is_some() && c.smoke(b.time + 1.1) == 0.)
                );
                time += wait + moving;
            }
        }
        assert!(crates >= 128);
        assert!(
            [S686, S12K, Akm, M16A4, Pp19Bizon, Mp5, Mini14, Slr]
                .iter()
                .all(|w| guns.contains(w))
        );
        println!("32 rounds, 2048 homes, {crates} crates");
    }

    #[test]
    fn treatment_human_damage_storm_and_fire() {
        use crate::inventory::{InvItemKind, Medicine};
        let mut g = game(137, true);
        let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
        b.deploy_survival(21.);
        b.time = END - 18.;
        b.survival.as_mut().unwrap().focus = center(ivec2(32, 32));
        let f = b.fighters[0].as_mut().unwrap();
        f.pos = center(ivec2(253, 46));
        f.hp = 65.;
        f.inventory.add_item(InvItemKind::Med(Medicine::Kit, 1));
        let id = f.inventory.items.last().unwrap().id;
        assert!(f.inventory.start_med(id, Medicine::Kit, f.hp));
        let using = f.inventory.treatment.using;
        b.score_hit(1, 0, 100, Vec2::X, DamageSource::Bullet);
        let f = b.fighters[0].as_ref().unwrap();
        assert!(f.hp < 65.);
        assert_eq!(f.inventory.treatment.using, using);
        let hp = f.hp;
        b.storm_damage(1.);
        let f = b.fighters[0].as_mut().unwrap();
        assert!(f.hp < hp && f.hp > 0.);
        assert_eq!(f.inventory.treatment.using, using);
        f.pos = f.previous;
        f.burn.remaining = 1.;
        step(&mut g, Default::default());
        let f = g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap();
        assert!(f.inventory.treatment.using.is_none());
        assert!(f.inventory.items.iter().any(|e| e.id == id));
    }

    #[test]
    fn valley_medical_authority() {
        use crate::{inventory::{Medicine::*,InvItemKind},inventory_action::{InventoryAction,PendingOrigin}};
        for online in [false,true] {
            let mut g=game(137,online);
            let b=g.battle.as_mut().unwrap();
            b.survival.as_mut().unwrap().posts.clear();
            let meds=b.drops.iter().filter(|d|matches!(d.item,DropItem::Med(..))).count();
            assert!(meds>56);
            for m in [Bandage,Kit,Drink]{assert!(b.drops.iter().any(|d|matches!(d.item,DropItem::Med(k,_) if k==m)));}
            for i in 0..=usize::from(online) {
                b.set_slot_spawn_choice(i,SpawnChoice::Point(i));
                b.request_slot_respawn(i);
            }
            step(&mut g,Default::default());
            let b=g.battle.as_mut().unwrap();
            let f=b.fighters[0].as_mut().unwrap();
            f.hp=20.;
            let at=f.pos;
            for m in [Bandage,Bandage,Kit,Drink] {
                g.battle.as_mut().unwrap().push_ground_drop(at,DropItem::Med(m,1));
                if online {g.slot_inventory(0,None)}else{g.pick_up_skirmish_item();}
            }
            step(&mut g,Default::default());
            let use_one=|g:&mut Game,m| {
                let f=g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap();
                let id=f.inventory.items.iter().find(|e| matches!(e.kind,InvItemKind::Med(k,_) if k==m)).unwrap().id;
                let a=InventoryAction::Quick(PendingOrigin::BagItem(id));
                if online {g.slot_inventory(0,Some(a))}else{a.apply(g)}
            };
            let advance=|g:&mut Game,n|for _ in 0..n {step(g,Default::default());};
            let hp=|g:&Game|g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap().hp;
            use_one(&mut g,Bandage);advance(&mut g,30);use_one(&mut g,Bandage);advance(&mut g,180);
            assert_eq!(hp(&g),20.);
            use_one(&mut g,Bandage);advance(&mut g,180);assert_eq!(hp(&g),32.);
            use_one(&mut g,Kit);advance(&mut g,359);assert_eq!(hp(&g),32.);
            advance(&mut g,1);assert_eq!(hp(&g),70.);
            use_one(&mut g,Drink);advance(&mut g,240);assert_eq!(hp(&g),70.);
            advance(&mut g,60);assert_eq!(hp(&g),71.);
            let f=g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap();
            assert_eq!(f.inventory.take_death_loot(),vec![DropItem::Med(Bandage,1)]);
            assert_eq!(f.inventory.treatment.boost,0);
            assert!(f.inventory.take_death_loot().is_empty());
        }
    }
    #[test]
    fn valley_concealment_solo() {
        let mut g = game(53, false);
        let b = g.battle.as_mut().unwrap();
        assert!(b.set_human_spawn_choice(SpawnChoice::Point(0)));
        b.request_human_respawn();
        step(&mut g, Default::default());
        g.player.pos = center(ivec2(57, 127));
        let hidden = |g: &Game| g.battle.as_ref().unwrap().human().unwrap().concealed();
        for w in [WeaponKind::Carbine] {
            g.player.loadout = Loadout::single_weapon(w);
            g.player.equip_fresh(w);
            for _ in 0..180 {
                step(&mut g, Default::default());
            }
            assert!(hidden(&g));
            step(
                &mut g,
                Controls {
                    attack: true,
                    attack_pressed: true,
                    ..Default::default()
                },
            );
            assert!(!hidden(&g));
            for _ in 0..119 {
                step(&mut g, Default::default());
            }
            assert!(!hidden(&g));
            for _ in 0..120 {
                step(&mut g, Default::default());
            }
            assert!(hidden(&g));
        }
        for _ in 0..240 {
            step(&mut g,Controls{charge:true,..Default::default()});
            assert!(!hidden(&g));
        }
        for _ in 0..119 {step(&mut g,Default::default());assert!(!hidden(&g));}
        for _ in 0..80 {step(&mut g,Default::default());}
        assert!(hidden(&g));
        let b = g.battle.as_mut().unwrap();
        b.push_ground_drop(
            g.player.pos,
            DropItem::Ammo {
                caliber: AmmoCaliber::Mm556,
                count: 10,
            },
        );
        g.pick_up_skirmish_item();
        assert!(hidden(&g));
        for _ in 0..121 {
            step(&mut g, Default::default());
        }
        assert!(hidden(&g));
        g.player.sync_inventory_reserve();
        step(
            &mut g,
            Controls {
                reload: true,
                ..Default::default()
            },
        );
        assert!(g.player.carbine.reload_progress().is_some());
        assert!(hidden(&g));
        while g.player.carbine.reload_progress().is_some() {
            step(&mut g, Default::default());
            assert!(hidden(&g));
        }
        for _ in 0..119 {
            step(&mut g, Default::default());
        }
        assert!(hidden(&g));
        step(&mut g, Default::default());
        assert!(hidden(&g));
        use crate::inventory::InvItemKind;
        use crate::inventory_action::{InventoryAction, PendingOrigin, mod_cell_rect};
        g.player.inventory.equip_backpack(BackpackKind::Lv3);
        let att = AttachmentKind::RedDot;
        let item = InvItemKind::Attachment(att);
        assert!(g.player.inventory.add_item(item).is_none());
        let id = g
            .player
            .inventory
            .items
            .iter()
            .find(|e| e.kind == item)
            .unwrap()
            .id;
        let idx = g.player.loadout.active;
        let cell = mod_cell_rect(idx, att.slot()).unwrap();
        InventoryAction::Drag(PendingOrigin::BagItem(id), [cell.x + 1., cell.y + 1.]).apply(&mut g);
        assert_eq!(
            g.player.loadout.active_attachments().get(att.slot()),
            Some(att)
        );
        assert!(hidden(&g));
        for _ in 0..121 {
            step(&mut g, Default::default());
        }
        assert!(hidden(&g));
        InventoryAction::Drag(
            PendingOrigin::ModSlot {
                slot_idx: idx,
                mod_slot: att.slot(),
            },
            [40., 40.],
        )
        .apply(&mut g);
        assert_eq!(g.player.loadout.active_attachments().get(att.slot()), None);
        assert!(hidden(&g));
        for _ in 0..121 {
            step(&mut g, Default::default());
        }
        assert!(hidden(&g));
        g.player.loadout.slots[grenade::SLOT_THROWABLE] =
            Some(grenade::SlotEntry::throwable(GrenadeKind::Smoke, 1));
        step(
            &mut g,
            Controls {
                switch_slot: Some(grenade::SLOT_THROWABLE),
                ..Default::default()
            },
        );
        assert!(hidden(&g));
        for _ in 0..200 {
            step(&mut g, Default::default());
        }
        assert!(hidden(&g));
        for _ in 0..150 {
            step(
                &mut g,
                Controls {
                    attack: true,
                    ..Default::default()
                },
            );
            assert!(hidden(&g));
        }
        step(
            &mut g,
            Controls {
                attack_released: true,
                ..Default::default()
            },
        );
        assert!(g.player.loadout.slots[grenade::SLOT_THROWABLE].is_none());
        assert!(hidden(&g));
        g.player.pos = center(ivec2(26, 46));
        step(&mut g, Default::default());
        assert!(!hidden(&g));
        g.player.pos = center(ivec2(219, 81));
        for _ in 0..120 {
            step(&mut g, Default::default());
        }
        assert!(!hidden(&g));
        step(&mut g, Default::default());
        assert!(hidden(&g));
    }

    #[test]
    fn valley_concealment_human_seats() {
        use crate::authority::fighter_visible_to_team as sees;
        for t in [ivec2(57, 127), ivec2(219, 81)] {
            let mut g = game(53, true);
            let b = g.battle.as_mut().unwrap();
            b.deploy_survival(21.);
            assert!(
                b.fighters[..guards::FIRST].iter().flatten().all(|f| f.slot.role == Role::Human)
            );
            b.fixture_gun(WeaponKind::Carbine, false);
            for (i, at) in [t - IVec2::X * 2, t + IVec2::X].into_iter().enumerate() {
                let f = b.fighters[i].as_mut().unwrap();
                f.pos = center(at);
                f.previous = f.pos;
                f.facing = Vec2::X;
                f.invuln_timer = 0.;
            }
            use crate::authority::net_input_to_seat;
            use crate::net::protocol::{INPUT_HELD, INPUT_JUMP, INPUT_PRESSED, NetInput};
            let tick = |g: &mut Game, aim: Vec2, movement: Vec2, jump| {
                g.battle.as_mut().unwrap().set_slot_input(
                    1,
                    net_input_to_seat(NetInput {
                        aim_x: aim.x,
                        aim_y: aim.y,
                        move_x: (movement.x * 100.) as i8,
                        flags: if jump { INPUT_JUMP } else { 0 },
                        ..Default::default()
                    }),
                );
                step(g, Default::default());
            };
            let idle = |g: &mut Game, n| {
                for i in 0..n {
                    tick(g, vec2(1., (i % 2) as f32 * 0.0001), Vec2::ZERO, false);
                }
            };
            let hidden = |g: &Game| {
                g.battle.as_ref().unwrap().fighters[1]
                    .as_ref()
                    .unwrap()
                    .concealed()
            };
            idle(&mut g, 120);
            assert!(!hidden(&g));
            idle(&mut g, 1);
            assert!(hidden(&g));
            let b = g.battle.as_mut().unwrap();
            assert!(!sees(b, 0, 1, true) && !sees(b, 0, 1, false) && sees(b, 1, 1, true));
            let team = b.rules.teams[1];
            b.rules.teams[1] = b.rules.teams[0];
            assert!(sees(b, 0, 1, true));
            b.rules.teams[1] = team;
            for _ in 0..70 {
                tick(&mut g, Vec2::Y, Vec2::ZERO, false);
                tick(&mut g, Vec2::X, Vec2::ZERO, false);
                assert!(hidden(&g));
            }
            let b = g.battle.as_mut().unwrap();
            assert!(!sees(b, 0, 1, true));
            b.board.set_cell(t, CellKind::StoneHigh);
            assert!(!sees(b, 0, 1, true));
            b.board.set_cell(t, CellKind::Floor);
            idle(&mut g, 119);
            assert!(hidden(&g));
            tick(&mut g, Vec2::X, Vec2::X, false);
            idle(&mut g, 119);
            assert!(!hidden(&g));
            idle(&mut g, 1);
            assert!(hidden(&g));
            tick(&mut g, Vec2::X, Vec2::ZERO, true);
            assert!(!hidden(&g));
            idle(&mut g, 180);
            assert!(hidden(&g));
            let b = g.battle.as_mut().unwrap();
            let hp = b.fighters[1].as_ref().unwrap().hp;
            b.set_slot_input(
                0,
                net_input_to_seat(NetInput {
                    aim_x: 1.,
                    flags: INPUT_HELD | INPUT_PRESSED,
                    ..Default::default()
                }),
            );
            idle(&mut g, 14);
            let b = g.battle.as_mut().unwrap();
            assert!(b.fighters[1].as_ref().unwrap().hp < hp);
            println!(
                "cover {t:?} blind hit {} -> {}",
                hp,
                b.fighters[1].as_ref().unwrap().hp
            );
            b.fighters[1].as_mut().unwrap().pos = center(ivec2(26, 46));
            idle(&mut g, 150);
            assert!(!hidden(&g));
        }
    }

    #[test]
    fn survival_window_authority_hit() {
        for jump in [false, true] {
            let mut g = game(53, true);
            let b = g.battle.as_mut().unwrap();
            b.deploy_survival(21.);
            b.fixture_gun(WeaponKind::Carbine, false);
            for (i, t) in [ivec2(26, 46), ivec2(29, 46)].into_iter().enumerate() {
                let f = b.fighters[i].as_mut().unwrap();
                f.pos = center(t)+if i==0 {Vec2::Y*4.}else{Vec2::ZERO};
                f.previous = f.pos;
                f.invuln_timer = 0.;
            }
            assert!(b.board.glass(ivec2(28, 46)));
            for frame in 0..18 {
                g.battle.as_mut().unwrap().set_slot_input(
                    0,
                    BotInput {
                        jump: jump && frame == 0,
                        aim: Vec2::X,
                        held: frame == 1,
                        pressed: frame == 1,
                        ..Default::default()
                    },
                );
                step(&mut g, Default::default());
                let b=g.battle.as_ref().unwrap();
                for t in &b.trails{if t.age==0.{println!("frame {frame} from {:?} to {:?} height {}",t.from,t.to,t.height);}}
            }
            let b = g.battle.as_ref().unwrap();
            assert!(b.launches[0] > 0);
            let hp = b.fighters[1].as_ref().unwrap().hp;
            println!("jump={jump} target={hp}");
            assert_eq!(hp < max_hp(), jump);
            assert!(b.board.broken_pane(ivec2(28, 46)));
            assert_eq!(b.shattered.len(), 1);
        }
    }
    #[test]
    fn survival_same_sector_and_door() {
        let mut g = game(53, true);
        let b = g.battle.as_mut().unwrap();
        assert_eq!(b.prep_timer, 20.);
        for i in 0..2 {
            assert!(b.set_slot_spawn_choice(i, SpawnChoice::Point(3)));
            b.request_slot_respawn(i);
        }
        b.deploy_survival(SIM_STEP);
        let pos = |i: usize| b.fighters[i].as_ref().unwrap().pos;
        assert!(pos(0).distance(pos(1)) >= 4. * TILE);
        let t = ivec2(31, 43);
        let a = center(t - IVec2::Y);
        let z = center(t + IVec2::Y);
        b.fighters[0].as_mut().unwrap().pos = a;
        b.fighters[1].as_mut().unwrap().pos = z;
        assert!(b.board.wall(t));
        for close in [false, true] {
            if close {
                g.battle.as_mut().unwrap().fighters[1].as_mut().unwrap().pos =
                    center(t) + Vec2::Y * 20.5;
                g.slot_inventory(0, None);
                assert!(!g.battle.as_ref().unwrap().board.wall(t));
                g.battle.as_mut().unwrap().fighters[1].as_mut().unwrap().pos = z;
            }
            g.slot_inventory(0, None);
            let b = g.battle.as_ref().unwrap();
            assert_eq!(b.board.blocked(center(t), RADIUS), close);
            assert_eq!(
                b.board.blocked_projectile(center(t), 1., 19.).is_some(),
                close
            );
            assert_eq!(
                crate::editor::fog::has_line_of_sight(&b.board, a, z, true),
                !close
            );
            assert!(
                b.sound_events
                    .last()
                    .is_some_and(|e| e.kind == SoundKind::Crate)
            );
        }
        let b = &g.battle.as_ref().unwrap().board;
        let t = ivec2(33, 43);
        let p = center(t);
        assert!(b.glass(t) && b.blocked(p, RADIUS));
        assert!(crate::editor::fog::has_line_of_sight(
            b,
            p - Vec2::Y * TILE,
            p + Vec2::Y * TILE,
            false
        ));
        assert!(
            b.blocked_projectile(p, 1., 10.).is_some()
                && b.blocked_projectile(p, 1., 18.).is_none()
        );
    }
    #[test]
    fn survival_saved_threshold() {
        for mut board in [delta::legacy_board(), Ruin::Delta.board()] {
            let doors = delta::house_doors(board.side());
            assert_eq!(doors.len(), if board.side() == 193 { 121 } else { 148 });
            for &t in doors {
                board.set_cell(t, CellKind::Floor);
            }
            let Map::Skirmish(mut setup) = solo() else {
                unreachable!()
            };
            setup.board = board;
            setup.slots[0].tile = doors[0];
            setup.rules = crate::editor::MatchRules::legacy(&setup.slots, setup.config);
            let mut g = Game::for_map(Map::Skirmish(setup));
            let b = g.battle.as_ref().unwrap();
            assert!(doors.iter().all(|&p| b.board.wall(p)));
            assert_eq!(g.player.pos, b.human().unwrap().pos);
            assert!(!b.board.blocked(b.human().unwrap().pos, 5.));
            g.pick_up_skirmish_item();
            assert!(!g.battle.as_ref().unwrap().board.wall(doors[0]));
        }
    }
    #[test]
    fn survival_shotgun_pane() {
        for (server, x) in [(false, 16), (true, 16), (false, 17), (true, 17)] {
            let mut g = game(53, server);
            let b = g.battle.as_mut().unwrap();
            b.deploy_survival(21.);
            b.fixture_gun(WeaponKind::Shotgun, false);
            let pos = center(ivec2(x+10, 46)) + Vec2::Y * 4.;
            let f = b.fighters[0].as_mut().unwrap();
            f.pos = pos;
            f.previous = pos;
            f.facing = Vec2::X;
            g.player.pos = pos;
            g.player.aim = Vec2::X;
            g.player.facing_left = false;
            g.player.equip_fresh(WeaponKind::Shotgun);
            g.player.loadout = Loadout::single_weapon(WeaponKind::Shotgun);
            for frame in 0..40 {
                // Let the weapon turn to the window before firing.
                let fire = frame == 24;
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(
                        0,
                        BotInput {
                            aim: Vec2::X,
                            pressed: fire,
                            held: fire,
                            ..Default::default()
                        },
                    );
                }
                step(
                    &mut g,
                    Controls {
                        aim_at: Some(crate::game::AimTarget::Direction(Vec2::X)),
                        attack: fire,
                        attack_pressed: fire,
                        ..Default::default()
                    },
                );
            }
            let b = g.battle.as_ref().unwrap();
            println!("shotgun server={server} x={x} broken {:?}", b.shattered);
            assert!(b.board.broken_pane(ivec2(28, 46)), "server={server} x={x}");
            assert_eq!(b.shattered.len(), 1);
        }
    }
    #[test]
    fn landscapes_coastal_and_winter_windows() {
        for ruin in [Ruin::Archipelago, Ruin::Frost] {
            let mut g = Box::new(Game::for_map(solo_on(ruin)));
            let b = g.battle.as_mut().unwrap();
            let mut count = 0;
            for &t in b.board.house_panes() {
                let at = center(t);
                let axis = if b.board.wall(t + IVec2::X) {
                    Vec2::Y
                } else {
                    Vec2::X
                };
                assert!(b.board.body_blocked(at, 5., 18.));
                assert!(b.shatter(t, 1.) && !b.shatter(t, 2.));
                assert!(!b.board.glass(t) && !b.board.opaque(t, false));
                assert!(b.board.blocked(at, 5.) && !b.board.body_blocked(at, 5., 12.));
                assert!(b.board.body_blocked(at + axis.perp() * 13., 5., 20.));
                let map = b.map_view();
                for dir in [axis, -axis] {
                    let p = &mut g.player;
                    p.pos = at - dir * TILE;
                    p.remember_floor(map);
                    for tick in 0..44 {
                        p.step_vertical(map, tick == 0, dir * 66., SIM_STEP);
                        p.move_intent(map, dir * 66., SIM_STEP);
                        p.remember_floor(map);
                    }
                    assert!(
                        p.height == 0. && (p.pos - at).dot(dir) > 21. && !b.board.blocked(p.pos, 5.),
                        "{t:?} {dir:?}"
                    );
                    count += 1;
                }
            }
            assert_eq!(b.shattered.len(), b.board.house_panes().len());
            for &door in b.board.house_doors() {
                assert!(b.board.wall(door));
                b.board.set_cell(door, CellKind::Floor);
                assert!(!b.board.blocked(center(door), RADIUS));
            }
            b.board.reset_house_state();
            assert!(b.board.house_doors().iter().all(|&q| b.board.wall(q)));
            assert!(b.board.house_panes().iter().all(|&q| b.board.glass(q)));
            println!("{ruin:?} {count} directional vaults");
        }
    }
    #[test]
    fn survival_sills() {
        let mut g = game(137, false);
        let b = g.battle.as_mut().unwrap();
        let mut count = 0;
        for &t in delta::panes() {
            let at = center(t);
            let axis = if b.board.wall(t + IVec2::X) {
                Vec2::Y
            } else {
                Vec2::X
            };
            assert!(b.board.body_blocked(at, 5., 18.));
            assert!(b.shatter(t, 1.) && !b.shatter(t, 2.));
            assert!(!b.board.glass(t) && !b.board.opaque(t, false));
            assert!(b.board.blocked(at, 5.) && !b.board.body_blocked(at, 5., 12.));
            assert!(b.board.body_blocked(at + axis.perp() * 13., 5., 20.));
            let map = b.map_view();
            for dir in [axis, -axis] {
                let p = &mut g.player;
                p.pos = at - dir * TILE;
                p.remember_floor(map);
                for tick in 0..44 {
                    p.step_vertical(map, tick == 0, dir * 66., SIM_STEP);
                    p.move_intent(map, dir * 66., SIM_STEP);
                    p.remember_floor(map);
                }
                assert!(
                    p.height == 0. && (p.pos - at).dot(dir) > 21. && !b.board.blocked(p.pos, 5.),
                    "{t:?} {dir:?}"
                );
                count += 1;
            }
        }
        assert_eq!(b.shattered.len(), delta::panes().len());
        let mut setup = b.map_view();
        if let Map::Skirmish(s) = &mut setup {
            s.board.set_cell(delta::doors()[0], CellKind::Floor);
            s.board.reset_house_state();
            assert!(delta::doors().iter().all(|&t| s.board.wall(t)));
            assert!(delta::panes().iter().all(|&t| s.board.glass(t)));
        }
        let fresh = game(137, false);
        assert!(
            delta::panes()
                .iter()
                .all(|&t| fresh.battle.as_ref().unwrap().board.glass(t))
        );
        println!("{count} directional walking jumps");
    }

    #[test]
    fn drowning_resolution() {
        use crate::net::protocol::{kill_cause_to_u8,kill_cause_from_u8};
        for server in [false,true] {
            for (pulse,hp,cause) in [
                (false,12.,KillCause::Drowning),
                (true,30.,KillCause::Drowning),
                (true,24.,KillCause::Storm),
            ] {
                let mut g=game(123,server);
                let b=g.battle.as_mut().unwrap();
                b.survival.as_mut().unwrap().posts.clear();
                b.deploy_survival(21.);
                let pos=center(ivec2(253,46));
                if server {
                    b.set_slot_input(0,BotInput{dive:true,..Default::default()});
                    // A previous attacker must not inherit the subsequent water death.
                    b.score_hit(1,0,100,Vec2::X,DamageSource::Bullet);
                }
                b.time=END-18.;
                let round=b.survival.as_mut().unwrap();
                round.pulse=if pulse {1.-SIM_STEP} else {0.};
                round.focus=center(ivec2(32,32));
                if let Some(f)=b.fighters[1].as_mut() {f.pos=round.focus;}
                let f=b.fighters[0].as_mut().unwrap();
                f.pos=pos;
                f.diving=true;
                f.oxygen=0.;
                f.drown=0.5-SIM_STEP;
                f.hp=hp;
                f.armor=ArmorState::from_level(ArmorLevel::Lv3);
                let vest=f.armor.durability_units;
                b.update_step(None,SIM_STEP,true);
                assert_eq!(b.kill_feed.len(),1);
                assert_eq!(b.kill_feed[0].cause,cause);
                assert_eq!(b.stats[0].environment.unwrap().0,cause);
                assert!(b.stats[0].eliminated_by.is_none());
                assert_eq!(b.stats[0].deaths,1);
                assert!(b.stats.iter().all(|st|st.eliminations==0));
                assert_eq!(b.winner(),server.then_some(1));
                assert!(b.is_finished());
                assert!(b.drops.iter().any(|d|d.death.is_some()&&matches!(d.item,DropItem::Armor(a) if a.durability_units==vest)));
                let (tag,sub)=kill_cause_to_u8(cause);
                assert_eq!(kill_cause_from_u8(tag,sub),cause);
                println!("server={server} storm={pulse} hp={hp} lethal={cause:?} tag={tag} deaths=1 kills=0");
            }
        }
    }

    #[test]
    fn valley_furniture_bullets() {
        let mut g=game(137,true);
        let b=g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
        b.deploy_survival(21.);
        for (tile,high,wood) in [(ivec2(30,51),false,true),(ivec2(38,46),true,true),(ivec2(29,55),false,true),(ivec2(39,55),true,false)] {
            let p=center(tile);
            assert!(b.board.blocked(p,RADIUS));
            assert_eq!(b.board.body_blocked(p,RADIUS,18.),high);
            assert_eq!(b.board.blocked_projectile(p,0.,18.).is_some(),high);
            assert_eq!(b.damage_obstacle(tile,1),(wood,false));
            b.bullets.push(Projectile{
                human_launch:None,release_distance:0.,special:None,owner:0,pos:p-Vec2::Y*TILE,
                dir:Vec2::Y,traveled:0.,visible_after:0.,owner_is_human:false,range:400.,
                speed:4000.,damage:100.,width:0.,height:10.,settings:None,source:DamageSource::Bullet
            });
            b.update_step(None,1./60.,true);
            assert_eq!(b.board.blocked(p,RADIUS),!wood,"{tile:?}");
            assert_eq!(b.destroyed_tiles.contains(&tile),wood);
        }
    }

    #[test]
    fn shore_walk_preserves_full_east_route() {
        // Retain the original 164 -> 177 route in fixed simulation time.
        // Derive every expected step from the map and walk/run settings.
        let mut tracks = Vec::new();
        for server in [false, true] {
            let mut g = game(57, server);
            let b = g.battle.as_mut().unwrap();
            b.survival.as_mut().unwrap().posts.clear();
            b.deploy_survival(21.);
            let mut at = center(ivec2(164, 125));
            let f = b.fighters[0].as_mut().unwrap();
            f.pos = at;
            f.previous = at;
            g.player.pos = at;
            g.player.last_clear_pos = at;
            let mut track = Vec::new();
            let bal = crate::balance::combat_balance();
            let mut shallow = 0;
            while !g.battle.as_ref().unwrap().board.deep(at) {
                let dir = if at.x < center(ivec2(177, 125)).x {
                    Vec2::X
                } else {
                    -Vec2::Y
                };
                let b = g.battle.as_mut().unwrap();
                let speed = if b.board.water(at) {
                    shallow += 1;
                    // Shallow water disables sprint and preserves dry-land walking speed.
                    bal.walk_speed
                } else {
                    bal.run_speed
                };
                if server {
                    b.set_slot_input(
                        0,
                        BotInput {
                            movement: dir,
                            aim: Vec2::X,
                            run: true,
                            ..Default::default()
                        },
                    );
                }
                step(
                    &mut g,
                    Controls {
                        movement: dir,
                        run: true,
                        ..Default::default()
                    },
                );
                at += dir * speed * SIM_STEP;
                let b = g.battle.as_ref().unwrap();
                let actual = b.fighters[0].as_ref().unwrap().pos;
                assert!(
                    at.distance(actual) < 0.001,
                    "server={server} expected={at:?} actual={actual:?}"
                );
                assert!(!b.board.blocked(actual, 5.));
                track.push(actual);
            }
            assert!(shallow > 0 && at.y < center(ivec2(177, 124)).y);
            println!(
                "shore server={server} ticks={} shallow={shallow} end={at:?}",
                track.len()
            );
            tracks.push(track);
        }
        assert_eq!(tracks[0], tracks[1]);
    }

    #[test]
    fn swim_and_dive() {
        use crate::authority::fighter_visible_to_team;
        for server in [false,true] {
            let mut g=game(57,server);
            let b=g.battle.as_mut().unwrap();
            b.survival.as_mut().unwrap().posts.clear();
            b.deploy_survival(21.);
            let deep=center(ivec2(253,46));
            let shallow=center(ivec2(220,84));
            assert!(b.board.water(shallow)&&!b.board.deep(shallow)&&b.board.deep(deep));
            b.fixture_gun(WeaponKind::Carbine,false);
            let place=|g:&mut Game,pos:Vec2| {
                let f=g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap();
                f.pos=pos;f.previous=pos;
                g.player.pos=pos;g.player.last_clear_pos=pos;
            };
            let advance=|g:&mut Game,dive:bool,jump:bool| {
                if server {g.battle.as_mut().unwrap().set_slot_input(0,BotInput{dive,jump,..Default::default()});}
                step(g,Controls{dive,jump,..Default::default()});
            };
            g.player.loadout=Loadout::single_weapon(WeaponKind::Carbine);
            g.player.equip_fresh(WeaponKind::Carbine);
            place(&mut g,shallow);
            advance(&mut g,false,true);
            assert!(g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap().lift()>0.);
            place(&mut g,deep);
            advance(&mut g,false,true);
            let f=g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap();
            assert_eq!(f.lift(),0.);
            assert_eq!(f.active_item(),None);
            for gun in [WeaponKind::Dagger,WeaponKind::Pistol] {
                let mut l=Loadout::single_weapon(WeaponKind::Carbine);
                l.slots[grenade::SLOT_SIDEARM]=Some(SlotEntry::weapon(gun));
                g.player.loadout=l;g.player.apply_active_slot(true);
                g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().loadout=l;
                advance(&mut g,false,true);
                assert_eq!(g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap().active_item(),Some(SlotItem::Weapon(gun)));
            }
            for _ in 0..765 {advance(&mut g,true,true);}
            let b=g.battle.as_ref().unwrap();
            let f=b.fighters[0].as_ref().unwrap();
            assert!(f.diving&&f.oxygen==0.&&f.hp<max_hp()&&f.active_item().is_none());
            assert!(!fighter_visible_to_team(b,1,0,false));
            let hp=f.hp;
            g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().drown=0.499;
            advance(&mut g,false,false);
            let f=g.battle.as_ref().unwrap().fighters[0].as_ref().unwrap();
            assert_eq!(f.hp,hp);
            assert_eq!(f.drown,0.);
            assert!(!f.diving&&f.oxygen>0.&&f.active_item().is_some());
        }
    }
    #[test]
    fn survival_water() {
        let mut g = game(137, false);
        let map = g.live_map();
        let p = &mut g.player;
        let wet = center(ivec2(253, 46));
        let dry = center(ivec2(31, 44));
        p.pos = dry;
        let speed = p.move_intent(map, Vec2::X * 90., 0.1);
        p.pos = wet;
        assert_eq!(p.move_intent(map, Vec2::X * 90., 0.1), speed / 3.);
        for (kind, pos, fire) in [
            (WeaponKind::Carbine, wet, false),
            (WeaponKind::Pistol, wet, true),
            (WeaponKind::Carbine, dry, true),
        ] {
            p.equip_fresh(kind);
            p.pos = pos;
            p.last_clear_pos = pos;
            let shot = Game::step_human(
                false,
                map,
                p,
                &crate::game::ThrowLocation::Carried,
                &crate::game::ThrowLocation::Carried,
                &mut Default::default(),
                &mut vec![],
                &mut vec![],
                SIM_STEP,
                Controls {
                    attack: true,
                    attack_pressed: true,
                    ..Default::default()
                },
            );
            assert_eq!(shot.is_some(), fire, "{kind:?}");
        }
    }
    #[test]
    fn supply_two_seats_compete() {
        use crate::{
            game::VicinityRef,
            inventory_action::{InventoryAction, PendingOrigin},
        };
        let mut g = game(137, true);
        let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
        b.prep_timer = SIM_STEP;
        step(&mut g, Default::default());
        let b = g.battle.as_mut().unwrap();
        b.step_airspace();
        b.time += 31.;
        b.step_airspace();
        let c = b.survival.as_ref().unwrap().air.crates[0].clone();
        for seat in 0..2 {
            b.fighters[seat].as_mut().unwrap().pos = c.point.into();
        }
        let d = b
            .drops
            .iter()
            .find(|d| d.death == Some(c.key) && matches!(d.item, DropItem::Armor(_)))
            .unwrap();
        let action = InventoryAction::Quick(PendingOrigin::Vicinity(VicinityRef::SkirmishDrop(d.id)));
        for seat in [1, 0, 1] {
            g.slot_inventory(seat, Some(action));
        }
        let b = g.battle.as_ref().unwrap();
        assert_eq!(
            b.fighters[1].as_ref().unwrap().armor,
            ArmorState::from_level(ArmorLevel::Lv3)
        );
        assert_eq!(b.fighters[0].as_ref().unwrap().armor, ArmorState::NONE);
        assert_eq!(b.drops.iter().filter(|d| d.death == Some(c.key)).count(), 5);
    }
    #[test]
    fn supply_stages_and_contents() {
        use crate::inventory::Medicine;
        let mut double = false;
        for seed in 0..16 {
            let mut g = game(seed, false);
            let b = g.battle.as_mut().unwrap();
            let dist = b.board.distances(ivec2(192, 192));
            let mut t = 0.;
            for (i, (wait, moving, _, _)) in STAGES.into_iter().enumerate() {
                b.time = t;
                b.step_airspace();
                let r = b.survival.as_ref().unwrap();
                assert_eq!(r.launched, (i + 1).min(4));
                let z = r.zone(t);
                if i < 4 {
                    let f = r.air.flight.as_ref().unwrap();
                    assert_eq!(f.start, t);
                    assert!(r.pending.len() == 1 || i == 2 && r.pending.len() == 2);
                    double |= r.pending.len() == 2;
                    for &(when, p) in &r.pending {
                        assert!(f.position(when).distance(p) < 0.1);
                        assert!(p.distance(z.target) <= z.next && p.distance(z.center) <= z.radius);
                        assert!(
                            !b.board.deep(p)
                                && !b.board.blocked(p, RADIUS)
                                && dist[index(cell(p))] < u16::MAX
                        );
                        assert!(
                            !delta::map()
                                .homes
                                .iter()
                                .any(|&(x, y, w, h)| (x..x + w).contains(&cell(p).x)
                                    && (y..y + h).contains(&cell(p).y))
                        );
                    }
                } else {
                    assert!(r.pending.is_empty() && r.air.flight.is_none())
                }
                b.time = t + 31.;
                b.step_airspace();
                t += wait + moving;
            }
            for c in &b.survival.as_ref().unwrap().air.crates {
                let items: Vec<_> = b
                    .drops
                    .iter()
                    .filter(|d| d.death == Some(c.key))
                    .map(|d| d.item)
                    .collect();
                assert_eq!(items.len(), 6);
                let DropItem::Slot(e) = items[0] else {
                    panic!()
                };
                let SlotItem::Weapon(w) = e.item else {
                    panic!()
                };
                assert!(AIRDROP_WEAPONS.contains(&w) && e.ammo == Some(0));
                let caliber = AmmoCaliber::for_weapon(w).unwrap();
                let count = if caliber == AmmoCaliber::Magnum {
                    20
                } else {
                    supply::paired(w, true)
                };
                assert_eq!(items[1], DropItem::Ammo { caliber, count });
                assert_eq!(
                    items[2],
                    DropItem::Armor(ArmorState::from_level(ArmorLevel::Lv3))
                );
                assert_eq!(items[3], DropItem::Backpack(BackpackKind::Lv3));
                assert_eq!(items[4], DropItem::Med(Medicine::Kit, 2));
                assert!(matches!(items[5],DropItem::Attachment(a) if b.profiles.allows(w,a)));
            }
            use WeaponKind::*;
            for (w, count) in [
                (Carbine, 60),
                (Catalog2, 60),
                (Rifle, 20),
                (Shotgun, 16),
                (Pistol, 30),
                (Crossbow, 10),
            ] {
                let v = b.airdrop_items(&[w]);
                assert_eq!(
                    v[1],
                    DropItem::Ammo {
                        caliber: AmmoCaliber::for_weapon(w).unwrap(),
                        count
                    }
                );
            }
        }
        assert!(double);
        let mut g = game(3, false);
        let b = g.battle.as_mut().unwrap();
        let mut pool = AIRDROP_WEAPONS.to_vec();
        pool.push(WeaponKind::Carbine);
        let mut seen = Vec::new();
        for _ in 0..128 {
            let items = b.airdrop_items(&pool);
            let DropItem::Slot(e) = items[0] else {
                panic!()
            };
            let SlotItem::Weapon(w) = e.item else {
                panic!()
            };
            seen.push(w);
            assert_eq!(
                items[1],
                DropItem::Ammo {
                    caliber: AmmoCaliber::for_weapon(w).unwrap(),
                    count: supply::paired(w, true)
                }
            );
        }
        assert!(pool.iter().all(|w| seen.contains(w)));
    }
    #[test]
    fn survival_geometry() {
        let board = Ruin::Delta.board();
        let dist = delta::with_open_doors(board).distances(ivec2(192, 192));
        for seed in 0..4096 {
            let count = if seed % 2 == 0 { 20 } else { 32 };
            let (rich, points) = sectors(&board, &mut Roll(seed), count);
            assert!(rich.iter().all(|p| points.contains(&cell(*p))));
            assert_ne!(rich[0], rich[1]);
            assert_eq!(points.len(), count);
            for (i, &p) in points.iter().enumerate() {
                assert!(!board.blocked(center(p), RADIUS) && dist[index(p)] < u16::MAX);
                assert!(points[..i].iter().all(|q| (p - *q).length_squared() >= 100));
            }
            assert!(
                points
                    .iter()
                    .filter(|p| (p.x - 192).abs().max((p.y - 192).abs()) > 110)
                    .count()
                    >= 10
            );
        }
        let mut sums = [0; 3];
        let mut homes = [0; 3];
        for seed in 0..128 {
            let g = game(seed, false);
            let b = g.battle.as_ref().unwrap();
            let mut counted = 0;
            let mut loose = 0;
            for &(x, y, w, h) in &delta::map().homes {
                let inside =
                    |p: IVec2| (x + 1..x + w - 1).contains(&p.x) && (y + 1..y + h - 1).contains(&p.y);
                let group: Vec<_> = b.drops.iter().filter(|d| inside(cell(d.pos))).collect();
                counted += group.len();
                let area = (x + 1..x + w - 1)
                    .flat_map(|u| (y + 1..y + h - 1).map(move |v| ivec2(u, v)))
                    .filter(|&p| reachable(board.survey().unwrap(),p) && !board.blocked(center(p), RADIUS))
                    .count();
                let rich = b
                    .survival
                    .as_ref()
                    .unwrap()
                    .rich
                    .contains(&center(ivec2(x + w / 2, y + h / 2)));
                let tier = supply::tier(area, rich);
                homes[tier] += 1;
                sums[tier] += group.len();
                assert!([2..=4, 6..=13, 13..=19][tier].contains(&group.len()));
                let mut cells = std::collections::HashSet::new();
                let mut paired = false;
                for (i, d) in group.iter().enumerate() {
                    let p = cell(d.pos);
                    assert!(!b.spawn_points.contains(&p));
                    assert!(
                        dist[index(p)] < u16::MAX && !board.blocked(d.pos, RADIUS) && cells.insert(p)
                    );
                    match d.item {
                        DropItem::Armor(a) => {
                            assert!(matches!(a.level, ArmorLevel::Lv1 | ArmorLevel::Lv2))
                        }
                        DropItem::Backpack(BackpackKind::Lv3) => assert_eq!(tier, 2),
                        DropItem::Slot(e)
                            if let SlotItem::Weapon(w) = e.item
                                && let Some(cal) = AmmoCaliber::for_weapon(w) =>
                        {
                            assert_eq!(e.ammo, Some(0));
                            let next = group[i + 1];
                            assert_eq!(d.pos.distance(next.pos), TILE);
                            let expected = supply::paired(w, false);
                            assert!(
                                matches!(next.item,DropItem::Ammo{caliber,count} if caliber==cal&&count==expected)
                            );
                            paired = true;
                        }
                        DropItem::Ammo { caliber, count } => {
                            assert_ne!(caliber, AmmoCaliber::Magnum);
                            if !paired {
                                loose += 1;
                                assert!(
                                    match caliber {
                                        AmmoCaliber::Gauge12 => 8..=20,
                                        AmmoCaliber::Bolt => 3..=10,
                                        _ => 20..=70,
                                    }
                                    .contains(&count)
                                );
                            }
                            paired = false;
                        }
                        _ => {}
                    }
                }
            }
            assert_eq!(counted, b.drops.len());
            assert!(loose > 0 && counted > 56 * 9);
            let round = b.survival.as_ref().unwrap();
            assert!(!board.blocked(round.focus, RADIUS));
            let mut old = round.zone(0.);
            for t in 1..=END as usize {
                let z = round.zone(t as f32);
                assert!(z.radius + old.center.distance(z.center) <= old.radius + 0.01);
                assert!(z.center.distance(round.focus) <= z.radius + 0.01);
                old = z;
            }
        }
        println!("tier samples {homes:?} items {sums:?}");
        assert!(homes.iter().all(|&n| n > 0));
        assert!((680..=1020).contains(&(sums.iter().sum::<usize>() / 128)));
        println!("128 rounds, 7168 homes, tiered loot, nested circles and reachable focus");
    }

    fn step(g: &mut Game, input: Controls) {
        g.update_step(SIM_STEP, input, false, false);
    }
    fn walk(g: &mut Game, to: Vec2, server: bool) {
        let b = g.battle.as_ref().unwrap();
        let mut route = b.board;
        for &door in delta::doors() {
            route.set_cell(door, CellKind::Floor);
        }
        let dist = route.distances(cell(to));
        let mut tile = cell(b.human().unwrap().pos);
        let mut ticks = 0;
        while tile != cell(to) {
            tile = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                .map(|d| tile + d)
                .into_iter()
                .find(|&p| dist[index(p)] < dist[index(tile)])
                .unwrap();
            loop {
                let b = g.battle.as_mut().unwrap();
                if b.board.material_is(tile, b'd')
                    && b.board.wall(tile)
                    && b.human().unwrap().pos.distance(center(tile)) <= 26.
                {
                    if server {
                        g.slot_inventory(0, None);
                    } else {
                        g.pick_up_skirmish_item();
                    }
                    assert!(!g.battle.as_ref().unwrap().board.wall(tile));
                    continue;
                }
                let delta = center(tile) - b.human().unwrap().pos;
                if delta.length() < 2.5 {
                    break;
                }
                let axis = delta.normalize();
                if server {
                    b.set_slot_input(
                        0,
                        BotInput {
                            movement: axis,
                            aim: axis,
                            run: true,
                            ..Default::default()
                        },
                    );
                }
                step(
                    g,
                    Controls {
                        movement: axis,
                        run: true,
                        ..Default::default()
                    },
                );
                ticks += 1;
                assert!(ticks < 6000);
            }
        }
        println!("walk {ticks} ticks to {tile:?}");
    }
    #[test]
    fn survival_humans() {
        for server in [false, true] {
            let mut g = game(137, server);
            let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
            let initial=b.drops.len();
            let (gun,ammo,k)=b.drops.windows(2).filter(|ds|matches!(ds[0].item,DropItem::Slot(e) if e.item==SlotItem::Weapon(WeaponKind::Carbine))).flat_map(|ds|b.spawn_points.iter().enumerate().map(move |(k,&p)|(ds[0].pos,ds[1].pos,k,center(p).distance(ds[0].pos)))).min_by(|a,b|a.3.total_cmp(&b.3)).map(|(a,b,k,_)|(a,b,k)).unwrap();
            assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(k)));
            if server {
                assert!(b.set_slot_spawn_choice(1, SpawnChoice::Point(k)));
                assert!(b.set_slot_spawn_choice(1, SpawnChoice::Point((k + 1) % 20)));
                b.request_slot_respawn(1);
            }
            b.request_slot_respawn(0);
            step(&mut g, Default::default());
            let b = g.battle.as_ref().unwrap();
            assert!(!b.is_finished() && b.human().unwrap().hp > 0.);
            assert!(
                b.human().unwrap().loadout.slots.iter().all(Option::is_none)
                    && b.human().unwrap().inventory.backpack.is_none()
            );
            if !server {
                assert_eq!(g.player.pos, b.human().unwrap().pos);
                assert_eq!(g.player.weapon, None);
            }
            for at in [gun, ammo] {
                walk(&mut g, at, server);
                if server {
                    g.slot_inventory(0, None);
                } else {
                    g.pick_up_skirmish_item();
                }
            }
            for t in 0..220 {
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(
                        0,
                        BotInput {
                            aim: Vec2::X,
                            reload: t == 50,
                            held: t >= 200,
                            pressed: t == 200,
                            ..Default::default()
                        },
                    );
                }
                step(
                    &mut g,
                    Controls {
                        reload: t == 50,
                        attack: t >= 200,
                        attack_pressed: t == 200,
                        ..Default::default()
                    },
                );
            }
            let b = g.battle.as_mut().unwrap();
            let f = b.human().unwrap();
            assert_eq!(f.loadout.active_weapon(), Some(WeaponKind::Carbine));
            assert!(
                f.inventory.backpack.is_none()
                    && f.inventory
                        .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap())
                        > 0
            );
            println!(
                "server={server} ammo after firing={:?} drops={}",
                f.ammo(),
                b.drops.len()
            );
            assert_eq!(b.drops.len(), initial-2);
            assert!(
                b.launches[0] > 0
                    || !server && g.player.carbine.rounds() < g.player.carbine.settings.capacity()
            );
            let before = f
                .inventory
                .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap());
            for t in 0..240 {
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(
                        0,
                        BotInput {
                            aim: Vec2::X,
                            reload: t == 0,
                            ..Default::default()
                        },
                    );
                }
                step(
                    &mut g,
                    Controls {
                        reload: t == 0,
                        ..Default::default()
                    },
                );
            }
            let b = g.battle.as_mut().unwrap();
            let f = b.human().unwrap();
            assert!(
                f.inventory
                    .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap())
                    < before
            );
            let loaded = f.ammo().unwrap().0;
            assert!(loaded > 0);
            println!("reloaded without pack {:?}", f.ammo());
            b.time = END-22.;
            let focus = b.survival.as_ref().unwrap().focus;
            if server {
                b.fighters[1].as_mut().unwrap().pos = focus;
            }
            for _ in 0..61 {
                step(&mut g, Default::default());
            }
            assert!(g.battle.as_ref().unwrap().human().unwrap().hp < max_hp());
            for _ in 0..300 {
                step(&mut g, Default::default());
            }
            let b = g.battle.as_mut().unwrap();
            assert!(b.is_finished() && !b.request_slot_respawn(0));
            if server {
                assert_eq!(b.winner(), Some(1));
            } else {
                assert!(g.phase == Phase::Lost);
            }
            assert!(b.drops.iter().any(|d| d.death.is_some()
                && matches!(d.item, DropItem::Slot(e) if e.ammo==Some(loaded))));
        }
    }

    #[test]
    fn survival_full_clock() {
        let mut g = game(137, false);
        let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
        let original=b.drops.len();
        let focus = b.survival.as_ref().unwrap().focus;
        let k = b
            .spawn_points
            .iter()
            .position(|p| (p.x < 100) != (focus.x < 100. * TILE))
            .unwrap_or(0);
        b.set_human_spawn_choice(SpawnChoice::Point(k));
        b.request_human_respawn();
        step(&mut g, Default::default());
        walk(&mut g, focus, false);
        let mut stage = 0;
        for _ in 0..(END as usize+1)*60 {
            step(&mut g, Default::default());
            let b = g.battle.as_ref().unwrap();
            let zone = b.survival.as_ref().unwrap().zone(b.time);
            if zone.stage != stage {
                stage = zone.stage;
                println!(
                    "continuous 60 Hz stage {stage} time {} hp {}",
                    b.time,
                    b.human().unwrap().hp
                );
            }
            if g.phase == Phase::Won {
                break;
            }
        }
        let b = g.battle.as_ref().unwrap();
        assert!(g.phase == Phase::Won && b.time >= END && b.time < END + 0.1);
        assert!(b.crates.is_empty() && b.zones.is_empty() && b.drops.iter().filter(|d|d.death.is_none()).count() == original && b.survival.as_ref().unwrap().air.crates.len()>=4);
        println!(
            "solo survived {} s, all {} floor items persisted",
            b.time,
            b.drops.len()
        );
    }
    #[test]
    fn survival_conflicts_and_finish() {
        use crate::{
            game::VicinityRef,
            inventory_action::{InventoryAction, PendingOrigin},
        };
        let mut g = game(44, true);
        let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
        assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(2)));
        b.request_slot_respawn(0);
        assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(7)));
        assert!(!b.prep_ready[0]);
        b.prep_timer = SIM_STEP;
        step(&mut g, Default::default());
        let b = g.battle.as_mut().unwrap();
        assert_ne!(b.selected_spawn[0], b.selected_spawn[1]);
        let initial=b.drops.len();
        let d = *b.drops.iter().find(|d|matches!(d.item,DropItem::Slot(e) if e.ammo==Some(0))).unwrap();
        for f in b.fighters.iter_mut().flatten() {
            f.pos = d.pos;
        }
        let action =
            InventoryAction::Quick(PendingOrigin::Vicinity(VicinityRef::SkirmishDrop(d.id)));
        for i in [0, 1, 0] {
            g.slot_inventory(i, Some(action));
        }
        let b = g.battle.as_mut().unwrap();
        assert_eq!(b.drops.len(), initial-1);
        assert_eq!(
            b.fighters
                .iter()
                .flatten()
                .filter(|f| f.slot.role==Role::Human && f.loadout.active_weapon().is_some())
                .count(),
            1
        );
        let f = b.fighters[0].as_mut().unwrap();
        let slot = f.loadout.slots[f.loadout.active].as_mut().unwrap();
        slot.attachments
            .install(AttachmentKind::Laser, [true; 6])
            .unwrap();
        f.armor = ArmorState::from_level(ArmorLevel::Lv3);
        let durability = f.armor.durability_units;
        b.time = END-20.;
        let focus = b.survival.as_ref().unwrap().focus;
        for f in b.fighters.iter_mut().flatten() {
            f.pos = center(ivec2(192, 192));
        }
        for _ in 0..60 {
            step(&mut g, Default::default());
        }
        let b = g.battle.as_mut().unwrap();
        let f = b.human().unwrap();
        assert_eq!(f.hp, max_hp() - 25.);
        assert_eq!(f.armor.durability_units, durability);
        for f in b.fighters.iter_mut().flatten() {
            f.pos = focus;
        }
        for _ in 0..360 {
            step(&mut g, Default::default());
        }
        let b = g.battle.as_mut().unwrap();
        assert_eq!(b.human().unwrap().hp, max_hp() - 25.);
        for f in b.fighters.iter_mut().flatten() {
            f.pos = center(ivec2(192, 192));
            f.hp = 1.;
        }
        for _ in 0..60 {
            step(&mut g, Default::default());
        }
        let b = g.battle.as_ref().unwrap();
        assert!(b.is_finished() && b.winner().is_none() && b.survivors() == 0);
        assert_eq!(b.drops.iter().filter(|d|matches!(d.item,DropItem::Slot(e) if e.attachments.slots.contains(&Some(AttachmentKind::Laser)))).count(),1);
        println!(
            "timeout, contention, armor bypass, reentry, no regen, simultaneous draw, single whole gun drop passed"
        );
        let mut g = game(555, false);
        let b = g.battle.as_mut().unwrap();
        b.prep_timer = SIM_STEP;
        step(&mut g, Default::default());
        let b = g.battle.as_mut().unwrap();
        g.player.pos = b.survival.as_ref().unwrap().focus;
        b.time = END - 0.05;
        for _ in 0..6 {
            step(&mut g, Default::default());
        }
        assert!(g.phase == Phase::Won);
        let Map::Skirmish(s) = g.restart_map() else {
            panic!()
        };
        assert_ne!(s.seed, 555);
    }

    #[test]
    fn new_weapons_10_catalog_whitelists_airdrop_and_racks() {
        use crate::attachments::{AttachmentKind::*, AttachmentSlot};
        use crate::gun_settings::{Field, FireMode, Gun, Tuning};
        use crate::weapon::{DMRS, RIFLES, SHOTGUNS, SMGS};
        use crate::weapon_settings::WeaponProfiles;
        use WeaponKind::*;

        // 1. Legacy 0..=9 enum stability and appended 10..=19 ordering.
        assert_eq!(WeaponKind::ALL.len(), 20);
        let expected = [
            Dagger, Saber, Spear, Crossbow, Pistol, Carbine, Rifle, Shotgun, Catalog2, Frost,
            S686, S12K, Akm, M16A4, Groza, Pp19Bizon, Mp5, Mini14, Slr, Mk14,
        ];
        assert_eq!(WeaponKind::ALL, expected);
        for (i, w) in expected.iter().enumerate() {
            assert_eq!(*w as usize, i);
        }
        assert_eq!(SHOTGUNS, &[Shotgun, S686, S12K]);
        assert_eq!(DMRS, &[Mini14, Slr, Mk14]);
        assert!(RIFLES.contains(&Akm) && RIFLES.contains(&M16A4) && RIFLES.contains(&Groza));
        assert!(SMGS.contains(&Pp19Bizon) && SMGS.contains(&Mp5));
        assert_eq!(AIRDROP_WEAPONS, &[Frost, Groza, Mk14]);

        // 2. Tuning JSON load & distinct weapon identity checks.
        let tuning = Tuning::default();
        let cfg = |w: WeaponKind| tuning.catalog[w.asset_index().unwrap()];
        assert_eq!(cfg(S686)[Field::Capacity], 2.0);
        assert_eq!(cfg(S686)[Field::Pellets], 8.0);
        assert_eq!(cfg(S12K)[Field::Capacity], 5.0);
        assert_eq!(cfg(S12K)[Field::Pellets], 8.0);
        assert!(!cfg(M16A4).mode_enabled(FireMode::Auto));
        assert!(cfg(M16A4).mode_enabled(FireMode::Burst));
        assert!(cfg(M16A4).mode_enabled(FireMode::Single));
        assert_eq!(cfg(Pp19Bizon)[Field::Capacity], 53.0);
        assert!(cfg(Mk14).mode_enabled(FireMode::Auto));
        assert!(cfg(Mk14).mode_enabled(FireMode::Single));
        assert_eq!(cfg(Groza)[Field::Damage], 20.0);

        // 3. Calibers & paired ammo checks.
        assert_eq!(AmmoCaliber::for_weapon(S686), Some(AmmoCaliber::Gauge12));
        assert_eq!(AmmoCaliber::for_weapon(S12K), Some(AmmoCaliber::Gauge12));
        assert_eq!(AmmoCaliber::for_weapon(Akm), Some(AmmoCaliber::Mm762));
        assert_eq!(AmmoCaliber::for_weapon(M16A4), Some(AmmoCaliber::Mm556));
        assert_eq!(AmmoCaliber::for_weapon(Groza), Some(AmmoCaliber::Mm762));
        assert_eq!(AmmoCaliber::for_weapon(Pp19Bizon), Some(AmmoCaliber::Mm9));
        assert_eq!(AmmoCaliber::for_weapon(Mp5), Some(AmmoCaliber::Mm9));
        assert_eq!(AmmoCaliber::for_weapon(Mini14), Some(AmmoCaliber::Mm556));
        assert_eq!(AmmoCaliber::for_weapon(Slr), Some(AmmoCaliber::Mm762));
        assert_eq!(AmmoCaliber::for_weapon(Mk14), Some(AmmoCaliber::Mm762));
        assert_eq!(paired(Frost, true), 20);
        assert_eq!(paired(Groza, true), 60);
        assert_eq!(paired(Mk14, true), 40);
        assert_eq!(paired(Mini14, false), 30);
        assert_eq!(paired(S686, false), 16);

        // 4. Differentiated default attachment whitelists + dev-panel override + reset.
        let mut profiles = WeaponProfiles::factory();
        assert!(profiles.allows(S686, Choke));
        assert!(!profiles.allows(S686, Suppressor));
        assert!(!profiles.allows(S686, VerticalGrip));
        assert!(!profiles.allows(S686, Scope4));
        assert!(profiles.allows(S686, RedDot) && profiles.allows(S686, Scope2));
        assert!(profiles.allows(S12K, Choke) && profiles.allows(S12K, Suppressor));
        assert!(!profiles.allows(S12K, Scope8));
        assert!(profiles.allows(Groza, Suppressor));
        assert!(!profiles.allows(Groza, MuzzleBrake));
        assert!(!profiles.allows(Groza, VerticalGrip));
        assert!(!profiles.allows(Groza, Stock));
        assert!(profiles.allows(M16A4, VerticalGrip) && profiles.allows(M16A4, AngledGrip));
        assert!(!profiles.allows(Akm, VerticalGrip));
        assert!(!profiles.allows(Pp19Bizon, Extended));
        assert!(!profiles.allows(Pp19Bizon, Scope4));
        assert!(profiles.allows(Mp5, VerticalGrip) && profiles.allows(Mp5, Extended));
        assert!(profiles.allows(Mini14, Scope8) && !profiles.allows(Mini14, Stock));
        assert!(profiles.allows(Slr, Scope8) && profiles.allows(Slr, Stock));
        assert!(profiles.allows(Mk14, Scope8) && !profiles.allows(Mk14, VerticalGrip));
        // Developer panel can unlock restricted slots/parts and reset back to realistic defaults.
        profiles.select_parts(Groza, AttachmentSlot::Foregrip, VerticalGrip.bit());
        assert!(profiles.allows(Groza, VerticalGrip));
        profiles.reset_parts(Groza);
        assert!(!profiles.allows(Groza, VerticalGrip));

        // 5. Survival ground loot spawns all 8 non-airdrop new guns & 0 airdrop weapons;
        //    airdrop pool covers all 3 (Frost, Groza, Mk14).
        let mut ground_seen = std::collections::HashSet::new();
        for seed in 1..=16u64 {
            let g = game(seed, false);
            let b = g.battle.as_ref().unwrap();
            for d in &b.drops {
                if let DropItem::Slot(e) = d.item
                    && let SlotItem::Weapon(w) = e.item
                {
                    assert!(
                        !AIRDROP_WEAPONS.contains(&w),
                        "airdrop weapon {w:?} spawned on ground"
                    );
                    ground_seen.insert(w as usize);
                }
            }
        }
        for w in [S686, S12K, Akm, M16A4, Pp19Bizon, Mp5, Mini14, Slr] {
            assert!(
                ground_seen.contains(&(w as usize)),
                "ground weapon {w:?} missing from survival pool"
            );
        }
        let mut g = game(42, false);
        let b = g.battle.as_mut().unwrap();
        let mut air_seen = std::collections::HashSet::new();
        for _ in 0..96 {
            let items = b.airdrop_items(AIRDROP_WEAPONS);
            let DropItem::Slot(e) = items[0] else { panic!() };
            let SlotItem::Weapon(w) = e.item else { panic!() };
            assert!(AIRDROP_WEAPONS.contains(&w));
            let DropItem::Ammo { caliber, count } = items[1] else { panic!() };
            assert_eq!(caliber, AmmoCaliber::for_weapon(w).unwrap());
            assert_eq!(count, paired(w, true));
            air_seen.insert(w as usize);
        }
        for w in AIRDROP_WEAPONS {
            assert!(air_seen.contains(&(*w as usize)), "airdrop pool missed {w:?}");
        }

        // 6. Real display names for all 10 new weapons.
        use crate::localization::Language;
        for (w, expected_name) in [
            (S686, "S686"),
            (S12K, "S12K"),
            (Akm, "AKM"),
            (M16A4, "M16A4"),
            (Groza, "Groza"),
            (Pp19Bizon, "PP-19 Bizon"),
            (Mp5, "MP5"),
            (Mini14, "Mini 14"),
            (Slr, "SLR"),
            (Mk14, "Mk14"),
        ] {
            assert_eq!(profiles.name(w, Language::English), expected_name);
            assert_eq!(profiles.name(w, Language::SimplifiedChinese), expected_name);
        }

        // 7. Gun enum round-trip for every new firearm.
        for w in [S686, S12K, Akm, M16A4, Groza, Pp19Bizon, Mp5, Mini14, Slr, Mk14] {
            let idx = w.asset_index().unwrap();
            assert_eq!(WeaponKind::from_gun(Gun::Catalog(idx)), w);
        }
    }
}
