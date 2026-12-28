//! Decides which clips are heard when something happens, and never does it twice in the same way.

use std::f32::consts::PI;
use std::ops::Range;

use rand::{RngExt as _, rngs::StdRng};

use super::clips::{Kind, PITCH, decibels};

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
    /// The rest of the cards, as many as this, are dealt out on the mat.
    Deal(usize),
    /// The card that has just turned up is a rare one.
    Rare,
    /// It is one of the scarcest of all.
    Scarce,
}

/// A clip that is to be played, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    /// Its place among all clips.
    pub clip: usize,
    /// In how many seconds it starts.
    pub delay: f32,
    /// How loud it is. With 1 it stays as it was made.
    pub gain: f32,
    /// Where it comes from: -1 is on the left, and 1 on the right.
    pub pan: f32,
    /// How much faster it goes, and how much higher it sounds.
    pub rate: f32,
}

/// Two notes that go well together, for a rare card. All pairs are from the scale of the bells.
const HINTS: [[f32; 2]; 4] = [
    [277.2, 415.3],
    [329.6, 493.9],
    [246.9, 370.0],
    [220.0, 329.6],
];

/// The bells for one of the scarcest cards: when they are struck, their pitch in hertz, how loud
/// they are, and where they are heard. They open up from one note to a wide chord.
const BELLS: [(f32, f32, f32, f32); 5] = [
    (0.0, 440.0, -9.0, 0.0),
    (0.09, 660.0, -10.0, -0.25),
    (0.22, 990.0, -13.0, 0.3),
    (0.40, 1100.0, -13.5, -0.45),
    (0.64, 1320.0, -16.0, 0.5),
];

pub struct Score {
    rng: StdRng,
    /// The clip of each kind that was played last.
    latest: [usize; Kind::ALL.len()],
    /// The notes that were heard last for a rare card.
    hint: usize,
    /// How far the pack was torn a moment ago.
    torn: f32,
    /// How much further it goes until the film gives way again.
    holds: f32,
    /// The same for the next piece of a quick rip.
    rips: f32,
}

impl Score {
    /// So often does the film give way from one side of the pack to the other.
    const STEPS: f32 = 70.0;
    /// So many pieces does a quick rip have.
    const RIPS: f32 = 18.0;
    /// How quickly a pack that was let go closes again, in packs per second.
    const FALL: f32 = 3.0;

    pub fn new(rng: StdRng) -> Self {
        Self {
            rng,
            latest: [usize::MAX; Kind::ALL.len()],
            hint: 0,
            torn: 0.0,
            holds: 0.0,
            rips: 0.0,
        }
    }

    /// The clips for something that is heard once.
    pub fn noise(&mut self, noise: Noise) -> Vec<Cue> {
        let mut cues = Vec::new();
        match noise {
            Noise::Pick => {
                self.torn = 0.0;
                self.rustle(&mut cues, 9, 0.0..0.22, -11.0);
            }
            Noise::TornOff => {
                self.torn = 0.0;
                cues.push(self.any(Kind::Snap).louder(3.0));
                self.rustle(&mut cues, 10, 0.03..0.34, -10.0);
            }
            Noise::Unwrap => {
                // It is loudest when the cards are quickest.
                cues.push(self.any(Kind::Hiss).louder(-7.0).later(0.14));
                self.rustle(&mut cues, 14, 0.12..0.72, -13.0);
            }
            Noise::Slide => {
                let loud = self.rng.random_range(-9.0..-6.5);
                cues.push(self.any(Kind::Swish).louder(loud));
                if self.rng.random_bool(0.4) {
                    // The next card springs back a little.
                    let delay = self.rng.random_range(0.07..0.11);
                    cues.push(self.any(Kind::Flick).louder(loud - 8.0).later(delay));
                }
            }
            Noise::Flip => {
                let loud = self.rng.random_range(-11.5..-9.5);
                cues.push(self.any(Kind::Flick).louder(loud));
            }
            Noise::Deal(cards) => self.deal(&mut cues, cards),
            Noise::Rare => self.hint(&mut cues),
            Noise::Scarce => self.bells(&mut cues),
        }
        cues
    }

