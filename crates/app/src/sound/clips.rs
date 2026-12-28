//! Makes every sound when the game starts, as there are no recordings.
//!
//! **Film** crackles because its little facets snap from one side to the other. Each snap is a
//! click of a millisecond or two. Most are far too faint to be told apart, very few are loud,
//! and each sets off some more. The numbers for that were measured on crumpled sheets of the
//! material that packs are made of, <https://arxiv.org/abs/1606.01678>.
//!
//! **Cards** hiss when they slide, as a thousand tiny bumps rub against each other, and land on
//! a soft mat with a tap.
//!
//! **Tones** are for good cards. They are sums of a few waves that die away.
//!
//! All clips are dry. The room is added when they are played, so that it is the same for all.

use std::f32::consts::{PI, TAU};

use rand::{RngExt as _, SeedableRng as _, rngs::StdRng};

/// How many samples a clip has per second.
pub const RATE: f32 = 48_000.0;

/// What a clip sounds like. There are several of each kind, so that nothing is heard twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Film moves a little: a click or a few.
    Crackle,
    /// Film tears so quickly that single clicks cannot be told apart.
    Rip,
    /// The strip along the top of a pack comes off.
    Snap,
    /// A pile of cards slides out of its film.
    Hiss,
    /// A card slides off another.
    Swish,
    /// A card is turned over, or picked up.
    Flick,
    /// A card lands on the mat.
    Tap,
    /// A soft, low tone.
    Glow,
    /// A small bell, struck gently.
    Bell,
    /// Nothing but air.
    Breath,
}

impl Kind {
    pub const ALL: [Self; 10] = [
        Self::Crackle,
        Self::Rip,
        Self::Snap,
        Self::Hiss,
        Self::Swish,
        Self::Flick,
        Self::Tap,
        Self::Glow,
        Self::Bell,
        Self::Breath,
    ];

    /// How many different ones there are.
    pub fn count(self) -> usize {
        match self {
            Self::Crackle => 32,
            Self::Rip | Self::Tap => 8,
            Self::Snap | Self::Hiss => 4,
            Self::Swish => 12,
            Self::Flick => 6,
            Self::Glow | Self::Bell | Self::Breath => 1,
        }
    }

    /// The place of the first one among all clips.
    pub fn first(self) -> usize {
        let before = Self::ALL.iter().take_while(|&&kind| kind != self);
        before.map(|kind| kind.count()).sum()
    }
}

/// All clips there are to make, in order.
pub fn all() -> impl Iterator<Item = (Kind, usize)> {
    let variants = |kind: Kind| (0..kind.count()).map(move |variant| (kind, variant));
    Kind::ALL.into_iter().flat_map(variants)
}

/// One sound, from close by and without any echo.
pub type Clip = Vec<f32>;

/// The pitch of the clips that have one, in hertz.
pub const PITCH: f32 = 440.0;

/// Makes one clip. The same `variant` always sounds the same.
pub fn make(kind: Kind, variant: usize) -> Clip {
    let mut rng = StdRng::seed_from_u64((1000 * kind as usize + variant) as u64);
    let rng = &mut rng;
    let clip = match kind {
        Kind::Crackle => crackle(variant as f32 / (kind.count() - 1) as f32, rng),
        Kind::Rip => rip(rng),
        Kind::Snap => snap(rng),
        Kind::Hiss => hiss(rng),
        Kind::Swish => swish(rng),
        Kind::Flick => flick(rng),
        Kind::Tap => tap(rng),
        Kind::Glow => glow(),
        Kind::Bell => bell(),
        Kind::Breath => breath(rng),
    };
    finish(clip)
}

/// From a few ticks with a `strength` of 0 to a large facet that gives way with one of 1.
fn crackle(strength: f32, rng: &mut StdRng) -> Clip {
    let mut clip = silence(0.030 + 0.045 * strength);
    burst(&mut clip, 0.0005, 0.12 + 0.88 * strength.powi(2), rng);
    for _ in 0..3 + (6.0 * strength) as usize {
        let at = rng.random_range(0.001..0.022 + 0.030 * strength);
        let size = size(rng);
        click(&mut clip, at, size, rng);
    }
    film(&mut clip);
    clip
}

