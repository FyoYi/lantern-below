use super::*;
#[derive(Clone, Copy)]
struct Lens {
    zoom: f32,
    pan: Vec2,
    drag: Option<Vec2>,
}
const RESET: Lens = Lens {
    zoom: 1.,
    pan: Vec2::ZERO,
    drag: None,
};
thread_local! {static LENS:std::cell::Cell<Lens>=const{std::cell::Cell::new(RESET)};}
pub const CARD: Rect = Rect::new(124., 4., 232., 258.);
pub const FIELD: Rect = Rect::new(132., 22., 216., 216.);
pub const TRAIN: Rect = FIELD;
impl Lens {
    fn bounds(self, r: Rect) -> Rect {
        Rect::new(
            r.x + self.pan.x,
            r.y + self.pan.y,
            r.w * self.zoom,
            r.h * self.zoom,
        )
    }
    fn change(&mut self, r: Rect, p: Vec2, wheel: f32, shift: Vec2) {
        let old = self.zoom;
        self.zoom = (old * 1.2f32.powf(wheel)).clamp(1., 6.);
        self.pan = (p - r.point() - (p - r.point() - self.pan) * self.zoom / old + shift)
            .clamp(Vec2::splat(r.w * (1. - self.zoom)), Vec2::ZERO);
    }
}
pub fn focus(point: Vec2, zoom: f32) {
    let mut l = RESET;
    l.change(
        FIELD,
        FIELD.point() + point * FIELD.w,
        zoom.log(1.2),
        Vec2::ZERO,
    );
    LENS.set(l);
}
pub fn bounds(r: Rect) -> Rect {
    LENS.get().bounds(r)
}
pub fn input(g: &mut Game, open: bool, p: Vec2, i: usize) -> Option<[f32; 2]> {
    #[cfg(all(windows, not(test)))]
    let open = open && window_active();
    active_input(g, open, p, i)
}
pub fn active_input(g: &mut Game, open: bool, p: Vec2, i: usize) -> Option<[f32; 2]> {
    if open {
        set_cursor_grab(false);
        show_mouse(true);
    }
    let is_training = g.drill().is_some();
    let r = if is_training { TRAIN } else { FIELD };
    let b = g.battle.as_mut()?;
    if open
        && survival::DEBUG.contains(p)
        && is_mouse_button_pressed(MouseButton::Left)
        && let Some(round) = b
            .survival
            .as_mut()
            .filter(|r| r.editable && b.prep_timer <= 0.)
    {
        round.debug_routes = !round.debug_routes;
    }
    let site = if open && b.airborne(i) && is_mouse_button_pressed(MouseButton::Right) {
        flight_pin(b, i, p, bounds(r))
    } else { None };
    let m = b.marks.get_mut(i)?;
    let mut l = LENS.get();
    if let Some(site) = site {
        *m = airlift::intel::toggle(*m, site);
        l.drag = None;
    } else if open && r.contains(p) {
        let shift = if is_mouse_button_down(MouseButton::Middle)
            || (!is_training && is_mouse_button_down(MouseButton::Left))
        {
            p - l.drag.replace(p).unwrap_or(p)
        } else {
            l.drag = None;
            Vec2::ZERO
        };
        l.change(r, p, mouse_wheel().1.clamp(-1., 1.), shift);
        if is_mouse_button_pressed(MouseButton::Right) {
            let a = l.bounds(r);
            let world = (p - a.point()) / a.w * b.board.size();
            *m = if m.is_some_and(|q| q.distance(world) * a.w / b.board.size() < 7.) {
                None
            } else {
                Some(world)
            };
        }
    } else {
        l.drag = None;
    }
    if open && is_key_pressed(KeyCode::Home) {
        l = RESET;
    }
    LENS.set(l);
    m.map(|p| p.to_array())
}
pub fn clip(r: Option<Rect>) {
    let s = crate::pixel_text::raster_scale();
    // Render thread only. The graphics handle is dropped before any draw call.
    unsafe {
        get_internal_gl().quad_gl.scissor(r.map(|r| {
            (
                (r.x * s) as i32,
                (r.y * s) as i32,
                (r.w * s) as i32,
                (r.h * s) as i32,
            )
        }));
    }
}
pub fn marks(b: &Battle, origin: Vec2, w: f32, view: Option<MapView>) {
    marks_in_clip(b, origin, w, None, view);
}