    /// The clips for a pack that is torn as far as `tear`, from 0 to 1, at a `speed` in packs per
    /// second.
    ///
    /// Film gives way in little steps. How many there are depends on how far it tears and not on
    /// how long that takes, so slow hands hear single crackles and quick ones a rip, which rises
    /// as they go faster. When they rest, there is nothing.
    pub fn tear(&mut self, tear: f32, speed: f32, from_right: bool) -> Vec<Cue> {
        let way = tear - self.torn;
        self.torn = tear;
        let mut cues = Vec::new();
        let back = way < 0.0;
        // So far back in one go, it is another pack.
        if way == 0.0 || way < -0.5 {
            return cues;
        }
        // Since the last time, about this many seconds have gone by.
        let seconds = way.abs() / if back { Self::FALL } else { speed.max(0.1) };
        let seconds = seconds.clamp(0.004, 0.05);
        let force = (speed / 4.0).clamp(0.0, 1.0).sqrt();
        // It sounds higher the less there is left to tear.
        let rate = 0.88 + 0.28 * force + 0.12 * tear;
        let pan = (0.6 * tear - 0.3) * if from_right { -1.0 } else { 1.0 };
        let place = |cue: Cue, share: f32| Cue {
            delay: seconds * share,
            pan,
            rate: rate * cue.rate,
            ..cue
        };

        let steps = Self::STEPS * if back { 0.35 } else { 1.0 };
        let loud = if back { -17.0 } else { -16.0 + 12.0 * force };
        while self.holds < way.abs() {
            let share = self.holds / way.abs();
            let loud = loud + self.rng.random_range(-7.0..3.0);
            cues.push(place(self.any(Kind::Crackle).louder(loud), share));
            self.holds += self.rng.random_range(0.6..1.4) / steps;
        }
        self.holds -= way.abs();

        while self.rips < way {
            let share = self.rips / way;
            // Slow hands do not hear these at all.
            if force > 0.45 {
                let loud = 26.0 * (force - 1.0) + 1.0;
                cues.push(place(self.any(Kind::Rip).louder(loud), share));
            }
            self.rips += self.rng.random_range(0.7..1.3) / Self::RIPS;
        }
        self.rips -= way.max(0.0);
        cues
    }

    /// Follows a tear that nobody hears.
    pub fn skip(&mut self, tear: f32) {
        self.torn = tear;
    }

    /// Film that is moved: `count` crackles, most of them early.
    fn rustle(&mut self, cues: &mut Vec<Cue>, count: usize, when: Range<f32>, loud: f32) {
        for _ in 0..count {
            let share = self.rng.random::<f32>().powf(1.4);
            let loud = loud - 7.0 * share + self.rng.random_range(-6.0..3.0);
            cues.push(Cue {
                delay: when.start + share * (when.end - when.start),
                pan: self.rng.random_range(-0.3..0.3),
                ..self.any(Kind::Crackle).louder(loud)
            });
        }
    }

    /// The cards leave the pile one after the other, and land a moment later.
    fn deal(&mut self, cues: &mut Vec<Cue>, cards: usize) {
        for card in 0..cards {
            let share = (card as f32 + 0.5) / cards as f32;
            // It swells and dies down.
            let loud = -5.0 * (1.0 - (PI * share).sin());
            let start = 0.03 * card as f32;
            let leaves = self.any(Kind::Swish);
            cues.push(Cue {
                delay: start,
                rate: 1.35 * leaves.rate,
                ..leaves.louder(loud - 16.0 + self.rng.random_range(-2.0..2.0))
            });
            let lands = self.any(Kind::Tap);
            cues.push(Cue {
                delay: start + self.rng.random_range(0.20..0.235),
                pan: 0.6 * share - 0.3,
                ..lands.louder(loud - 13.0 + self.rng.random_range(-3.0..2.0))
            });
        }
    }

    /// Two low notes that come and go.
    fn hint(&mut self, cues: &mut Vec<Cue>) {
        self.hint = (self.hint + self.rng.random_range(1..HINTS.len())) % HINTS.len();
        let [low, high] = HINTS[self.hint];
        cues.push(note(Kind::Glow, low).louder(-12.5));
        cues.push(note(Kind::Glow, high).louder(-15.0).later(0.08));
    }

    fn bells(&mut self, cues: &mut Vec<Cue>) {
        for (delay, pitch, loud, pan) in BELLS {
            // No hand strikes them quite evenly.
            let delay = delay * self.rng.random_range(0.95..1.05);
            let loud = loud + self.rng.random_range(-1.0..1.0);
            let bell = note(Kind::Bell, pitch).louder(loud).later(delay);
            cues.push(Cue { pan, ..bell });
        }
        cues.push(note(Kind::Glow, 220.0).louder(-12.0));
        cues.push(self.any(Kind::Breath).louder(-22.0));
    }

    /// Another clip than the last time, and not at quite the same speed as ever before.
    fn any(&mut self, kind: Kind) -> Cue {
        let latest = &mut self.latest[kind as usize];
        *latest = match kind.count() {
            1 => 0,
            count => {
                let other = self.rng.random_range(0..count - 1);
                other + usize::from(other >= *latest)
            }
        };
        let rate = self.rng.random_range(0.92..1.09);
        Cue::new(kind.first() + *latest, rate)
    }
}

/// A clip that has a pitch, so that it sounds at this one.
fn note(kind: Kind, hertz: f32) -> Cue {
    Cue::new(kind.first(), hertz / PITCH)
}

impl Cue {
    fn new(clip: usize, rate: f32) -> Self {
        Self {
            clip,
            delay: 0.0,
            gain: 1.0,
            pan: 0.0,
            rate,
        }
    }

    /// That many decibels more, or less if they are below 0.
    fn louder(self, more: f32) -> Self {
        Self {
            gain: self.gain * decibels(more),
            ..self
        }
    }

    fn later(self, delay: f32) -> Self {
        Self { delay, ..self }
    }
}