fn rip(rng: &mut StdRng) -> Clip {
    let seconds = rng.random_range(0.060..0.085);
    let mut clip = silence(seconds);
    for _ in 0..(9000.0 * seconds) as usize {
        // Quickly there, and slowly gone.
        let at = seconds * rng.random::<f32>() * rng.random::<f32>();
        let size = 0.1 + size(rng).min(0.3);
        click(&mut clip, at, size, rng);
    }
    film(&mut clip);
    let rise = 0.006 * RATE;
    for (i, sample) in clip.iter_mut().enumerate() {
        *sample *= smooth(i as f32 / rise);
    }
    clip
}

fn snap(rng: &mut StdRng) -> Clip {
    let mut clip = silence(0.26);
    burst(&mut clip, 0.001, 1.0, rng);
    let second = rng.random_range(0.008..0.022);
    burst(&mut clip, second, 0.6, rng);
    for _ in 0..160 {
        let at = 0.2 * rng.random::<f32>().powi(2);
        let size = 0.8 * size(rng);
        click(&mut clip, at, size, rng);
    }
    film(&mut clip);
    // The cards inside give a jerk.
    knock(
        &mut clip,
        0.002,
        0.30,
        &[(230.0, 11.0), (410.0, 7.0), (760.0, 4.0)],
        rng,
    );
    clip
}

fn hiss(rng: &mut StdRng) -> Clip {
    let rub = Rub {
        seconds: rng.random_range(0.42..0.50),
        peak: 0.42,
        low: 1900.0,
        high: 3900.0,
        air: 0.30,
        grain: 0.5,
        body: 0.10,
    };
    rub.make(rng)
}

fn swish(rng: &mut StdRng) -> Clip {
    let low = rng.random_range(1300.0..1900.0);
    let rub = Rub {
        seconds: rng.random_range(0.095..0.165),
        peak: rng.random_range(0.24..0.36),
        low,
        high: low * rng.random_range(1.7..2.3),
        air: 0.20,
        grain: 0.45,
        body: 0.22,
    };
    rub.make(rng)
}

fn flick(rng: &mut StdRng) -> Clip {
    let rub = Rub {
        seconds: rng.random_range(0.07..0.10),
        peak: 0.3,
        low: 900.0,
        high: rng.random_range(1700.0..2300.0),
        air: 0.10,
        grain: 0.3,
        body: 0.35,
    };
    let mut clip = rub.make(rng);
    let mut at = rng.random_range(0.012..0.020);
    for loud in [1.0, 0.4] {
        knock(
            &mut clip,
            at,
            loud,
            &[(1150.0, 3.5), (2500.0, 1.8), (4900.0, 0.8)],
            rng,
        );
        at += rng.random_range(0.010..0.028);
    }
    clip
}

fn tap(rng: &mut StdRng) -> Clip {
    // The air under the card gives way first.
    let rub = Rub {
        seconds: rng.random_range(0.045..0.060),
        peak: 0.35,
        low: 800.0,
        high: rng.random_range(1300.0..2100.0),
        air: 0.10,
        grain: 0.2,
        body: 0.3,
    };
    let mut clip = rub.make(rng);
    clip.resize(samples(0.09), 0.0);
    let at = rng.random_range(0.014..0.020);
    let tones = [(210.0, 9.0), (420.0, 6.0), (1050.0, 3.0), (2300.0, 1.4)];
    knock(&mut clip, at, 0.55, &tones, rng);
    clip
}

fn glow() -> Clip {
    let mut clip = silence(2.2);
    for (partial, loud) in [
        (1.0, 1.0),
        (2.0, 0.42),
        (3.0, 0.15),
        (4.0, 0.07),
        (6.0, 0.03),
    ] {
        let fade = 0.42 / f32::sqrt(partial);
        // Each has a fainter one next to it, so that it shimmers.
        tone(&mut clip, 0.9985 * partial, loud, 0.10, fade);
        tone(&mut clip, 1.0015 * partial, 0.5 * loud, 0.10, fade);
    }
    clip
}

