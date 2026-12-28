//! What a pack sounds like.

use crate::keep;

/// Something that can be heard once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Noise {
    /// A closed pack is taken in hand, and its film crackles.
    Pick,
    /// The strip along the top comes off.
    TornOff,
    /// The cards slide out of the open pack.
    Unwrap,
    /// A card slides off the one below.
    Slide,
    /// A card is turned over, or picked up from the mat.
    Flip,
    /// The rest of the cards are dealt out on the mat.
    Deal,
    /// The card that has just turned up is a rare one.
    Rare,
    /// It is one of the scarcest of all.
    Scarce,
}

pub struct Sound {
    muted: bool,
}

impl Sound {
    /// Plays through the loudspeakers, unless the player has turned that off.
    pub fn new() -> Self {
        Self {
            muted: keep::setting("sound").is_some_and(|sound| sound.trim() == "off"),
        }
    }

    /// Never makes a noise.
    #[cfg_attr(not(test), expect(dead_code, reason = "only tests are silent"))]
    pub fn silent() -> Self {
        Self { muted: true }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Turns the sound on or off, and remembers it.
    pub fn mute(&mut self, muted: bool) {
        self.muted = muted;
        keep::set("sound", if muted { "off" } else { "on" });
    }

    pub fn play(&mut self, _noise: Noise) {}

    /// Call in every frame in which a pack is being torn. `tear` is how far, from 0 to 1, and
    /// `speed` how fast that goes, per second. Falling back counts as well, with less than 0.
    pub fn tear(&mut self, _tear: f32, _speed: f32) {}
}
