//! Mixes everything that is heard at the same time.
//!
//! It runs where the system asks for more sound, and has to answer at once. So it never waits,
//! and never asks for memory.

use std::f32::consts::FRAC_PI_4;
use std::sync::Arc;

use super::clips::{Clip, RATE};
use super::room::{Room, soft};
use super::score::Cue;

pub struct Mixer {
    clips: Arc<[Clip]>,
    /// How many samples of a clip go by for each one that is played.
    step: f64,
    voices: Vec<Voice>,
    room: Room,
    /// For how many more samples there may be echoes, and after how many there are none.
    echoes: usize,
    long: usize,
    /// How loud all of it is, while it fades away.
    level: f32,
    /// How much it loses with each sample.
    fade: f32,
    rate: f32,
}

/// A clip that is being played.
struct Voice {
    clip: usize,
    /// Which of its samples comes next. Less than 0 while it waits.
    at: f64,
    step: f64,
    gains: [f32; 2],
}

impl Mixer {
    /// More than ever sound at once. Any others are left out.
    const VOICES: usize = 256;

    /// For loudspeakers that take `rate` samples per second.
    pub fn new(clips: Arc<[Clip]>, rate: f32) -> Self {
        Self {
            clips,
            step: f64::from(RATE / rate),
            voices: Vec::with_capacity(Self::VOICES),
            room: Room::new(rate),
            echoes: 0,
            long: (Room::LONG * rate) as usize,
            level: 1.0,
            fade: 0.0,
            rate,
        }
    }

    /// Starts a clip.
    pub fn add(&mut self, cue: Cue) {
        // Whoever turned the sound off for a moment does not want the rest of what was playing.
        if self.fade > 0.0 {
            self.clear();
        }
        if self.voices.len() < Self::VOICES && cue.clip < self.clips.len() {
            let step = self.step * f64::from(cue.rate);
            self.voices.push(Voice {
                clip: cue.clip,
                at: -f64::from(cue.delay * self.rate) * step,
                step,
                gains: sides(cue.pan).map(|side| side * cue.gain),
            });
        }
    }

    /// Lets everything fade away within a moment.
    pub fn hush(&mut self) {
        self.fade = 1.0 / (0.01 * self.rate);
    }

    fn clear(&mut self) {
        self.voices.clear();
        self.room.clear();
        self.echoes = 0;
        self.level = 1.0;
        self.fade = 0.0;
    }

    /// The next sample for the left and for the right ear.
    pub fn next(&mut self) -> [f32; 2] {
        if self.voices.is_empty() && self.echoes == 0 {
            return [0.0; 2];
        }
        let mut sum = [0.0; 2];
        let clips = &self.clips;
        self.voices.retain_mut(|voice| {
            let clip = &clips[voice.clip];
            if voice.at >= 0.0 {
                let sample = between(clip, voice.at);
                sum[0] += voice.gains[0] * sample;
                sum[1] += voice.gains[1] * sample;
            }
            voice.at += voice.step;
            voice.at < clip.len() as f64
        });
        self.echoes = if self.voices.is_empty() {
            self.echoes.saturating_sub(1)
        } else {
            self.long
        };
        let echo = self.room.next(sum[0] + sum[1]);
        let level = self.level;
        self.level -= self.fade;
        if self.level <= 0.0 {
            self.clear();
        }
        [0, 1].map(|side| level * soft(sum[side] + echo[side]))
    }
}

/// How loud something at `pan` is on the left and on the right. All places are equally loud.
fn sides(pan: f32) -> [f32; 2] {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    [angle.cos(), angle.sin()]
}

/// A clip between two of its samples, on the curve through the four around that place.
fn between(clip: &[f32], at: f64) -> f32 {
    let i = at as usize;
    let share = (at - i as f64) as f32;
    let sample = |i: usize| clip.get(i).copied().unwrap_or(0.0);
    let before = if i == 0 { 0.0 } else { sample(i - 1) };
    let [here, next, after] = [sample(i), sample(i + 1), sample(i + 2)];
    let slope = 0.5 * (next - before);
    let turn = before - 2.5 * here + 2.0 * next - 0.5 * after;
    let bend = 1.5 * (here - next) + 0.5 * (after - before);
    ((bend * share + turn) * share + slope) * share + here
}
