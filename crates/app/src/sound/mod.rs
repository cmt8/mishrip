//! What a pack sounds like.
//!
//! There are no recordings: `clips` makes every sound when the game starts, `score` decides what
//! is heard when, and all of it sounds in the same `room`.

mod clips;
mod clock;
#[cfg(not(target_arch = "wasm32"))]
mod mixer;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod room;
mod score;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use native::Player;
use rand::rngs::StdRng;
#[cfg(target_arch = "wasm32")]
use web::Player;

pub use score::Noise;
use score::{Cue, Score};

use crate::keep;

pub struct Sound {
    muted: bool,
    /// The game is not in front.
    paused: bool,
    score: Score,
    /// Tests have none.
    player: Option<Player>,
}

impl Sound {
    /// Plays through the loudspeakers, unless the player has turned that off.
    pub fn new() -> Self {
        let muted = keep::setting("sound").is_some_and(|sound| sound.trim() == "off");
        Self::with(muted, Some(Player::new(!muted)))
    }

    /// Never makes a noise, and does not remember whether it is muted.
    #[cfg_attr(not(test), expect(dead_code, reason = "only tests are silent"))]
    pub fn silent() -> Self {
        Self::with(true, None)
    }

    fn with(muted: bool, player: Option<Player>) -> Self {
        Self {
            muted,
            paused: false,
            score: Score::new(rand::make_rng::<StdRng>()),
            player,
        }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Turns the sound on or off, and remembers it.
    pub fn mute(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(player) = &mut self.player {
            if muted {
                player.hush();
            } else {
                player.wake();
            }
            keep::set("sound", if muted { "off" } else { "on" });
        }
    }

    /// Keeps quiet for as long as the game is not in front, and lets the sound card sleep.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pause(&mut self, paused: bool) {
        if paused
            && !self.paused
            && let Some(player) = &mut self.player
        {
            player.sleep();
        }
        self.paused = paused;
    }

    pub fn play(&mut self, noise: Noise) {
        if !self.muted && !self.paused {
            let cues = self.score.noise(noise);
            self.send(cues);
        }
    }

    /// Call in every frame in which a pack is being torn. `tear` is how far, from 0 to 1, and
    /// `speed` how fast that goes, per second. Falling back counts as well.
    pub fn tear(&mut self, tear: f32, speed: f32, from_right: bool) {
        if self.muted || self.paused {
            self.score.skip(tear);
        } else {
            let cues = self.score.tear(tear, speed, from_right);
            self.send(cues);
        }
    }

