//! Only the local parachute is predicted. Touchdown, avoidance of other
//! riders and ground interaction remain authority decisions.
use crate::editor::{
    board::Board,
    combat::survival::airlift::{DURATION, Flight, Stick},
};
use std::collections::VecDeque;
#[derive(Default)]
pub(super) struct Prediction {
    history: VecDeque<(u32, f32, Stick)>,
    elapsed: f32,
}
fn advance(f: &mut Flight, slot: usize, b: &Board, mut dt: f32, mut stick: Stick) {
    while dt > 0.000001 {
        let step = dt.min(1. / 60.);
        dt -= step;
        f.clock += step;
        let plane = f.plane();
        for a in &mut f.crew {
            if a.slot as usize == slot {
                a.advance(step, plane, f.clock >= DURATION, stick, b, &[]);
            }
        }
        stick.jump = false;
    }
}
impl Prediction {
    pub fn snapshot(&mut self, route: &mut Option<Flight>, slot: usize, b: &Board, ack: u32) {
        self.elapsed = 0.;
        let Some(f) = route.as_mut().filter(|f| f.rider(slot).is_some()) else {
            self.history.clear();
            return;
        };
        self.history.retain(|&(seq, _, _)| seq > ack);
        for &(_, dt, input) in &self.history {
            advance(f, slot, b, dt, input);
        }
    }
    pub fn frame(
        &mut self,
        f: &mut Flight,
        slot: usize,
        b: &Board,
        seq: u32,
        dt: f32,
        input: Stick,
    ) {
        let span = dt.min((0.15 - self.elapsed).max(0.));
        if span <= 0. {
            return;
        }
        self.elapsed += span;
        self.history.push_back((seq, span, input));
        while self.history.len() > 72 || self.history.iter().map(|e| e.1).sum::<f32>() > 0.25 {
            self.history.pop_front();
        }
        advance(f, slot, b, span, input);
    }
}
#[test]
fn airlift_prediction_delayed_and_repeated_frames() {
    use crate::editor::{combat::survival::airlift::Phase, ruins::Ruin};
    use macroquad::prelude::Vec2;
    let b = Ruin::Archipelago.board();
    let mut auth = Flight::new(&b, 379);
    auth.board(0);
    let mut pred = Prediction::default();
    let dt = 1. / 60.;
    let mut shown = Some(auth.clone());
    let mut queue = VecDeque::new();
    for seq in 1..=300 {
        let u = Stick {
            jump: seq == 28 || seq == 122,
            axis: if seq < 150 { Vec2::new(0.0, -1.0) } else { Vec2::new(1.0, -1.0) },
            aim: Some(if seq < 150 { Vec2::Y } else { -Vec2::X }),
            dive: seq > 185,
        };
        let old = auth.clone();
        advance(&mut auth, 0, &b, dt, u);
        queue.push_back((seq - 1, old));
        if queue.len() > 5 {
            let (ack, net) = queue.pop_front().unwrap();
            for _ in 0..2 {
                shown = Some(net.clone());
                pred.snapshot(&mut shown, 0, &b, ack);
            }
        }
        let f = shown.as_mut().unwrap();
        pred.frame(f, 0, &b, seq, dt, u);
        assert_eq!(f.crew[0].phase, auth.crew[0].phase);
        assert!(f.crew[0].pos().distance(auth.crew[0].pos()) < 0.01);
    }
    assert_eq!(auth.crew[0].phase, Phase::Canopy);
    pred.snapshot(&mut None, 0, &b, 300);
    assert!(pred.history.is_empty());
}