fn bell() -> Clip {
    let mut clip = silence(3.2);
    for (partial, loud, fade) in [
        (0.9994, 0.8, 0.85),
        (1.0006, 0.4, 0.85),
        (2.0, 0.20, 0.50),
        (3.0, 0.07, 0.30),
        // The metal itself, only for a moment.
        (4.02, 0.10, 0.26),
        (6.75, 0.035, 0.10),
        (9.2, 0.02, 0.05),
    ] {
        tone(&mut clip, partial, loud, 0.007, fade);
    }
    clip
}

fn breath(rng: &mut StdRng) -> Clip {
    let rub = Rub {
        seconds: 1.9,
        peak: 0.28,
        low: 2200.0,
        high: 4800.0,
        air: 0.35,
        grain: 0.12,
        body: 0.0,
    };
    rub.make(rng)
}

/// Two dry surfaces that slide over each other.
struct Rub {
    seconds: f32,
    /// When they are fastest, as a share of that time.
    peak: f32,
    /// The colour at both ends and at the fastest moment, in hertz.
    low: f32,
    high: f32,
    /// How much there is of what lies above that.
    air: f32,
    /// How uneven it is, from 0 to 1.
    grain: f32,
    /// How much of the card itself can be heard.
    body: f32,
}

impl Rub {
    fn make(&self, rng: &mut StdRng) -> Clip {
        let mut clip = silence(self.seconds);
        let [mut main, mut above, mut below, mut uneven] = [Filter(0.0, 0.0); 4];
        let end = (clip.len() - 1) as f32;
        for (i, sample) in clip.iter_mut().enumerate() {
            let share = i as f32 / end;
            // Off quickly, and slower and slower after that.
            let speed = if share < self.peak {
                smooth(share / self.peak)
            } else {
                smooth((1.0 - share) / (1.0 - self.peak))
            };
            let mut noise = || rng.random_range(-1.0..1.0);
            let hertz = self.low + (self.high - self.low) * speed;
            let bumps = noise();
            let hiss = main.split(bumps, hertz, 1.3).band
                + self.air * above.split(bumps, 2.3 * hertz, 1.4).band;
            let card = below.split(noise(), 600.0, 0.9).band;
            let wobble = uneven.split(noise(), 85.0, 1.0).low;
            let rough = (1.0 + 14.0 * self.grain * wobble).clamp(0.15, 2.0);
            *sample = (hiss * rough + 2.0 * self.body * card) * speed.powf(1.3);
        }
        clip
    }
}

/// How large a click is, from 0 to 1. Of a hundred, only a few can be told apart, and the
/// others are a faint fizz.
fn size(rng: &mut StdRng) -> f32 {
    const SMALL: f32 = 1e-4;
    const FALL: f32 = 1.6;
    let energy = SMALL * ((1.0 - rng.random::<f32>()).powf(-1.0 / (FALL - 1.0)) - 1.0);
    energy.min(1.0).sqrt()
}

/// A click that sets off others: the larger it is, the more. Most of them follow at once.
fn burst(clip: &mut [f32], at: f32, size: f32, rng: &mut StdRng) {
    click(clip, at, size, rng);
    for _ in 0..(18.0 * size) as usize {
        let later = 0.0005 * 90_f32.powf(rng.random());
        let smaller = size * decibels(-5.3 - 22.0 * rng.random::<f32>());
        click(clip, at + later, smaller, rng);
    }
}

/// A facet of the film snaps over and rings for a moment. Large ones sound lower.
fn click(clip: &mut [f32], at: f32, size: f32, rng: &mut StdRng) {
    let start = samples(at);
    let lowest = 2300.0 - 1200.0 * size;
    for _ in 0..5 {
        let hertz = lowest * 6.0_f32.powf(rng.random());
        let fade = rng.random_range(0.25..1.1) * (3000.0 / hertz).sqrt();
        let loud = size * rng.random_range(-1.0..1.0) * (3000.0 / hertz).powf(0.2);
        ring(clip, start, loud, hertz, fade * 1e-3);
    }
}

/// What a sheet of film does to all that happens in it: it is too small and too light to give
/// off low tones.
fn film(clip: &mut [f32]) {
    let [mut low, mut high] = [Filter(0.0, 0.0); 2];
    for sample in clip {
        let above = low.split(*sample, 1000.0, 1.4).high;
        *sample = high.split(above, 13_000.0, 1.4).low;
    }
}

