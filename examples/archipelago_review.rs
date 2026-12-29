#[path="archipelago_review/pier.rs"]
mod pier;
use lantern_below::{
    arena::*,
    editor::{
        board::*,
        combat::{SpawnChoice, survival},
    },
    game::Game,
    menu::{config::*, *},
    view::*,
    *,
};
use macroquad::prelude::*;
// Capture fixture only. Pick a reachable, genuinely stocked gun inside the
// selected building. Walk the floor cells instead of crossing partitions.
fn supply_walk(b: &editor::combat::Battle, start: IVec2) -> (Vec<Vec2>, u32, u32) {
    use editor::combat::DropItem;
    let mut visited = vec![(start, vec![])];
    let mut cursor = 0;
    while cursor < visited.len() {
        let (p, path) = visited[cursor].clone();
        cursor += 1;
        for pair in b.drops.windows(2) {
            let DropItem::Slot(entry) = pair[0].item else {
                continue;
            };
            if cell(pair[0].pos) == p
                && matches!(entry.item, grenade::SlotItem::Weapon(_))
                && matches!(pair[1].item, DropItem::Ammo { .. })
            {
                assert_eq!(pair[0].pos.distance(pair[1].pos), 32.);
                let mut points = path;
                points.extend([pair[0].pos, pair[1].pos]);
                return (points, pair[0].id, pair[1].id);
            }
        }
        for d in [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y] {
            let q = p + d;
            if b.board.material(q.x, q.y) != b'i'
                || b.board.blocked(center(q), 10.)
                || visited.iter().any(|(t, _)| *t == q)
            {
                continue;
            }
            let mut next = path.clone();
            next.push(center(q));
            visited.push((q, next));
        }
    }
    panic!("no gun in selected room");
}
#[macroquad::main("Archipelago review")]
async fn main() {
    let out = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let hero = hero::HeroArt::load();
    let gear = gear_art::GearSprites::load();
    let weapons = weapon_art::WeaponSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let mut settings = AppSettings::default();
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let z = camera.zoom;
    let c = camera.target;
    let movie = out.contains("movie");
    let rt = if movie {
        render_target(960, 540)
    } else {
        render_target(1440, 810)
    };
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(if movie { 2 } else { 3 });
    if let Some(file) = std::env::var_os("LANTERN_BROADSIDE_REPLAY") {
        assert!(movie);
        settings.language=localization::Language::SimplifiedChinese;
        online::review::broadside(std::path::Path::new(&file), &out, &mut camera, &hero, &gear, &weapons, &mut fog, &settings).await;
        return;
    }
    let p = profile::Profile::legacy();
    use editor::ruins::Ruin;
    let ruin = if out.contains("valley") {
        Ruin::Delta
    } else if out.contains("frost") {
        Ruin::Frost
    } else {
        Ruin::Archipelago
    };
    let Map::Skirmish(mut s) = survival::solo_on(ruin) else {
        unreachable!()
    };
    let review_crew = out.contains("airlift-team");
    let inlet = out.contains("airlift-inlet");
    let direct=out.contains("airlift-transfer-pier");
    let transfer=out.contains("airlift-transfer");
    let supply=out.contains("airlift-supply");
    s.seed = if direct {1} else if transfer {pier::seed(&s.board)} else if supply {
        match ruin {Ruin::Archipelago=>161,Ruin::Frost=>12,_=>3}
    } else if inlet {13} else {137};
    let cargo = out.contains("movie-cargo");
    let ship = if cargo { 4 } else { 0 };
    let crew = if review_crew { 4 } else if out.contains("airlift") || out.contains("exchange") || !movie || ruin == Ruin::Frost {
        1
    } else if out.contains("ferry") || cargo {
        6
    } else {
        2
    };
    for i in 1..crew {
        s.slots[i] = s.slots[0];
    }
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());
    if out.contains("exchange") {
        use std::io::Write;
        use ammo::AmmoCaliber;
        use attachments::{AttachmentKind as A, WeaponAttachments};
        use editor::combat::DropItem;
        use grenade::{Loadout, SlotEntry};
        use inventory::InvItemKind;
        use weapon::WeaponKind as W;
        let mut trace = std::fs::File::create(format!("{out}/audit.txt")).unwrap();
        let mut frames = std::io::BufWriter::new(std::fs::File::create(format!("{out}/frames.rgba")).unwrap());
        settings.language=if out.contains("english"){localization::Language::English}else{localization::Language::SimplifiedChinese};
        let b = g.battle.as_mut().unwrap();
        b.set_human_spawn_choice(SpawnChoice::Point(0));
        b.request_human_respawn();
        b.prep_timer=0.001;
        g.update(1./60.,Default::default());
        let b=g.battle.as_mut().unwrap();
        let start=center(ivec2(92,93));
        let end=start+vec2(43.,0.);
        assert!(!b.board.blocked(start,10.)&&!b.board.blocked(end,10.));
        g.player.pos=start;
        b.fighters[0].as_mut().unwrap().pos=start;
        let kit=|w,parts:&[A]| {
            let mut k=WeaponAttachments::new();
            for &a in parts {
                assert!(g.player.profiles.allows(w,a),"{w:?} {a:?}");
                k.install(a,g.player.profiles.attachment_slots(w)).unwrap();
            }
            k
        };
        let old=SlotEntry::weapon_with(W::Akm,Some(17),kit(W::Akm,&[A::RedDot,A::MuzzleBrake]));
        let new=SlotEntry::weapon_with(W::Mini14,Some(3),kit(W::Mini14,&[A::Scope4,A::Suppressor,A::Extended]));
        g.player.loadout=Loadout::empty();
        g.player.loadout.slots[0]=Some(old);
        g.player.loadout.slots[1]=Some(SlotEntry::weapon_with(W::Mp5,Some(12),Default::default()));
        g.player.apply_active_slot(false);
        g.player.inventory.add_item(InvItemKind::Ammo{caliber:AmmoCaliber::Mm762,count:9999});
        assert_eq!(g.player.inventory.remaining_capacity(),0);
        b.sync_human_loadout(g.player.loadout);
        b.restore_human_drop(start,DropItem::Ammo{caliber:AmmoCaliber::Mm556,count:30});
        b.restore_human_drop(end,DropItem::Slot(new));
        for tick in 0..420 {
            let mut input=game::Controls::default();
            if tick>=71 && tick<154 { input.movement=(end-g.player.pos).clamp_length_max(8.)/8.;}
            input.pick_up=matches!(tick,60|166|302);
            input.aim_at=Some(game::AimTarget::Direction(Vec2::X));
            g.update_step(1./60.,input,false,true);
            if tick%4!=0 {continue;}
            let pos=g.player.pos;
            let b=g.battle.as_ref().unwrap();
            writeln!(trace,"{tick} {pos:?} {} {:?} {}",g.player.inventory.pickup_blocked_until-b.time,g.player.weapon,g.player.carbine.rounds()).unwrap();
            if tick==256 || tick==396 {
                let (held,dropped)=if tick==256 {(new,old)}else{(old,new)};
                assert_eq!(g.player.loadout.active_entry(),Some(held));
                assert!(b.drops.iter().any(|d|matches!(d.item,DropItem::Slot(e) if e==dropped)));
            }
            let keep=matches!(tick,40|64|120|160|240|380);
            if !movie && !keep {continue;}
            let v=MapView{offset:pos-c,rotation:0.,zoom:1.};
            draw_match(&mut camera,z,c,&hero,&gear,&mut fog,&g,&weapons,false,(None,Vec2::ZERO),v,settings.language,(false,&settings.keybinds),&Default::default(),(false,1.),&mut cache,Default::default());
            set_default_camera();next_frame().await;
            let img=rt.texture.get_texture_data();
            if keep {img.export_png(&format!("{out}/{tick}.png"));}
            if movie {frames.write_all(&img.bytes).unwrap();}
        }
        return;
    }
    if review_crew {
        use std::io::Write;
        use net::protocol::{MatchInit, WorldSnapshot};
        let source = std::env::var("LANTERN_SQUAD_REPLAY").unwrap();
        let (init, snapshots): (MatchInit, Vec<(WorldSnapshot, Option<[f32; 2]>)>) =
            bincode::deserialize(&std::fs::read(source).unwrap()).unwrap();
        let mut frames = std::io::BufWriter::new(std::fs::File::create(format!("{out}/frames.rgba")).unwrap());
        settings.language = if out.contains("english") {
            localization::Language::English
        } else {
            localization::Language::SimplifiedChinese
        };
        let b = g.battle.as_mut().unwrap();
        b.begin_airlift();
        for m in &init.slots {
            b.rules.teams[m.slot as usize] = m.team;
            b.set_slot_name(m.slot as usize, Some(m.name.clone()));
        }
        let sites = init.survival_geometry.unwrap();
        b.survival.as_mut().unwrap().rich = [sites[0].into(), sites[1].into()];
        for frame in 0..267 {
            let time = frame as f32 / 15.;
            let (snap, pin) = snapshots.iter().min_by_key(|(s, _)| ((s.time - time).abs() * 10000.) as u32).unwrap();
            let keep = matches!(frame, 20|72|106|118|133|169|180|195|217|245);
            if !movie && !keep { continue; }
            let b = g.battle.as_mut().unwrap();
            let round = b.survival.as_mut().unwrap();
            round.flight = snap.transport.clone();
            round.boats.clone_from(&snap.boats);
            b.marks.fill(None);
            b.marks[0] = pin.map(Vec2::from_array);
            for &(i, p) in &snap.waypoints {
                b.marks[i as usize] = Some(Vec2::from_array(p));
            }
            for f in &snap.fighters {
                let actor = b.fighters[f.slot as usize].as_mut().unwrap();
                actor.pos = vec2(f.x, f.y);
                actor.hp = f.hp;
            }
            b.time = snap.time;
            g.time = snap.time;
            let pos = b.fighters[0].as_ref().unwrap().pos;
            g.player.pos = pos;
            let full = (14..=137).contains(&frame) || (185..=224).contains(&frame);
            let v = MapView {offset: pos-c, rotation:0., zoom:1.};
            draw_match(&mut camera,z,c,&hero,&gear,&mut fog,&g,&weapons,false,(None,Vec2::ZERO),v,settings.language,(full,&settings.keybinds),&Default::default(),(false,1.),&mut cache,Default::default());
            set_default_camera();
            next_frame().await;
            let img=rt.texture.get_texture_data();
            if keep {img.export_png(&format!("{out}/{frame}.png"));}
            if movie {frames.write_all(&img.bytes).unwrap();}
        }
        return;
    }
    if out.contains("airlift") {
        use std::io::Write;
        let mut log=std::fs::File::create(format!("{out}/positions.csv")).unwrap();
        let mut frames=std::io::BufWriter::new(std::fs::File::create(format!("{out}/frames.rgba")).unwrap());
        settings.language=localization::Language::SimplifiedChinese;
        let b=g.battle.as_mut().unwrap();
        b.begin_airlift();
        let route=b.flight().unwrap();
        let start=route.plane();
        let end=Vec2::from_array(route.to);
        let dir=route.axis();
        let release=std::env::var("DROP_TICK").ok().and_then(|s|s.parse().ok()).unwrap_or(540);
        let release = if direct {1328} else if transfer {pier::RELEASE} else if supply {
            match ruin {Ruin::Archipelago=>228,Ruin::Frost=>333,_=>613}
        } else if inlet {
            // Recorded early bank correction, seed 13, navigation replay.
            let mark = center(ivec2(317,186));
            let off = (mark-start).perp_dot(dir);
            let lead = ((33. * TILE).powi(2)-off*off).max(0.).sqrt();
            (((mark-start).dot(dir)-lead)/start.distance(end)*1680.).round() as i32
        } else {release};
        let exit=start.lerp(end,release as f32/1680.);
        let door=if supply {
            match ruin {Ruin::Archipelago=>ivec2(314,191),Ruin::Frost=>ivec2(248,308),_=>ivec2(55,170)}
        } else { b.board.house_doors().iter().copied().filter(|t|{
            [IVec2::X,-IVec2::X,IVec2::Y,-IVec2::Y].iter().any(|&u| {
                let q=*t+u;
                !b.board.blocked(center(q),10.) && !b.board.water(center(q)) && b.board.material(q.x,q.y)!=b'i'
            })
        }).min_by_key(|&t|center(t).distance_squared(exit) as i32).unwrap() };
        let side=if supply {
            match ruin {Ruin::Archipelago=>IVec2::Y,Ruin::Frost=>-IVec2::X,_=>-IVec2::Y}
        } else { [IVec2::X,-IVec2::X,IVec2::Y,-IVec2::Y].into_iter().find(|&u|{
            let q=door+u;
            !b.board.blocked(center(q),10.) && !b.board.water(center(q)) && b.board.material(q.x,q.y)!=b'i'
        }).unwrap() };
        let target=if direct {center(ivec2(92,93))} else if transfer {pier::landing()}else if supply && ruin==Ruin::Archipelago {center(ivec2(311,192))} else if inlet {center(ivec2(317,186))} else {center(door+side)};
        writeln!(log,"exit {release} {exit:?}").unwrap();
        let loot=b.drops.iter().min_by_key(|d|d.pos.distance_squared(center(door-side)) as i32).unwrap().pos;
        let glide=out.contains("glide");
        let race=glide||out.contains("dive");
        let mark=if race {exit+dir.perp()*2900.} else {target};
        if !supply && !direct {b.marks[0]=Some(mark);}
        writeln!(log,"from {start:?} to {end:?} door {door:?} landing {target:?} loot {loot:?}").unwrap();
        let mut landed=None;
        let mut found=None;
        let mut entered=false;
        let mut crossed=false;
        let (steps,gun,ammo)=if supply {supply_walk(b,door-side)}else{(vec![],0,0)};
        let mut leg=0;
        if supply {writeln!(log,"gun {gun}, rounds {ammo}, route {steps:?}").unwrap();}
        let mut journey=transfer.then(||pier::Journey::new(target));
        let port=atlas::FIELD.point()+survival::fleet::at(survival::fleet::chart().gangways[0])*(atlas::FIELD.w/b.board.size());
        for tick in 0..if transfer {5700}else{5000} {
            if direct && tick==128 {
                assert_eq!(atlas::review_flight_pin(g.battle.as_mut().unwrap(),port),target);
            }
            if supply && tick==128 {
                let pointer=vec2(392.,if ruin==Ruin::Archipelago {188.}else{218.});
                assert_eq!(atlas::review_flight_pin(g.battle.as_mut().unwrap(),pointer),target);
            }
            let b=g.battle.as_ref().unwrap();
            let a=b.flight().and_then(|r|r.rider(0)).copied();
            let pos=g.player.pos;
            let mut control=game::Controls::default();
            if let Some(a)=a {
                control.jump=tick==release || (glide && tick==release+42);
                control.movement=if race {dir.perp()} else {(target-a.pos()-Vec2::from_array(a.velocity)*0.10).clamp_length_max(52.)/52.};
                control.run=if transfer {true} else if supply {ruin==Ruin::Archipelago} else {inlet || if race {!glide} else {a.pos().distance(target)<380.}};
            } else {
                let touch=*landed.get_or_insert(tick);
                if inlet && tick>=touch+90 {break;}
                if race && tick>=touch+45 {break;}
                if let Some(j)=journey.as_mut() {
                    if j.arrived {break;}
                    control=j.walk(b,pos,tick-touch);
                } else if !race && !inlet {
                    entered|=pos.distance(center(door-side))<7.;
                    crossed|=pos.distance(center(door+side))<5.;
                    if supply && entered && leg+2<steps.len() && pos.distance(steps[leg])<4. {leg+=1;}
                    let took=|id|!b.drops.iter().any(|d|d.id==id);
                    if supply && took(gun){leg=steps.len()-1;}
                    let dest=if supply && entered {steps[leg]} else if entered {loot} else if supply&&!crossed {center(door+side)} else {center(door-side)};
                    control.movement=(dest-pos).clamp_length_max(10.)/10.;
                    control.aim_at=Some(game::AimTarget::Direction((dest-pos).normalize_or_zero()));
                    control.pick_up=tick%15==0 && ((!entered&&b.board.wall(door))||entered);
                    if supply {
                        control.pick_up=tick%12==0 && if entered { !took(ammo)&&pos.distance(dest)<4. && leg+2>=steps.len() } else {b.board.wall(door)};
                        if took(gun)&&took(ammo) {
                            if found.is_none(){writeln!(log,"picked up {:?} with ammunition at {tick}",g.player.weapon).unwrap();}
                            found.get_or_insert(tick);
                            control.reload=tick%24==0;
                        }
                        if found.is_some_and(|u|tick>u+260) || tick>touch+1020 {break;}
                    } else {
                        if g.player.loadout.active_weapon().is_some()||!g.player.inventory.items.is_empty(){found.get_or_insert(tick);}
                        if found.is_some_and(|u|tick>u+80) || tick>touch+440 {break;}
                    }
                }
            }
            g.update_step(1./60.,control,false,true);
            if tick%4!=0 {continue;}
            let pos=g.player.pos;
            let air=g.battle.as_ref().unwrap().flight().and_then(|r|r.rider(0));
            writeln!(log,"{tick},{:.2},{:.2},{:.1},{:?},{:?}",pos.x/32.,pos.y/32.,air.map_or(0.,|a|a.altitude),air.map(|a|a.phase),found).unwrap();
            let full=if direct {(60..=320).contains(&tick)||(1080..=1220).contains(&tick)||landed.is_some_and(|u|tick-u<105)}else if transfer {(60..=210).contains(&tick)||landed.is_some_and(|u|tick-u<105)} else if supply {(48..=196).contains(&tick)}else{(112..=260).contains(&tick)};
            let keep=air.is_some_and(|a|a.altitude<8.)||matches!(tick,60|160|260|360|540|640|740|820|880|920|960|1000|1080|1160|1200|1440|1600|1800|2200|2500)||landed.is_some_and(|u|tick-u<120&&tick%28==0);
            if out.contains("check-only")||(!movie&&!keep) {continue;}
            let v=MapView{offset:pos-c,rotation:0.,zoom:1.};
            draw_match(&mut camera,z,c,&hero,&gear,&mut fog,&g,&weapons,false,(None,if direct && (60..=132).contains(&tick) {port} else if direct && (220..=320).contains(&tick) {atlas::FIELD.point()+survival::fleet::at(survival::fleet::chart().gangways[17])*(atlas::FIELD.w/(384.*TILE))} else {Vec2::ZERO}),v,settings.language,(full,&settings.keybinds),&Default::default(),(false,1.),&mut cache,Default::default());
            set_default_camera();next_frame().await;
            let img=rt.texture.get_texture_data();
            if keep {img.export_png(&format!("{out}/{tick}.png"));}
            if movie {frames.write_all(&img.bytes).unwrap();}
        }
        writeln!(log,"touch {landed:?}, item {found:?}").unwrap();
        assert!(landed.is_some());
        if let Some(j)=journey {assert!(j.arrived,"missed ship or shore");}
        if supply {
            let rounds=match g.player.weapon {
                Some(weapon::WeaponKind::Shotgun)=>g.player.shotgun.rounds,
                Some(weapon::WeaponKind::Crossbow)=>g.player.crossbow.ammo_in_rail(),
                _=>g.player.carbine.rounds(),
            };
            writeln!(log,"rounds {rounds}").unwrap();
            assert!(found.is_some() && entered && g.player.weapon.is_some() && rounds>0,"supply run missed the entrance, gun, ammo or reload");
        }
        return;
    }
    if movie {
        use std::io::Write;
        let mut log = std::fs::File::create(format!("{out}/positions.csv")).unwrap();
        let mut frames =
            std::io::BufWriter::new(std::fs::File::create(format!("{out}/frames.rgba")).unwrap());
        let ice = ruin == Ruin::Frost;
        let ferry = out.contains("ferry") || cargo;
        let swim = out.contains("splash");
        let mut jumped_off=false;
        let mut track = std::fs::File::create(format!("{out}/combat.csv")).unwrap();
        writeln!(track,"step,aboard,lift,dive,interact,shot,hp,cover").unwrap();
        let b = g.battle.as_mut().unwrap();
        b.set_human_spawn_choice(SpawnChoice::Point(0));
        b.request_human_respawn();
        b.prep_timer = 0.001;
        for i in 1..crew {
            b.set_slot_skin(i, hero::HeroSkin::ALL[i % hero::HeroSkin::ALL.len()]);
        }
        g.update(1. / 60., Default::default());
        let start = if ice {
            if out.contains("slalom") {
                ivec2(155, 293)
            } else if out.contains("ski") {
                ivec2(169, 305)
            } else if out.contains("ore") {
                ivec2(264, 57)
            } else {
                ivec2(183, 186)
            }
        } else if cargo {
            ivec2(173,71)
        } else if ferry {
            ivec2(93, 90)
        } else {
            ivec2(79, 71)
        };
        g.player.pos = center(start);
        g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = g.player.pos;
        g.dev_overlay.disable_player_fog = true;
        if ferry {
            g.player.loadout = grenade::Loadout::single_weapon(weapon::WeaponKind::Carbine);
            g.player.equip_fresh(weapon::WeaponKind::Carbine);
            let b = g.battle.as_mut().unwrap();
            b.sync_human_loadout(g.player.loadout);
            let deck = b.survival.as_ref().unwrap().boats[ship].deck();
            for (j, (x, y)) in (if cargo { [(-98.,-5.), (-58.,-52.), (7.,48.),(99., 14.),(-90.,51.)] } else { [
                (-92., -14.),
                (-48., -35.),
                (6., -34.),
                (86., 10.),
                (-78., -5.),
            ] })
            .into_iter()
            .enumerate()
            {
                let f = b.fighters[j + 1].as_mut().unwrap();
                f.pos = deck.world(vec2(x, y));
                f.previous = f.pos;
            }
        }
        for tick in 0..if swim {
            410
        } else if ferry {
            if cargo { 1920 } else { 1500 }
        } else if ice {
            300
        } else {
            420
        } {
            let b = g.battle.as_ref().unwrap();
            let leave = !ice && !ferry && tick == 360;
            let mut aim = None;
            let movement = if ice && out.contains("slalom") {
                Vec2::ONE.normalize()
            } else if ice && (out.contains("ski") || out.contains("ore")) {
                Vec2::Y
            } else if ice {
                match tick {
                    0..=85 => Vec2::X,
                    86..=140 => Vec2::Y,
                    141..=175 => Vec2::ZERO,
                    176..=255 => -Vec2::X,
                    _ => Vec2::ZERO,
                }
            } else if ferry {
                let v = &b.survival.as_ref().unwrap().boats[ship];
                let d = v.deck();
                let target = if swim {
                    if tick < 108 {
                        d.world(vec2(0., 51.))
                    } else if tick < 210 {
                        d.world(vec2(118., 51.))
                    } else if tick < 310 {
                        d.world(vec2(240., 51.))
                    } else {
                        d.world(vec2(60., 51.))
                    }
                } else if cargo {
                    match tick {
                        0..=32 => center(start),
                        33..=270 => d.world(vec2(0., -54.)),
                        271..=580 => d.world(vec2(-42., -53.)),
                        581..=720 => d.world(vec2(-42., -3.)),
                        721..=880 => d.world(vec2(-17., 20.)),
                        881..=995 => d.world(vec2(-37., -1.)),
                        996..=1140 => d.world(vec2(-45., -52.)),
                        1141..=1660 => d.world(vec2(0., -54.)),
                        1661..=1830 => v.pier(),
                        _ => center(ivec2(170,133)),
                    }
                } else {
                    match tick {
                        0..=32 => center(start),
                        33..=275 => d.world(vec2(0., 35.)),
                        276..=475 => d.world(vec2(-46., 36.)),
                        476..=685 => d.world(vec2(39., 36.)),
                        686..=903 => d.world(vec2(38., -35.)),
                        904..=1240 => d.world(vec2(7., -38.)),
                        1241..=1415 => v.pier(),
                        _ => center(ivec2(157, 73)),
                    }
                };
                let dir = target - g.player.pos;
                let enemy = b.fighters[3].as_ref().unwrap().pos;
                aim = Some(game::AimTarget::Direction(if (520..870).contains(&tick) {
                    (enemy - g.player.pos).normalize_or_zero()
                } else if dir.length() > 2. {
                    dir.normalize()
                } else {
                    d.axis()
                }));
                if dir.length() > 1.4 {
                    dir.normalize()
                } else {
                    Vec2::ZERO
                }
            } else {
                match tick {
                    0..=32 => Vec2::ZERO,
                    33..=104 => Vec2::X,
                    105..=159 => Vec2::Y,
                    160..=320 => -Vec2::X,
                    _ => Vec2::ZERO,
                }
            };
            if ferry {
                let b = g.battle.as_mut().unwrap();
                let deck = b.survival.as_ref().unwrap().boats[ship].deck();
                for (i, (x, y)) in (if cargo { [(-98.,-5.), (-58.,-52.), (7.,48.),(99., 14.),(-90.,51.)] } else { [
                    (-87., -20.),
                    (-47., -34.),
                    (5., -32.),
                    (87., 12.),
                    (-43., 5.),
                ] })
                .into_iter()
                .enumerate()
                {
                    let f = b.fighters[i + 1].as_mut().unwrap();
                    let phase = (tick as f32 * 0.018 + i as f32).sin();
                    let dest = deck.world(vec2(
                        x + if i == 2 { phase * 19. } else { phase * 6. },
                        y + if i == 3 { phase * 19. } else { phase * 3. },
                    ));
                    f.pos = b
                        .board
                        .move_body(f.pos, (dest - f.pos).clamp_length_max(1.2));
                    f.facing = (g.player.pos - f.pos).normalize_or_zero();
                }
            }
            let controls = game::Controls {
                movement,
                aim_at: aim,
                attack: ferry && matches!(tick, 540 | 580 | 640 | 780 | 810 | 840),
                attack_pressed: ferry && matches!(tick, 540 | 580 | 640 | 780 | 810 | 840),
                jump: ferry && (tick == 500 || swim && tick == 263),
                dive: swim && tick > 302,
                pick_up: (!ice && !ferry && tick == 24) || leave || (swim && matches!(tick,348|375|389)),
                ..Default::default()
            };
            g.update_step(1. / 60., controls, false, false);
            if !ferry && tick == 24 && crew > 1 {
                let b = g.battle.as_mut().unwrap();
                let p = b.vessel(0).unwrap().pos();
                for i in 1..crew {
                    b.fighters[i].as_mut().unwrap().pos = center(start);
                    b.toggle_boat(i).unwrap();
                    assert_eq!(b.vessel(i).unwrap().pos(), p);
                }
            }
            if ferry {
                let b=g.battle.as_ref().unwrap();
                let aboard=b.aboard(g.player.pos);
                let foe=b.fighters[3].as_ref().unwrap();
                let cover=!editor::fog::has_line_of_sight(&b.board,g.player.pos,foe.pos,false);
                writeln!(track,"{tick},{aboard},{},{},{},{},{},{cover}",g.player.height,g.player.diving,controls.pick_up,controls.attack,foe.hp).unwrap();
                if swim && !aboard && g.player.height>0. && b.board.water(g.player.pos) {jumped_off=true;}
                if jumped_off {assert!(!aboard);}
            }
            if swim && tick == 409 {
                assert!(jumped_off);
                assert!(!g.battle.as_ref().unwrap().aboard(g.player.pos) && g.player.diving);
            }
            if ferry && !swim && tick>=if cargo {1650} else {1230} {let b=g.battle.as_ref().unwrap();assert!(b.aboard(g.player.pos)||!b.board.water(g.player.pos),"stepped off ramp at {tick}");}
            if ferry && tick == if cargo {1919} else {1499} {
                let b = g.battle.as_ref().unwrap();
                assert!(
                    !b.aboard(g.player.pos) && !b.board.water(g.player.pos),
                    "lost landing {:?}",
                    g.player.pos
                );
                assert!(b.fighters[3].as_ref().unwrap().hp < editor::combat::max_hp());
            }
            if out.contains("check-only") || tick % 4 != 0 {
                continue;
            }
            let pos = g.player.pos;
            let b = g.battle.as_ref().unwrap();
            writeln!(
                log,
                "{tick},{},{},{},{},{}",
                pos.x / 32.,
                pos.y / 32.,
                b.aboard(pos),
                b.board.water(pos),
                b.board.ice(cell(pos))
            )
            .unwrap();
            set_camera(&camera);
            clear_background(BLACK);
            let v = MapView {
                offset: pos - c,
                rotation: 0.,
                zoom: 1.,
            };
            settings.language = localization::Language::SimplifiedChinese;
            draw_match(
                &mut camera,
                z,
                c,
                &hero,
                &gear,
                &mut fog,
                &g,
                &weapons,
                false,
                (if out.contains("cursor") {
                    aim.and_then(|a| match a {
                        game::AimTarget::Direction(dir) => Some(v.screen_at(g.player.render_grip_origin()+dir*97.)),
                        _ => None,
                    })
                } else { None }, Vec2::ZERO),
                v,
                settings.language,
                (false, &settings.keybinds),
                &Default::default(),
                (false, 1.),
                &mut cache,
                Default::default(),
            );

            set_default_camera();
            next_frame().await;
            if matches!(
                tick,
                28 | 88
                    | 116
                    | 128
                    | 156
                    | 172
                    | 184
                    | 236 | 268 | 276 | 280 | 292 | 348 | 388
                    | 300
                    | 364
                    | 720
                    | 744
                    | 768
                    | 792
                    | 816
                    | 840
                    | 864
                    | 888
                    | 916
                    | 540
                    | 580
                    | 640
                    | 780
                    | 960
                    | 1060
                    | 1176
                    | 1260
                    | 1312
                    | 1376
                    | 1420
                    | 1488
            ) {
                rt.texture
                    .get_texture_data()
                    .export_png(&format!("{out}/{tick}.png"));
            }
            frames
                .write_all(&rt.texture.get_texture_data().bytes)
                .unwrap();
        }
        return;
    }
    let mut menu = MenuSystem::new();
    settings.language = localization::Language::SimplifiedChinese;
    let mut audio = audio::GameAudio::load().await;
    let mut shots = vec![
        "village",
        "near",
        "wide",
        "map",
        "interior",
        "landmark",
        "footprint",
        "hall",
    ];
    if ruin == Ruin::Archipelago {
        shots.extend([
            "solo-valley",
            "solo-islands",
            "solo-frost",
            "room-valley",
            "room-islands",
            "room-frost",
            "headland",
            "cargo",
            "liner",
            "liner-normal",
            "cargo-normal",
            "cargo-beam",
            "liner-running",
            "cargo-running",
            "liner-cutaway",
            "ferry",
            "launch",
            "landing",
        ]);
    }
    if ruin == Ruin::Delta {
        shots.extend(["paddy", "farms"]);
    }
    if ruin == Ruin::Frost {
        shots.extend([
            "logging",
            "piste",
            "ore",
            "creek",
            "village-center",
            "ice-camp",
        ]);
    }
    let towns: Vec<_> = (1..=10).map(|n| format!("town-{n:02}")).collect();
    shots.extend(towns.iter().map(String::as_str));
    let stations: Vec<_> = (0..16).step_by(2).chain((1..16).step_by(2))
        .map(|n|format!("berth-{:02}",n+1)).collect();
    if out.contains("berths") || out.contains("timetable") {
        shots=stations.iter().map(String::as_str).collect();
        let b=g.battle.as_mut().unwrap();
        b.set_human_spawn_choice(SpawnChoice::Point(0));
        b.request_human_respawn();
        g.update(1./60.,Default::default());
    }
    if out.contains("timetable") {
        shots=vec!["pin-local-bank","pin-far-bank","west-bank","across","south-bank","east-bank","wrong-bank","nearest","outbound","inbound","close","pinned","zoomed","approach","aboard","english"];
    }
    for name in shots {
        let vessel=name.starts_with("cargo")||name.starts_with("liner");
        let station=name.strip_prefix("berth-").and_then(|s| s.parse::<usize>().ok()).map(|n|n-1);
        set_camera(&camera);
        clear_background(color_u8!(14, 23, 31, 255));
        if name.starts_with("room") {
            online::review(
                if name == "room-frost" {
                    "frost"
                } else if name == "room-islands" {
                    "islands"
                } else if name == "room-rules" {
                    "islands-rules"
                } else {
                    "room"
                },
                &p,
                &hero,
                &mut audio,
                2.,
                settings.language,
            );
        } else if name.starts_with("solo") {
            menu.landscape = match name {
                "solo-frost" => 2,
                "solo-islands" => 1,
                _ => 0,
            };
            menu::backdrop::stage(&mut menu, &hero, &weapons, 1., 2.);
            menu.draw_and_update(
                FrameMenuContext {
                    dt: 1.,
                    pointer: Vec2::ZERO,
                    esc_allowed: false,
                    weapons: &weapons,
                    gear: &gear,
                    tuning: &p.tuning,
                    profiles: &p.weapons,
                    stats: Default::default(),
                },
                &mut settings,
            );
        } else {
            let town = name
                .strip_prefix("town-")
                .and_then(|s| s.parse::<usize>().ok());
            let at = if let Some(i) = town {
                let board = &g.battle.as_ref().unwrap().board;
                let (x, y, _) = board.survey().unwrap().towns()[i - 1];
                let target = ivec2(x, y);
                (-8..=8)
                    .flat_map(|u| (-8..=8).map(move |v| target + ivec2(u, v)))
                    .filter(|p| !board.wall(*p) && !board.water(center(*p)))
                    .min_by_key(|p| (*p - target).length_squared())
                    .unwrap()
            } else {
                match (ruin, name) {
                    (Ruin::Delta, "footprint" | "hall") => ivec2(164, 171),
                    (Ruin::Frost, "footprint" | "hall") => ivec2(150, 31),
                    (_, "footprint" | "hall") => ivec2(173, 162),
                    (Ruin::Delta, "interior") => ivec2(164, 171),
                    (Ruin::Delta, "landmark") => ivec2(204, 354),
                    (Ruin::Delta, "paddy") => ivec2(127, 39),
                    (Ruin::Delta, "farms") => ivec2(52, 46),
                    (Ruin::Delta, _) => ivec2(157, 175),
                    (Ruin::Frost, "logging") => ivec2(62, 62),
                    (Ruin::Frost, "piste") => ivec2(169, 305),
                    (Ruin::Frost, "ore") => ivec2(264, 57),
                    (Ruin::Frost, "creek") => ivec2(181, 185),
                    (Ruin::Frost, "village-center") => ivec2(189, 196),
                    (Ruin::Frost, "ice-camp") => ivec2(103, 326),
                    (Ruin::Frost, "interior") => ivec2(51, 39),
                    (Ruin::Frost, "landmark") => ivec2(145, 42),
                    (Ruin::Frost, _) => ivec2(181, 184),
                    (_, "west-bank") => ivec2(40,118),
                    (_, "across") => ivec2(67,193),
                    (_, "south-bank") => ivec2(105,311),
                    (_, "east-bank") => ivec2(324,197),
                    (_, "wrong-bank"|"pin-local-bank"|"pin-far-bank") => ivec2(136,93),
                    (_, "interior") => ivec2(172, 174),
                    (_, "landmark") => ivec2(264, 183),
                    (_, "ferry") => ivec2(93, 90),
                    (_, "headland") => ivec2(169, 233),
                    (_, "liner") => ivec2(93, 84),
                    (_, "cargo") => ivec2(94, 153),
                    (_, "launch") => ivec2(79, 71),
                    (_, "landing") => ivec2(78, 74),
                    _ => ivec2(184, 112),
                }
            };
            let zoom = match name {
                "near" => 1.6,
                "footprint" => 0.46,
                "wide" => 0.5,
                _ if station.is_some() => 0.48,
                _ if town.is_some() => 0.46,
                "ferry" => 0.51,
                "headland" => 0.32,
                "farms" => 0.4,
                "paddy" => 0.8,
                "liner" | "cargo" => 0.76,
                "liner-running" | "cargo-running" => 0.54,
                "cargo-beam" => 0.8,
                "launch" => 1.35,
                "ore" | "logging" | "piste" | "village-center" => 0.61,
                _ => 1.,
            };
            if name == "village" {
                let b = g.battle.as_mut().unwrap();
                b.set_human_spawn_choice(SpawnChoice::Point(0));
                b.request_human_respawn();
                g.update(1. / 60., Default::default());
            }
            let b = g.battle.as_mut().unwrap();
            let pos = if matches!(name,"aboard"|"approach") {
                if name=="approach" {for _ in 322..975 { b.step_fleet(1./60.); }}
                b.survival.as_ref().unwrap().boats[0].deck().world(vec2(-44.,55.))
            } else if let Some(n)=station {
                let id=if n<8 {n/2} else {4+(n-8)/2};
                let mut shot=None;
                for _ in 0..=14401 {
                    let v=&b.survival.as_ref().unwrap().boats[id];
                    if v.ramp()==1. && if n<8 {v.leg as usize == n} else {usize::from(v.back)==n%2} {
                        shot=Some(v.gate());
                        break;
                    }
                    b.step_fleet(1./60.);
                }
                shot.expect("missed berth")
            } else if vessel {
                if name=="liner-running" {
                    for _ in 0..810 { b.step_fleet(1./60.); }
                } else if name=="cargo-running" {
                    for _ in 0..480 { b.step_fleet(1./60.); }
                } else {
                    b.step_fleet(0.);
                }
                b.survival.as_ref().unwrap().boats[if name.starts_with("liner") { 0 } else if matches!(name,"cargo-running"|"cargo-beam") {4} else {5}]
                    .deck()
                    .world(if name=="liner-cutaway" {vec2(125.,-40.)}else{vec2(0.,53.)})
            } else if b.board.blocked(center(at), 5.) {
                center(
                    (-4..=4)
                        .flat_map(|x| (-4..=4).map(move |y| at + ivec2(x, y)))
                        .filter(|p| !b.board.blocked(center(*p), 5.))
                        .min_by_key(|p| (*p - at).length_squared())
                        .unwrap(),
                )
            } else {
                center(at)
            };
            assert!(!b.board.blocked(pos, 5.), "blocked review pose {at:?}");
            if station.is_some() || vessel{assert!(b.aboard(pos));}
            g.player.pos = pos;
            b.fighters[0].as_mut().unwrap().pos = pos;
            b.time = if name=="approach" {975./60.}else{96.};
            if name == "launch" {
                if b.vessel(0).is_some() {
                    b.toggle_boat(0);
                }
                b.fighters[0].as_mut().unwrap().pos = pos;
                g.player.pos = b.toggle_boat(0).unwrap();
            } else if b.vessel(0).is_some() {
                b.toggle_boat(0);
                b.fighters[0].as_mut().unwrap().pos = pos;
            }
            g.dev_overlay.disable_player_fog = true;
            let v = MapView {
                offset: pos - c,
                rotation: 0.,
                zoom,
            };
            let mut pointer=Vec2::ZERO;
            let timetable=out.contains("timetable") && name!="approach";
            if timetable {
                use survival::fleet::{at,chart};
                b.time=match name {"close"|"pinned"|"zoomed"=>322./60.,"aboard"|"english"=>975./60.,_=>0.};
                let i = match name {"pin-far-bank"=>2,"pin-local-bank"=>22,"outbound"=>16, "inbound"=>17, "zoomed"|"english"=>22, _=>0};
                let p = at(chart().gangways[i]);
                if name=="close" {for _ in 0..322 { b.step_fleet(1./60.); }}
                b.marks[0]=(name=="pinned"||name.starts_with("pin-")).then_some(p);
                let shore=name.ends_with("-bank")||name=="across";
                atlas::focus(if shore { pos } else {p}/b.board.size(),if name=="zoomed"{6.}else if shore{1.7}else{1.});
                let m=atlas::bounds(atlas::FIELD);
                if !shore && !matches!(name,"nearest"|"pinned"|"aboard"){pointer=m.point()+p*m.w/b.board.size();}
                if name=="english"{settings.language=localization::Language::English;}
            }
            draw_match(
                &mut camera,
                z,
                c,
                &hero,
                &gear,
                &mut fog,
                &g,
                &weapons,
                false,
                (None, pointer),
                v,
                settings.language,
                (name == "map" || timetable, &settings.keybinds),
                &Default::default(),
                (false, 1.),
                &mut cache,
                Default::default(),
            );
        }
        set_default_camera();
        next_frame().await;
        rt.texture
            .get_texture_data()
            .export_png(&format!("{out}/{name}.png"));
    }
}
