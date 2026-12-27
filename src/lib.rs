#[cfg(feature="client")]
pub mod hub;
#[cfg(feature="client")]
pub mod update;
pub mod transfer;
pub mod profile;
pub mod authority;
pub mod ammo;
pub mod arena;
pub mod armor;
pub mod attachments;
pub mod balance;
pub mod bots;
pub mod carbine;
pub mod crossbow;
pub mod editor;
pub mod grenade;
pub mod gun_settings;
pub mod hero;
pub mod inventory;
pub mod inventory_action;
pub mod json_io;
pub mod localization;
pub mod net;
pub mod shotgun;
pub mod sim_math;
pub mod sound_cue;
pub mod sound_print;
pub mod spear;
pub mod weapon;
pub mod weapon_settings;

#[cfg(feature = "client")]
pub mod audio;
#[cfg(feature = "client")]
pub mod capture;
#[cfg(feature = "client")]
mod client_app;
pub mod game;
pub mod laser;
#[cfg(feature = "client")]
pub mod gear_art;
#[cfg(feature = "client")]
pub mod guard_editor;
#[cfg(feature="client")]
pub mod gun_menu;
#[cfg(not(feature = "client"))]
pub mod gun_menu {
    #[derive(Default)]
    pub struct DevOverlayOptions {
        pub show_sound_waves: bool,
    }
}
#[cfg(feature = "client")]
pub mod inventory_ui;
#[cfg(feature = "client")]
mod action_queue;
#[cfg(feature = "client")]
pub mod menu;
#[cfg(feature = "client")]
pub mod online;
#[cfg(feature = "client")]
pub mod pixel_text;
#[cfg(feature = "client")]
pub mod title;
pub mod training;
#[cfg(feature = "client")]
pub mod view;
#[cfg(feature = "client")]
pub mod weapon_art;

pub use sim_math::rand;

#[cfg(feature = "client")]
pub use client_app::{client_window, run_client};
