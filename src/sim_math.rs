//! Minimal math, geometry, color, and RNG shim shared between the Macroquad client
//! (`feature = "client"`) and the headless authoritative server (`feature = "server"`).

#[cfg(feature = "client")]
pub use macroquad::prelude::{Color, IVec2, Rect, Vec2, color_u8, ivec2, vec2};

#[cfg(not(feature = "client"))]
pub use glam::{IVec2, Vec2, ivec2, vec2};

#[cfg(not(feature = "client"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[cfg(not(feature = "client"))]
#[allow(dead_code)]
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn point(&self) -> Vec2 {
        vec2(self.x, self.y)
    }

    pub fn size(&self) -> Vec2 {
        vec2(self.w, self.h)
    }

    pub fn left(&self) -> f32 {
        self.x
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn top(&self) -> f32 {
        self.y
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> Vec2 {
        vec2(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.left()
            && point.x < self.right()
            && point.y >= self.top()
            && point.y < self.bottom()
    }

    pub fn overlaps(&self, other: &Rect) -> bool {
        self.left() <= other.right()
            && self.right() >= other.left()
            && self.top() <= other.bottom()
            && self.bottom() >= other.top()
    }
}

#[cfg(not(feature = "client"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[cfg(not(feature = "client"))]
#[allow(dead_code)]
impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }
}

#[cfg(not(feature = "client"))]
#[macro_export]
macro_rules! color_u8 {
    ($r:expr, $g:expr, $b:expr, $a:expr) => {
        $crate::sim_math::Color::from_rgba($r as u8, $g as u8, $b as u8, $a as u8)
    };
}

#[cfg(not(feature = "client"))]
#[allow(unused_imports)]
pub use crate::color_u8;

// Macroquad re-exports this generator. Use it directly in the headless build too,
// so that the same seed and draws produce the same simulation samples.
pub use quad_rand as rand;
