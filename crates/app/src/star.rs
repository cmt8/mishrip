//! The star that tells a foil from a plain card.
//!
//! In the line above the artist, foils have a star between the letters of the set and of the
//! language, and plain cards a dot. Scryfall has one picture for both, with the dot. A star
//! takes up exactly as much room, so nothing else on the card differs.

use std::f32::consts::TAU;

use eframe::egui::{Color32, ColorImage, Vec2, vec2};

/// The only size in which Scryfall's pictures come.
const SIZE: [usize; 2] = [672, 936];
/// Where the middle of the dot can be. That depends on the letters to its left.
const COLUMNS: std::ops::Range<usize> = 80..96;
const ROWS: std::ops::Range<usize> = 896..903;
/// This far from its middle there is nothing left of the dot.
const CLEAR: usize = 4;

/// From the middle of the star to its five tips and to the notches in between, measured on
/// cards that only exist as foils.
const TIP: f32 = 6.4;
const NOTCH: f32 = 0.40 * TIP;
/// Its middle is a little higher than that of the dot.
const RAISED: f32 = 0.85;

/// Turns the dot into a star. Leaves pictures alone that have none.
pub fn stamp(picture: &mut ColorImage) {
    if picture.resolution() != SIZE {
        return;
    }
    let Some((x, y)) = find_dot(picture) else {
        return;
    };
    let dot = middle(picture, x, y);
    let ink = picture[(x, y)];
    for row in y + 1 - CLEAR..y + CLEAR {
        let (left, right) = (picture[(x - CLEAR, row)], picture[(x + CLEAR, row)]);
        for step in 1..2 * CLEAR {
            let share = step as f32 / (2 * CLEAR) as f32;
            picture[(x - CLEAR + step, row)] = left.lerp_to_gamma(right, share);
        }
    }
    let star = dot - vec2(0.0, RAISED);
    let reach = TIP.ceil() as usize + 1;
    for row in y - reach..=y + reach {
        for column in x - reach..=x + reach {
            let share = covered(vec2(column as f32, row as f32) - star);
            let pixel = &mut picture[(column, row)];
            *pixel = pixel.lerp_to_gamma(ink, share);
        }
    }
}

fn light(colour: Color32) -> f32 {
    f32::from(colour.r()) + f32::from(colour.g()) + f32::from(colour.b())
}

/// The pixel in the middle of something small and bright that has nothing next to it.
fn find_dot(picture: &ColorImage) -> Option<(usize, usize)> {
    let mut found = None;
    let mut best = 0.0;
    for (x, y) in ROWS.flat_map(|y| COLUMNS.map(move |x| (x, y))) {
        let inside = (0..9).map(|i| light(picture[(x + i % 3 - 1, y + i / 3 - 1)]));
        let inside = inside.fold(f32::MAX, f32::min);
        let (mut darkest, mut brightest) = (f32::MAX, 0.0_f32);
        for i in 0..=2 * CLEAR {
            let (left, top) = (x - CLEAR, y - CLEAR);
            let (right, bottom) = (x + CLEAR, y + CLEAR);
            for at in [
                (left + i, top),
                (left + i, bottom),
                (left, top + i),
                (right, top + i),
            ] {
                darkest = darkest.min(light(picture[at]));
                brightest = brightest.max(light(picture[at]));
            }
        }
        // Around letters and blurred stars it is bright in some places and dark in others.
        let ahead = inside - brightest;
        if ahead > best && ahead > 120.0 && ahead > 0.5 * (inside - darkest) {
            best = ahead;
            found = Some((x, y));
        }
    }
    found
}

/// The middle of the dot, more exactly than in whole pixels.
fn middle(picture: &ColorImage, x: usize, y: usize) -> Vec2 {
    let mut sum = Vec2::ZERO;
    let mut total = 0.0;
    for row in y + 1 - CLEAR..y + CLEAR {
        let around = light(picture[(x - CLEAR, row)]).max(light(picture[(x + CLEAR, row)]));
        for column in x + 1 - CLEAR..x + CLEAR {
            let ahead = (light(picture[(column, row)]) - around).max(0.0);
            sum += ahead * vec2(column as f32 + 0.5, row as f32 + 0.5);
            total += ahead;
        }
    }
    sum / total
}

/// How much of a pixel the star covers. `corner` is from its middle to the pixel's upper left.
fn covered(corner: Vec2) -> f32 {
    const FINE: usize = 6;
    let inside = (0..FINE * FINE).filter(|i| {
        let step = vec2((i % FINE) as f32 + 0.5, (i / FINE) as f32 + 0.5);
        is_inside(corner + step / FINE as f32)
    });
    inside.count() as f32 / (FINE * FINE) as f32
}

fn is_inside(at: Vec2) -> bool {
    // All ten halves of its points are alike: from a tip, a straight edge goes to a notch.
    const HALF: f32 = TAU / 10.0;
    let from_tip = at.x.atan2(-at.y).rem_euclid(2.0 * HALF);
    let at = at.length() * Vec2::angled(from_tip.min(2.0 * HALF - from_tip));
    let edge = NOTCH * Vec2::angled(HALF) - vec2(TIP, 0.0);
    let way = at - vec2(TIP, 0.0);
    edge.x * way.y - edge.y * way.x > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Color32 = Color32::from_gray(250);

    /// "TDM • EN" where it is on a card, with blocks for the letters next to the dot.
    fn card(paper: Color32, dot: bool) -> ColorImage {
        let mut card = ColorImage::filled(SIZE, paper);
        for y in 893..905 {
            for x in (76..79).chain(97..99) {
                card[(x, y)] = INK;
            }
        }
        for y in 890..910 {
            for x in 80..98 {
                let off = vec2(x as f32 + 0.5 - 89.0, y as f32 + 0.5 - 899.5).length();
                if dot {
                    let share = (3.1 - off).clamp(0.0, 1.0);
                    card[(x, y)] = card[(x, y)].lerp_to_gamma(INK, share);
                }
            }
        }
        card
    }

    #[test]
    fn a_dot_becomes_a_star() {
        for paper in [Color32::BLACK, Color32::from_rgb(110, 150, 140)] {
            let before = card(paper, true);
            let mut after = before.clone();
            stamp(&mut after);
            let (ink, blank) = (light(INK), light(paper));
            let share = |x, y| (light(after[(x, y)]) - blank) / (ink - blank);
            for (x, y) in [
                (88, 894),
                (84, 897),
                (93, 897),
                (88, 899),
                (86, 901),
                (91, 901),
            ] {
                assert!(share(x, y) > 0.4, "{x}, {y} is not part of a star");
            }
            for (x, y) in [(84, 893), (93, 893), (83, 900), (94, 900), (88, 904)] {
                assert!(share(x, y) < 0.05, "{x}, {y} is not next to a star");
            }
            for y in 0..SIZE[1] {
                for x in 0..SIZE[0] {
                    let near = (81..97).contains(&x) && (891..907).contains(&y);
                    assert!(near || after[(x, y)] == before[(x, y)], "{x}, {y} differs");
                }
            }
            let once = after.clone();
            stamp(&mut after);
            assert_eq!(after, once, "a star is no dot");
        }
    }

    #[test]
    fn pictures_without_a_dot_stay_as_they_are() {
        for before in [
            card(Color32::BLACK, false),
            ColorImage::filled([2, 3], Color32::GRAY),
        ] {
            let mut after = before.clone();
            stamp(&mut after);
            assert_eq!(after, before);
        }
    }
}