/// Something light is struck. For each of its tones, their pitch in hertz and for how many
/// milliseconds they last.
fn knock(clip: &mut [f32], at: f32, loud: f32, tones: &[(f32, f32)], rng: &mut StdRng) {
    for (hertz, fade) in tones {
        let hertz = hertz * rng.random_range(0.85..1.18);
        let loud = loud * rng.random_range(0.6..1.0);
        ring(clip, samples(at), loud, hertz, fade * 1e-3);
    }
}

/// Adds a wave that dies away.
fn ring(clip: &mut [f32], start: usize, loud: f32, hertz: f32, fade: f32) {
    let heard = clip.iter_mut().skip(start).take(samples(7.0 * fade));
    for (sample, wave) in heard.zip(wave(hertz, fade)) {
        *sample += loud * wave;
    }
}

/// Adds a tone that swells in `rise` seconds, and then dies away. Its `partial` says how many
/// times the pitch of the clip it is.
fn tone(clip: &mut [f32], partial: f32, loud: f32, rise: f32, fade: f32) {
    let long = clip.len() as f32 / RATE;
    for (i, (sample, wave)) in clip.iter_mut().zip(wave(PITCH * partial, fade)).enumerate() {
        let time = i as f32 / RATE;
        // At the end, not even a faint rest may break off.
        *sample += loud * smooth(time / rise) * smooth((long - time) / 1.2) * wave;
    }
}

/// A wave that dies away: after `fade` seconds, a third of it is left. Each sample follows from
/// the two before it, which is much quicker than asking for the sine every time.
fn wave(hertz: f32, fade: f32) -> impl Iterator<Item = f32> {
    let turn = f64::from(TAU * hertz / RATE);
    let keep = (-1.0 / f64::from(fade * RATE)).exp();
    let (one, two) = (2.0 * keep * turn.cos(), keep * keep);
    let (mut now, mut next) = (0.0, keep * turn.sin());
    std::iter::repeat_with(move || {
        let sample = now;
        (now, next) = (next, one * next - two * now);
        sample as f32
    })
}

/// Splits a sound at a frequency. The two numbers are what it remembers.
#[derive(Clone, Copy)]
struct Filter(f32, f32);

struct Split {
    low: f32,
    band: f32,
    high: f32,
}

impl Filter {
    /// The lower `damping` is, the narrower the band. With 1.4 nothing is stressed.
    fn split(&mut self, sample: f32, hertz: f32, damping: f32) -> Split {
        let step = (PI * hertz.min(0.45 * RATE) / RATE).tan();
        let high = (sample - (damping + step) * self.0 - self.1) / (1.0 + step * (damping + step));
        let band = step * high + self.0;
        let low = step * band + self.1;
        *self = Self(step * high + band, step * band + low);
        Split { low, band, high }
    }
}

/// How loud the loudest 50 ms of every clip are.
pub const LOUD: f32 = 0.1;
/// No sample is larger than this. Single clicks are short, so they can be far above the rest.
pub const PEAK: f32 = 1.5;

/// Makes all clips equally loud, and lets them end in silence.
fn finish(mut clip: Clip) -> Clip {
    let peak = clip.iter().fold(0.0_f32, |most, x| x.abs().max(most));
    let gain = (LOUD / loudest(&clip)).min(PEAK / peak);
    let (end, tail) = (clip.len() - 1, 0.006 * RATE);
    for (i, sample) in clip.iter_mut().enumerate() {
        *sample *= gain * smooth((end - i) as f32 / tail);
    }
    clip
}

/// The root mean square of the loudest 50 ms.
fn loudest(clip: &[f32]) -> f32 {
    let window = samples(0.05);
    let (mut sum, mut most) = (0.0, 0.0_f32);
    for (i, &sample) in clip.iter().enumerate() {
        sum += sample * sample;
        if i >= window {
            sum -= clip[i - window] * clip[i - window];
        }
        most = most.max(sum);
    }
    (most / window as f32).sqrt()
}

fn silence(seconds: f32) -> Clip {
    vec![0.0; samples(seconds)]
}

fn samples(seconds: f32) -> usize {
    (seconds * RATE) as usize
}

/// How much louder something is with that many decibels more.
pub fn decibels(more: f32) -> f32 {
    10_f32.powf(more / 20.0)
}

fn smooth(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}