pub fn marks_in_clip(
    b: &Battle,
    origin: Vec2,
    w: f32,
    clip_rect: Option<Rect>,
    view: Option<MapView>,
) {
    for (i, p) in b.marks.iter().enumerate() {
        if let Some(p) = p {
            let c = crate::editor::ACCENTS[i];
            let mut clamped_edge = false;
            let a = if let Some(v) = view {
                let d = v.screen_at(*p) - vec2(240., 135.);
                vec2(240., 135.) + d / (d.abs() / vec2(226., 120.)).max_element().max(1.)
            } else {
                let raw = origin + *p * w / b.board.size();
                if let Some(mr) = clip_rect {
                    let inset = 3.5;
                    let clamped = vec2(
                        raw.x.clamp(mr.x + inset, mr.right() - inset),
                        raw.y.clamp(mr.y + inset, mr.bottom() - inset),
                    );
                    clamped_edge = (clamped - raw).length_squared() > 0.25;
                    clamped
                } else {
                    raw
                }
            };
            // Sleek teardrop tactical map pin anchored sharply at (a.x, a.y)
            let on_map = view.is_none();
            let s = if clamped_edge {
                0.62
            } else if on_map && clip_rect.is_some() {
                0.76
            } else {
                1.0
            };
            let head = vec2(a.x, a.y - 6.2 * s);
            let hr = 3.2 * s;
            let outline = color_u8!(10, 14, 20, 240);
            if clamped_edge {
                // Compact directional edge indicator when waypoint lies beyond local radar range
                draw_circle(a.x, a.y, 2.7, outline);
                draw_circle(a.x, a.y, 1.8, c);
                draw_circle(a.x, a.y, 0.75, color_u8!(252, 250, 244, 255));
                continue;
            }
            // Subtle ground contact anchor ellipse
            draw_ellipse(a.x, a.y + 0.4 * s, 2.4 * s, 0.9 * s, 0.0, color_u8!(10, 14, 20, 125));
            // Dark outline teardrop
            draw_triangle(
                vec2(a.x, a.y + 0.6 * s),
                vec2(head.x - (hr + 0.85 * s), head.y + 0.8 * s),
                vec2(head.x + (hr + 0.85 * s), head.y + 0.8 * s),
                outline,
            );
            draw_circle(head.x, head.y, hr + 0.95 * s, outline);
            // Colored pin body
            draw_triangle(
                vec2(a.x, a.y - 0.6 * s),
                vec2(head.x - hr * 0.92, head.y + 0.7 * s),
                vec2(head.x + hr * 0.92, head.y + 0.7 * s),
                c,
            );
            draw_circle(head.x, head.y, hr, c);
            // Crisp ivory inner pin hole
            draw_circle(head.x, head.y, 1.3 * s, color_u8!(252, 250, 244, 255));
        }
    }
}
pub fn legend(x: f32, y: f32, lang: Language) {
    let text = match lang {
        Language::English => format!(
            "{:.1}x  Wheel Zoom · LMB/MMB Drag · RMB Mark · HOME Reset",
            LENS.get().zoom
        ),
        Language::SimplifiedChinese => format!(
            "{:.1}x  滚轮缩放 · 左键/中键拖动 · 右键标记 · HOME 复位",
            LENS.get().zoom
        ),
    };
    let pill_w = FIELD.w;
    let sc = ((pill_w - 8.0) / width(&text, 1.0).max(1.0)).min(0.54);
    let tw = width(&text, sc);
    let r = Rect::new(x.round(), (y - 1.5).round(), pill_w, 11.0);
    draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(13, 17, 23, 210));
    draw_hairline_rect(r, BORDER_SUBTLE);
    let tx = (r.x + (r.w - tw) * 0.5).round();
    let th = crate::pixel_text::height(&text, sc);
    label(&text, tx, (r.y + (r.h - th) * 0.5).round(), sc, TEXT_SECONDARY);
}
#[test]
fn survival_zoom_anchor() {
    let mut l = RESET;
    let p = FIELD.center();
    l.change(FIELD, p, 10., Vec2::ZERO);
    assert_eq!(l.zoom, 6.);
    assert_eq!(l.bounds(FIELD).center(), p);
    l.change(FIELD, p, -20., Vec2::ZERO);
    assert_eq!(l.bounds(FIELD), FIELD);
}

