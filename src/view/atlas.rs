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
pub const TRAIN: Rect = Rect::new(112., 18., 220., 220.);
const FIELD: Rect = Rect::new(246., 41., 200., 200.);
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
    let r = if g.drill().is_some() { TRAIN } else { FIELD };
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
    let m = b.marks.get_mut(i)?;
    let mut l = LENS.get();
    if open && r.contains(p) {
        let shift = if is_mouse_button_down(MouseButton::Middle)
            || (r == FIELD && is_mouse_button_down(MouseButton::Left))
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
    for (i, p) in b.marks.iter().enumerate() {
        if let Some(p) = p {
            let c = crate::editor::ACCENTS[i];
            let a = if let Some(v) = view {
                let d = v.screen_at(*p) - vec2(240., 135.);
                vec2(240., 135.) + d / (d.abs() / vec2(226., 120.)).max_element().max(1.)
            } else {
                origin + *p * w / b.board.size()
            };
            draw_circle(a.x, a.y, 3.8, INK);
            draw_circle_lines(a.x, a.y, 3., 1.5, c);
            draw_line(a.x, a.y - 2., a.x, a.y - 8., 1.5, c);
        }
    }
}
pub fn legend(x: f32, y: f32) {
    label_shadow(
        &format!(
            "{:.1}x  滚轮缩放 · 中键拖动 · 右键标记 · HOME 复位",
            LENS.get().zoom
        ),
        x,
        y,
        0.58,
        GOLD,
    );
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
