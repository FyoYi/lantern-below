//! Offline QA playback. Feed actual receiver snapshots and reliable events
//! through the regular online client, without opening a socket or sending input.
use super::*;
use std::io::Write;

pub async fn broadside(
    file: &std::path::Path,
    output: &str,
    canvas: &mut Camera2D,
    hero: &HeroArt,
    gear: &GearSprites,
    weapons: &WeaponSprites,
    fog: &mut crate::view::FogRenderer,
    settings: &AppSettings,
) {
    let (init, frames): (
        MatchInit,
        Vec<(WorldSnapshot, Vec<crate::net::protocol::NetEvent>)>,
    ) = bincode::deserialize(&std::fs::read(file).unwrap()).unwrap();
    let profile = crate::profile::Profile::legacy();
    let slot = init.local_slot;
    let mut controller = OnlineController::new(HeroSkin::Default);
    controller.match_state = Some(OnlineMatchState::from_init(
        init,
        profile.tuning,
        profile.targets,
        &profile.weapons,
    ));
    let mut audio = GameAudio::load().await;
    audio.apply_settings(0, 0, true);
    let mut pixels =
        std::io::BufWriter::new(std::fs::File::create(format!("{output}/frames.rgba")).unwrap());
    let mut report =
        std::io::BufWriter::new(std::fs::File::create(format!("{output}/frames.csv")).unwrap());
    writeln!(
        report,
        "time,tick,x,y,hp,ammo,shots,on_deck,client_x,client_y,aim_x,aim_y,render_x,render_y"
    )
    .unwrap();
    let zoom = canvas.zoom;
    let center = canvas.target;
    let mut cursor = 0;
    // Round up to an encoded frame. Truncating to the prior simulation
    // tick could omit a final pickup acknowledgement on the receiving seat.
    let last = (frames.last().unwrap().0.time * 30.).ceil() as usize * 2;
    for frame in 0..=last {
        let time = frame as f32 / 60.;
        let ms = controller.match_state.as_mut().unwrap();
        while cursor < frames.len() && (cursor == 0 || frames[cursor].0.time <= time + 0.0001) {
            let (s, e) = &frames[cursor];
            ms.apply_snapshot(s.clone(), e.clone(), &mut audio, s.time);
            cursor += 1;
        }
        let s = &frames[cursor - 1].0;
        let f = s.fighters.iter().find(|f| f.slot == slot).unwrap();
        // Snapshots carry aim direction but not the user's cursor distance.
        // The hidden desktop never has keyboard focus. Use the actual direction
        // received from the server, leaving live input and focus checks alone.
        ms.aim_dir = vec2(f.aim_x, f.aim_y).normalize_or_zero();
        let pointer = center + ms.aim_dir * 96.;
        controller.update_and_draw_match(
            pointer,
            1. / 60.,
            time,
            settings,
            hero,
            weapons,
            gear,
            fog,
            &mut audio,
            canvas,
            zoom,
            center,
        );
        let ms = controller.match_state.as_ref().unwrap();
        let p = &ms.game.player;
        writeln!(
            report,
            "{time},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            s.tick,
            f.x,
            f.y,
            f.hp,
            s.local_ammo,
            s.local_shots,
            p.on_deck,
            p.pos.x,
            p.pos.y,
            f.aim_x,
            f.aim_y,
            p.aim.x,
            p.aim.y
        )
        .unwrap();
        set_default_camera();
        next_frame().await;
        if frame % 2 != 0 {
            continue;
        }
        let img = canvas
            .render_target
            .as_ref()
            .unwrap()
            .texture
            .get_texture_data();
        pixels.write_all(&img.bytes).unwrap();
    }
}