#[derive(Default)]
pub struct MapInput {
    open: bool,
    aim: Option<Vec2>,
    last: Option<Vec2>,
    pub blocked: bool,
}
impl MapInput {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn close(&mut self) {
        self.open = false;
        self.blocked = true;
    }
    pub fn focus_lost(&mut self) {
        self.last = None;
        self.blocked = true;
    }

    pub fn update(&mut self, enabled: bool, toggle: bool, held: bool, raw: Vec2) -> (bool, Vec2) {
        #[cfg(all(windows, not(test)))]
        if !window_active() {
            self.focus_lost();
            return (self.open, self.aim.unwrap_or(raw));
        }
        self.active_update(enabled, toggle, held, raw)
    }
    pub fn active_update(
        &mut self,
        enabled: bool,
        toggle: bool,
        held: bool,
        raw: Vec2,
    ) -> (bool, Vec2) {
        let was = self.open;
        self.open = enabled && (was ^ toggle);
        self.blocked = (self.blocked || was || self.open) && held;
        let last = self.last.replace(raw).unwrap_or(raw);
        let aim = self.aim.get_or_insert(last);
        if !enabled {
            *aim = raw;
        } else if !was && !self.open {
            *aim = (*aim + (raw - last)).clamp(Vec2::ZERO, vec2(479.99, 269.99));
        }
        (self.open, if self.open || !enabled { raw } else { *aim })
    }
}
#[test]
fn valley_map_toggle() {
    let mut m = MapInput::default();
    let a = vec2(100., 150.);
    let b = vec2(350., 183.);
    m.update(true, false, false, a);
    assert!(m.update(true, true, false, a).0);
    assert_eq!(m.update(true, false, true, b), (true, b));
    assert_eq!(m.update(true, true, true, b), (false, a));
    assert!(m.blocked);
    assert_eq!(
        m.update(true, false, false, b + Vec2::Y),
        (false, a + Vec2::Y)
    );
    assert!(!m.blocked);
    assert!(m.update(true, true, false, b).0);
    m.focus_lost();
    assert!(m.blocked);
    assert_eq!(m.update(true, true, true, Vec2::ZERO), (false, a + Vec2::Y));
    assert!(m.blocked);
    m.close();
    assert!(!m.update(false, false, false, b).0);
}

#[cfg(all(windows, not(test)))]
fn window_active() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
    }
    pid == std::process::id()
}


fn flight_pin(b: &Battle, i: usize, p: Vec2, map: Rect) -> Option<Vec2> {
    airlift::squad::pin_at(b, i, p)
        .or_else(|| airlift::intel::site_at(b, p, map))
        .or_else(|| airlift::pier::pin_at(b, p, map))
}

#[cfg(feature="review")]
pub fn review_flight_pin(b:&mut Battle, pointer:Vec2)->Vec2 {
    let target=flight_pin(b,0,pointer,bounds(FIELD)).unwrap();
    b.marks[0]=airlift::intel::toggle(b.marks[0],target);
    target
}
