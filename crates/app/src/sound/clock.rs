//! Keeps the clock of the game and that of the sound together.

/// Tells when something that happens in the game is due in the sound. All times are in seconds.
///
/// The system asks for sound in stretches, so its clock goes in jumps, and they are not even. A
/// quick rip, which gets new clicks with every frame, would flutter in time with them.
#[derive(Default)]
pub struct Clock {
    /// How far the clock of the sound is ahead of the other, on average.
    ahead: Option<f64>,
}

impl Clock {
    /// Farther apart than this, one of them has stood still.
    const APART: f64 = 0.1;

    /// Call this often, with what both show now.
    pub fn compare(&mut self, game: f64, sound: f64) {
        let now = sound - game;
        self.ahead = Some(match self.ahead {
            Some(ahead) if (now - ahead).abs() < Self::APART => ahead + 0.1 * (now - ahead),
            _ => now,
        });
    }

    /// What the clock of the sound shows when the other one shows this.
    pub fn sound(&self, game: f64) -> f64 {
        game + self.ahead.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_jumps_are_smoothed() {
        let mut clock = Clock::default();
        let show = |game: f64| {
            // It goes on by 21 ms at a time, and a little early or late.
            let jumps = (game / 0.021).floor();
            7.0 + 0.021 * jumps + 0.002 * (jumps * 2.4).sin()
        };
        let mut late = Vec::new();
        for frame in 0..600 {
            let game = f64::from(frame) / 60.0;
            clock.compare(game, show(game));
            late.push(clock.sound(game) - game);
        }
        let settled = &late[100..];
        let most = settled.iter().fold(f64::MIN, |a, &b| a.max(b));
        let least = settled.iter().fold(f64::MAX, |a, &b| a.min(b));
        assert!(most - least < 0.006, "{least} to {most}");
    }

    #[test]
    fn a_clock_that_stood_still_is_followed_at_once() {
        let mut clock = Clock::default();
        clock.compare(1.0, 1.0);
        clock.compare(60.0, 2.0);
        assert_eq!(clock.sound(60.5), 2.5);
    }
}
