//! The small, soft room in which everything happens.

use std::f32::consts::TAU;

/// The loudest that anything gets: 3 dB below what loudspeakers can take.
pub const TOP: f32 = 0.707;

/// Leaves quiet sounds alone, and holds back loud ones so that they never go over the top.
pub fn soft(sample: f32) -> f32 {
    const KNEE: f32 = 0.35;
    const REST: f32 = TOP - KNEE;
    let over = sample.abs() - KNEE;
    if over <= 0.0 {
        return sample;
    }
    (KNEE + REST * (over / REST).tanh()).copysign(sample)
}

/// Echoes from close by, which die away in a quarter of a second.
///
/// Sound goes round in several loops of different lengths, and is mixed anew each time. Half of
/// them can be heard on the left and the others on the right.
pub struct Room {
    loops: [Loop; 8],
}

struct Loop {
    past: Vec<f32>,
    at: usize,
    /// How much of it is left after one round.
    keep: f32,
    /// Curtains swallow high tones first. This is what is left of them.
    dull: f32,
    soften: f32,
}

impl Room {
    /// After so many seconds, nothing is left.
    pub const LONG: f32 = 0.4;
    /// How long one round takes, in milliseconds.
    const ROUNDS: [f32; 8] = [5.3, 6.7, 8.3, 9.9, 12.1, 14.3, 17.9, 21.1];
    /// After how many seconds a thousandth of the sound is left.
    const FADE: f32 = 0.26;
    /// How loud the echoes are, next to the sound itself.
    const LOUD: f32 = 0.10;

    /// For loudspeakers that take `rate` samples per second.
    pub fn new(rate: f32) -> Self {
        Self {
            loops: Self::ROUNDS.map(|round| Loop {
                past: vec![0.0; (round * 1e-3 * rate) as usize],
                at: 0,
                keep: 0.001_f32.powf(round * 1e-3 / Self::FADE),
                dull: 0.0,
                soften: 1.0 - (-TAU * 4500.0 / rate).exp(),
            }),
        }
    }

    /// The echoes on the left and on the right, while `sample` is heard.
    pub fn next(&mut self, sample: f32) -> [f32; 2] {
        let old = self.loops.each_ref().map(|round| round.past[round.at]);
        let shared = old.iter().sum::<f32>() / 4.0;
        let mut sides = [0.0; 2];
        for (i, round) in self.loops.iter_mut().enumerate() {
            let back = round.keep * (old[i] - shared);
            round.dull += round.soften * (back - round.dull);
            round.past[round.at] = sample + round.dull;
            round.at = (round.at + 1) % round.past.len();
            // Some arrive upside down, so that they do not add up.
            sides[i % 2] += if i % 4 < 2 { old[i] } else { -old[i] };
        }
        sides.map(|side| Self::LOUD * side)
    }

    /// Forgets all echoes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear(&mut self) {
        for round in &mut self.loops {
            round.past.fill(0.0);
            round.dull = 0.0;
        }
    }
}