    fn send(&mut self, cues: Vec<Cue>) {
        if let Some(player) = &mut self.player
            && !cues.is_empty()
        {
            player.play(cues);
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc;

    use rand::SeedableRng as _;

    use super::clips::{Clip, Kind, LOUD, PEAK, RATE, all, make};
    use super::mixer::Mixer;
    use super::native::Order;
    use super::room::{TOP, soft};
    use super::*;

    const NOISES: [Noise; 9] = [
        Noise::Pick,
        Noise::TornOff,
        Noise::Unwrap,
        Noise::Slide,
        Noise::Flip,
        Noise::Deal(1),
        Noise::Deal(14),
        Noise::Rare,
        Noise::Treasure,
    ];

    fn score() -> Score {
        Score::new(StdRng::seed_from_u64(5))
    }

    fn clips() -> Arc<[Clip]> {
        all().map(|(kind, variant)| make(kind, variant)).collect()
    }

    fn mixer() -> Mixer {
        Mixer::new(clips(), RATE)
    }

    fn listen(mixer: &mut Mixer, seconds: f32) -> Vec<[f32; 2]> {
        (0..(seconds * RATE) as usize)
            .map(|_| mixer.next())
            .collect()
    }

    fn loudest(heard: &[[f32; 2]]) -> f32 {
        heard
            .iter()
            .flatten()
            .fold(0.0, |most, x| x.abs().max(most))
    }

    #[test]
    fn clips_start_and_end_in_silence() {
        for (i, (kind, variant)) in all().enumerate() {
            let clip = make(kind, variant);
            assert_eq!(kind.first() + variant, i);
            assert!(clip.iter().all(|sample| sample.is_finite()));
            let most = clip.iter().fold(0.0_f32, |most, x| x.abs().max(most));
            assert!((LOUD..=PEAK).contains(&most), "{kind:?} {variant}: {most}");
            let (first, last) = (clip[0].abs(), clip[clip.len() - 1].abs());
            assert!(first.max(last) < 0.001, "{kind:?} {variant}");
        }
    }

    #[test]
    fn every_noise_can_be_heard_but_is_never_too_loud() {
        for noise in NOISES {
            let mut mixer = mixer();
            for cue in score().noise(noise) {
                mixer.add(cue);
            }
            let heard = listen(&mut mixer, 5.0);
            assert!((0.01..TOP).contains(&loudest(&heard)), "{noise:?}");
            // Then there is silence, and nothing goes on for ever.
            assert_eq!(heard[heard.len() - 1], [0.0; 2], "{noise:?}");
        }
    }

    #[test]
    fn everything_at_once_does_not_clip() {
        let (mut mixer, mut score) = (mixer(), score());
        for noise in NOISES.repeat(4) {
            for cue in score.noise(noise) {
                mixer.add(cue);
            }
        }
        let most = loudest(&listen(&mut mixer, 1.0));
        assert!((0.5..=TOP).contains(&most), "{most}");
        assert_eq!(soft(100.0), TOP);
        assert_eq!(soft(-0.2), -0.2);
    }

    #[test]
    fn no_noise_is_heard_twice() {
        let mut score = score();
        for noise in NOISES {
            assert_ne!(score.noise(noise), score.noise(noise), "{noise:?}");
        }
    }

    #[test]
    fn dealing_puts_down_one_card_after_the_other() {
        let first_tap = Kind::Tap.first();
        let taps = |cards| {
            let cues = score().noise(Noise::Deal(cards)).into_iter();
            let is_tap = |cue: &Cue| (first_tap..first_tap + Kind::Tap.count()).contains(&cue.clip);
            cues.filter(is_tap).map(|cue| cue.delay).collect::<Vec<_>>()
        };
        assert_eq!(taps(3).len(), 3);
        let many = taps(14);
        assert_eq!(many.len(), 14);
        assert!((0.55..0.65).contains(&many[13]), "{many:?}");
    }

    /// How many clips are heard while a pack is torn open in so many seconds.
    fn torn_in(score: &mut Score, seconds: f32) -> usize {
        let frames = (60.0 * seconds) as usize;
        let tear = |i: usize| i as f32 / frames as f32;
        (0..=frames)
            .map(|i| score.tear(tear(i), 1.0 / seconds, false).len())
            .sum()
    }

    #[test]
    fn tearing_follows_the_hand() {
        let mut score = score();
        // The film gives way as often as there is film, and quick hands hear more than that.
        let slow = torn_in(&mut score, 4.0);
        assert!((60..=80).contains(&slow), "{slow}");
        // At rest there is nothing.
        assert_eq!(score.tear(1.0, 0.0, false), []);
        score.noise(Noise::Pick);
        assert!(torn_in(&mut score, 0.3) > slow + 10);
        // Falling back is not silent either.
        assert_ne!(score.tear(0.8, 0.0, false), []);
        // The next pack is closed, which is not the same as falling back.
        assert_eq!(score.tear(0.0, 0.0, false), []);
    }

    #[test]
    fn tears_are_heard_where_they_are() {
        let place = |tear: f32, from_right| {
            let mut score = score();
            score.skip(tear - 0.1);
            score.tear(tear, 1.0, from_right)[0].pan
        };
        assert!(place(0.1, false) < -0.1 && place(1.0, false) > 0.1);
        assert!(place(0.1, true) > 0.1 && place(1.0, true) < -0.1);
    }

    #[test]
    fn whoever_turns_the_sound_off_hears_no_rest_of_it() {
        let mut mixer = mixer();
        let mut score = score();
        for cue in score.noise(Noise::Treasure) {
            mixer.add(cue);
        }
        listen(&mut mixer, 0.5);
        mixer.hush();
        let heard = listen(&mut mixer, 0.02);
        assert!(loudest(&heard[..100]) > 0.01);
        assert_eq!(loudest(&heard[500..]), 0.0);
        // And it works again right after that.
        for cue in score.noise(Noise::Slide) {
            mixer.add(cue);
        }
        assert!(loudest(&listen(&mut mixer, 0.2)) > 0.01);
    }

    #[test]
    fn nothing_is_played_while_muted() {
        let (sender, orders) = mpsc::channel();
        let mut sound = Sound::with(true, Some(Player::told(sender)));
        sound.play(Noise::Pick);
        for i in 0..=5 {
            sound.tear(0.1 * i as f32, 1.0, false);
        }
        assert!(orders.try_recv().is_err());
        // What has been torn so far is not heard later.
        sound.muted = false;
        sound.tear(0.5, 1.0, false);
        assert!(orders.try_recv().is_err());
        sound.play(Noise::Slide);
        assert!(matches!(orders.try_recv(), Ok(Order::Play(cues, _)) if !cues.is_empty()));
    }

    #[test]
    fn the_sound_card_sleeps_while_the_game_is_not_in_front() {
        let (sender, orders) = mpsc::channel();
        let mut sound = Sound::with(false, Some(Player::told(sender)));
        sound.play(Noise::Pick);
        // It is told so in every frame, and may be in the middle of a rip.
        for tear in [0.2, 0.4] {
            sound.pause(true);
            sound.tear(tear, 1.0, false);
            sound.play(Noise::Unwrap);
        }
        sound.pause(false);
        sound.play(Noise::Slide);
        let orders: Vec<_> = orders.try_iter().collect();
        let [Order::Play(..), Order::Sleep, Order::Play(..)] = &orders[..] else {
            panic!("{orders:?}");
        };
    }
}
