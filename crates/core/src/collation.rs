use rand::{Rng, RngExt as _, seq::index::sample};
use serde::{Deserialize, Serialize};

/// How cards get from a print sheet into a pack.
///
/// Whichever it is, every position is equally likely to be drawn. What differs is which
/// cards turn up together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Collation {
    /// The order is not public, so any positions can share a pack. None repeats, unless the
    /// sheet has too few.
    Shuffled,
    /// Cards come off the sheet in the order in which they are printed on it, row by row, and
    /// after the last follows the first again. A pack is a run of neighbours. This is how packs
    /// have been filled in the USA since the nineties, as worked out by The Collation Project
    /// (<https://www.lethe.xyz/mtg/collation/sequential-collation.html>).
    Sequential,
    /// Every two positions, starting with the first, are a pair printed side by side.
    /// The order of the pairs is not public. A pack is a run of neighbours, so three cards
    /// always hold one whole pair and half of another.
    Paired,
    /// The method used for Magic's first sets, as worked out by The Collation Project
    /// (<https://www.lethe.xyz/mtg/collation/striped-collation.html>).
    ///
    /// The cut sheet is stacked by column and fed to a hopper. It takes a strip of a few
    /// cards going up a column, then the same rows of the next column to the left. After
    /// the last column it picks a new width and starts again at the right, one row further
    /// up. A pack is a run of cards out of that stream.
    Striped {
        columns: usize,
        /// The narrowest and the widest strip seen. How often each width is used is not
        /// known, so they are equal here.
        strips: (usize, usize),
    },
}

impl Collation {
    /// Picks `count` positions from a sheet of `len`.
    pub(crate) fn draw(self, len: usize, count: usize, rng: &mut impl Rng) -> Vec<usize> {
        match self {
            Self::Shuffled => {
                let sheets = count.div_ceil(len);
                let cards = sample(rng, sheets * len, count).into_iter();
                cards.map(|card| card % len).collect()
            }
            Self::Sequential => {
                let first = rng.random_range(0..len);
                (first..first + count).map(|card| card % len).collect()
            }
            Self::Paired => {
                let skipped = rng.random_range(0..2);
                let pairs = sample(rng, len / 2, (skipped + count).div_ceil(2));
                let line = pairs.into_iter().flat_map(|pair| [2 * pair, 2 * pair + 1]);
                line.skip(skipped).take(count).collect()
            }
            Self::Striped { columns, strips } => Hopper::new(len / columns, columns, strips, rng)
                .take(count)
                .collect(),
        }
    }
}

/// An endless stream of positions from a striped sheet.
struct Hopper<'a, R> {
    rows: usize,
    columns: usize,
    strips: (usize, usize),
    /// Lowest row of the current strip, counting down from the top of the sheet.
    bottom: usize,
    width: usize,
    /// Cards already taken from the current strip.
    taken: usize,
    rng: &'a mut R,
}

impl<'a, R: Rng> Hopper<'a, R> {
    /// Joins the stream at a random moment, since a pack can start anywhere in it.
    fn new(rows: usize, columns: usize, strips: (usize, usize), rng: &'a mut R) -> Self {
        // A wide strip lasts longer, so a random moment is more likely to land in one.
        let (narrowest, widest) = strips;
        let mut moment = rng.random_range(0..(narrowest..=widest).sum());
        let mut width = narrowest;
        while moment >= width {
            moment -= width;
            width += 1;
        }
        Self {
            rows,
            columns,
            strips,
            bottom: rng.random_range(0..rows),
            width,
            taken: rng.random_range(0..width * columns),
            rng,
        }
    }
}

impl<R: Rng> Iterator for Hopper<'_, R> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.taken == self.width * self.columns {
            self.bottom = (self.bottom + self.rows - self.width) % self.rows;
            self.width = self.rng.random_range(self.strips.0..=self.strips.1);
            self.taken = 0;
        }
        let column = self.columns - 1 - self.taken / self.width;
        let row = (self.bottom + self.rows - self.taken % self.width) % self.rows;
        self.taken += 1;
        Some(row * self.columns + column)
    }
}

#[cfg(test)]
mod tests {
    use rand::{SeedableRng as _, rngs::StdRng};

    use super::*;

