pub const FRAME_SIZE: f32 = 40.0;
const LAND_TIME_MS: f32 = 120.0;

// Row order and frame times follow assets/hero-animations/animations.json.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Clip {
    #[default]
    Idle,
    Walk,
    Run,
    Start,
    Stop,
}

impl Clip {
    fn durations_ms(self) -> &'static [u16] {
        match self {
            Self::Idle => &[130, 90, 130, 110, 90, 110],
            Self::Walk => &[100, 80, 90, 90, 100, 80, 90, 90],
            Self::Run => &[70, 60, 70, 70, 60, 70],
            Self::Start => &[70, 70, 70],
            Self::Stop => &[70, 80, 90, 100],
        }
    }

    fn duration_ms(self) -> f32 {
        f32::from(self.durations_ms().iter().sum::<u16>())
    }

    fn column(self, mut elapsed_ms: f32) -> u8 {
        let durations = self.durations_ms();
        for (column, &duration) in durations.iter().enumerate() {
            if elapsed_ms < f32::from(duration) {
                return column as u8;
            }
            elapsed_ms -= f32::from(duration);
        }
        (durations.len() - 1) as u8
    }
}

#[derive(Clone, Copy)]
pub struct HeroFrame {
    pub row: Clip,
    pub column: u8,
    pub lift: f32,
    pub squash: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footstep {
    Walk,
    Run,
}

#[derive(Default)]
pub struct HeroAnimation {
    clip: Clip,
    elapsed_ms: f32,
    stage_seconds:f32,
    airborne: bool,
    land_ms: f32,
    backpedaling: bool,
}

impl HeroAnimation {
    /// Updates the animation after collision resolution and reports any footfall this frame.
    #[allow(dead_code)]
    pub fn advance(
        &mut self,
        dt: f32,
        moving: bool,
        running: bool,
        airborne: bool,
    ) -> Option<Footstep> {
        self.advance_with_motion(dt, moving, running, airborne, false)
    }

    /// Updates the animation accounting for facing-relative travel direction (`backpedaling`).
    /// When retreating opposite to facing direction, feet cycle in reverse and forward-wind
    /// sprint hair streaming is suppressed so motion obeys physical momentum.
    pub fn advance_with_motion(
        &mut self,
        dt: f32,
        moving: bool,
        running: bool,
        airborne: bool,
        backpedaling: bool,
    ) -> Option<Footstep> {
        self.stage_seconds=(self.stage_seconds+dt)%3.8;
        self.backpedaling = moving && backpedaling;
        let speed_mult = if self.backpedaling && running { 1.32 } else { 1.0 };
        let dt_ms = dt * 1000.0 * speed_mult;
        if airborne {
            self.airborne = true;
            self.land_ms = 0.0;
            return None;
        }

        self.land_ms = if self.airborne {
            LAND_TIME_MS
        } else {
            (self.land_ms - dt * 1000.0).max(0.0)
        };
        self.airborne = false;

        // When backpedaling into our own hair, use upright Walk frames (in reverse) instead of
        // forward-streaming Run frames whose hair whips opposite to physical travel wind.
        let gait = if running && !self.backpedaling {
            Clip::Run
        } else {
            Clip::Walk
        };
        match (self.clip, moving) {
            (Clip::Idle | Clip::Stop, true) => {
                self.clip = if self.backpedaling { gait } else { Clip::Start };
                self.elapsed_ms = 0.0;
            }
            (Clip::Start | Clip::Walk | Clip::Run, false) => {
                self.clip = if backpedaling { Clip::Idle } else { Clip::Stop };
                self.elapsed_ms = 0.0;
            }
            (Clip::Walk | Clip::Run, true) if self.clip != gait => {
                self.elapsed_ms *= gait.duration_ms() / self.clip.duration_ms();
                self.clip = gait;
            }
            _ => {}
        }

        let mut from = self.elapsed_ms;
        let mut to = from + dt_ms;
        let duration = self.clip.duration_ms();
        let mut started_gait = false;
        if to >= duration {
            let next = match self.clip {
                Clip::Start => {
                    started_gait = true;
                    Some(gait)
                }
                Clip::Stop => Some(Clip::Idle),
                _ => None,
            };
            if let Some(next) = next {
                self.clip = next;
                from = 0.0;
                to -= duration;
            }
        }

        let duration = self.clip.duration_ms();
        self.elapsed_ms = to % duration;
        if self.land_ms > 0.0 {
            return None;
        }
        let half_cycle = duration * 0.5;
        let step_crossed = (to / half_cycle).floor() > (from / half_cycle).floor();
        match self.clip {
            Clip::Run if started_gait || step_crossed => Some(Footstep::Run),
            Clip::Walk if started_gait || step_crossed => Some(if running {
                Footstep::Run
            } else {
                Footstep::Walk
            }),
            _ => None,
        }
    }

    #[cfg(feature="client")]
    pub fn blink(&self)->bool{self.clip==Clip::Idle && (1.63..1.76).contains(&self.stage_seconds)}
    pub fn frame(&self) -> HeroFrame {
        if self.airborne {
            return HeroFrame {
                row: if self.backpedaling { Clip::Walk } else { Clip::Run },
                column: if self.backpedaling { 1 } else { 3 },
                lift: 2.0,
                squash: 0.0,
            };
        }
        if self.land_ms > 0.0 {
            return HeroFrame {
                row: Clip::Stop,
                column: 0,
                lift: 0.0,
                squash: (2.0 * self.land_ms / LAND_TIME_MS).ceil(),
            };
        }
        let mut col = self.clip.column(self.elapsed_ms);
        if self.backpedaling && self.clip == Clip::Walk {
            let max_col = (self.clip.durations_ms().len() - 1) as u8;
            col = max_col.saturating_sub(col);
        }
        HeroFrame {
            row: self.clip,
            column: col,
            lift: 0.0,
            squash: 0.0,
        }
    }
}
