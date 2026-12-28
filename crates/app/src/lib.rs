//! mishrip: rip open booster packs from across Magic's history.
//!
//! This is the whole game. `main.rs` starts it on the desktop and in a browser, and
//! `crates/android` does on a phone.

mod app;
mod card;
mod glide;
mod images;
pub mod keep;
mod mirage;
mod odds;
mod prices;
mod scene;
mod signs;
mod sound;
mod space;
mod spread;
mod star;
mod theme;
mod wrapper;

pub use app::Mishrip;