    const SIDE: usize = 11;
    /// The strips of Alpha and of Arabian Nights.
    const STRIPS: [(usize, usize); 2] = [(2, 5), (3, 4)];

    fn striped(strips: (usize, usize)) -> Collation {
        Collation::Striped {
            columns: SIDE,
            strips,
        }
    }

    /// The Collation Project's rule for which card can follow which.
    #[test]
    fn striped_neighbours_follow_the_observed_pattern() {
        for strips in STRIPS {
            let mut rng = StdRng::seed_from_u64(1);
            let hopper = Hopper::new(SIDE, SIDE, strips, &mut rng);
            let stream: Vec<_> = hopper.take(50_000).collect();
            for pair in stream.windows(2) {
                let (row, column) = (pair[0] / SIDE, pair[0] % SIDE);
                let (next_row, next_column) = (pair[1] / SIDE, pair[1] % SIDE);
                let above = (row + SIDE - 1) % SIDE;
                let same_column = next_column == column && next_row == above;
                let next_strip = if column == 0 {
                    next_column == SIDE - 1 && next_row == above
                } else {
                    let below = (next_row + SIDE - row) % SIDE;
                    next_column == column - 1 && (strips.0 - 1..strips.1).contains(&below)
                };
                assert!(same_column || next_strip, "{pair:?} with {strips:?}");
            }
        }
    }

    #[test]
    fn striped_packs_never_repeat_a_position() {
        for strips in STRIPS {
            let mut rng = StdRng::seed_from_u64(2);
            for _ in 0..20_000 {
                let mut cards = striped(strips).draw(SIDE * SIDE, 11, &mut rng);
                cards.sort_unstable();
                cards.dedup();
                assert_eq!(cards.len(), 11);
            }
        }
    }

    #[test]
    fn a_sheet_can_have_fewer_cards_than_are_drawn() {
        let mut rng = StdRng::seed_from_u64(4);
        assert_eq!(Collation::Shuffled.draw(1, 2, &mut rng), [0, 0]);
        let mut cards = Collation::Shuffled.draw(2, 4, &mut rng);
        cards.sort_unstable();
        assert_eq!(cards, [0, 0, 1, 1]);
    }

    #[test]
    fn a_run_goes_on_from_its_end_to_its_start() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut around_the_end = 0;
        for _ in 0..1_000 {
            let cards = Collation::Sequential.draw(50, 5, &mut rng);
            for pair in cards.windows(2) {
                assert_eq!((pair[0] + 1) % 50, pair[1], "{cards:?}");
            }
            around_the_end += usize::from(cards[0] > cards[4]);
        }
        assert!((40..120).contains(&around_the_end), "{around_the_end}");
    }

    #[test]
    fn three_paired_cards_are_a_whole_pair_and_a_half() {
        let mut rng = StdRng::seed_from_u64(6);
        let mut whole_first = 0;
        for _ in 0..1_000 {
            let cards = Collation::Paired.draw(76, 3, &mut rng);
            let pairs: Vec<_> = cards.iter().map(|card| card / 2).collect();
            assert_ne!(pairs[0], pairs[2], "{cards:?}");
            assert!(pairs[0] == pairs[1] || pairs[1] == pairs[2], "{cards:?}");
            whole_first += usize::from(pairs[0] == pairs[1]);
        }
        assert!((400..600).contains(&whole_first));
    }

    #[test]
    fn every_position_is_equally_likely() {
        for collation in [
            Collation::Shuffled,
            Collation::Sequential,
            Collation::Paired,
            striped(STRIPS[0]),
            striped(STRIPS[1]),
        ] {
            let mut rng = StdRng::seed_from_u64(3);
            // One more than an odd sheet has, so that pairs come out even.
            let mut seen = [0_u32; SIDE * (SIDE + 1)];
            let packs = 60_000;
            for _ in 0..packs {
                for position in collation.draw(seen.len(), 3, &mut rng) {
                    seen[position] += 1;
                }
            }
            let expected = f64::from(packs) * 3.0 / seen.len() as f64;
            for (position, &count) in seen.iter().enumerate() {
                let off = (f64::from(count) - expected) / expected.sqrt();
                assert!(off.abs() < 5.0, "{collation:?} {position}: {off:.1} sigma");
            }
        }
    }
}
