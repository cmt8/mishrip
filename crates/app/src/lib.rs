//! mishrip: rip open booster packs from across Magic's history.
//!
//! This is the whole game. `main.rs` starts it on the desktop and in a browser, and
//! `crates/android` does on a phone.

mod about;
mod app;
mod buttons;
mod card;
mod collection;
mod glide;
mod images;
pub mod keep;
mod layout;
mod mirage;
mod odds;
mod oracle;
mod plate;
mod prices;
mod scene;
mod sheet;
mod signs;
mod sound;
mod space;
mod spread;
mod star;
mod theme;
pub mod tilt;
mod wrapper;

pub use app::Mishrip;
