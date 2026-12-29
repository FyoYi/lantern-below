use lantern_below::{
    arena::Map,
    editor::{
        combat::{SpawnChoice, survival},
        ruins::Ruin,
    },
    game::Game,
    profile::Profile,
};
fn main() {
    std::thread::Builder::new()
        .stack_size(67108864)
        .spawn(|| {
            let p = Profile::legacy();
            for r in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
                let mut init = vec![];
                let mut steps = vec![];
                for i in 0..9 {
                    let now = std::time::Instant::now();
                    let Map::Skirmish(mut setup) = survival::solo_on(r) else {
                        unreachable!()
                    };
                    setup.seed = 137 + i;
                    let mut g = Box::new(Game::with_tuning(
                        Map::Skirmish(setup),
                        p.tuning,
                        p.targets,
                        p.weapons.clone(),
                    ));
                    init.push(now.elapsed().as_micros());
                    let b = g.battle.as_mut().unwrap();
                    b.set_human_spawn_choice(SpawnChoice::Point(0));
                    b.request_human_respawn();
                    g.update(1. / 60., Default::default());
                    let now = std::time::Instant::now();
                    for _ in 0..120 {
                        g.update_step(1. / 60., Default::default(), false, false);
                    }
                    steps.push(now.elapsed().as_micros() / 120);
                }
                init.sort();
                steps.sort();
                println!("{r:?} median init {} us, step {} us", init[4], steps[4]);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
