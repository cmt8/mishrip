//! The light spot that makes a Desert from Arabian Nights the "mirage" or "campfire" one.
//!
//! Two of the eleven Deserts on the print sheet have a small white oval on the slope of the hill
//! in the background. Scryfall only has a picture without it.

use eframe::egui::{Color32, ColorImage, Vec2, vec2};

use crate::star::{SIZE, covered};

/// All of it was measured on a photo of the card that was laid over Scryfall's picture.
const MIDDLE: Vec2 = vec2(308.7, 345.8);
/// Half of its length and half of its width.
const RADII: Vec2 = vec2(5.2, 3.2);
/// Its right end is a little higher.
const SLOPE: f32 = -0.25;
/// How wide the darker rim around it is.
const RIM: f32 = 1.2;

/// The paper, where no ink is on it.
const PAPER: Color32 = Color32::from_rgb(252, 246, 238);
const EDGE: Color32 = Color32::from_rgb(92, 48, 30);

/// Paints the spot into a picture of the ordinary Desert.
pub fn stamp(picture: &mut ColorImage) {
    if picture.resolution() != SIZE {
        return;
    }
    let along = Vec2::angled(SLOPE);
    let within = |at: Vec2, radii: Vec2| {
        let at = vec2(at.dot(along), at.dot(along.rot90()));
        (at / radii).length_sq() < 1.0
    };
    let reach = RADII.x + RIM + 1.0;
    let columns = (MIDDLE.x - reach) as usize..=(MIDDLE.x + reach) as usize;
    let rows = (MIDDLE.y - reach) as usize..=(MIDDLE.y + reach) as usize;
    for (x, y) in rows.flat_map(|y| columns.clone().map(move |x| (x, y))) {
        let corner = vec2(x as f32, y as f32) - MIDDLE;
        let whole = covered(corner, |at| within(at, RADII + Vec2::splat(RIM)));
        let spot = covered(corner, |at| within(at, RADII));
        let pixel = &mut picture[(x, y)];
        *pixel = pixel.lerp_to_gamma(EDGE, 0.45 * whole);
        *pixel = pixel.lerp_to_gamma(PAPER, spot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_spot_with_a_dark_rim_appears_on_the_slope() {
        let hill = Color32::from_rgb(190, 140, 100);
        let plain = ColorImage::filled(SIZE, hill);
        let mut picture = plain.clone();
        stamp(&mut picture);
        assert_eq!(picture[(308, 345)], PAPER);
        let light = |colour: Color32| colour.r();
        assert!(light(picture[(308, 341)]) < light(hill) - 20);

        let changed = |(x, y): (usize, usize)| picture[(x, y)] != plain[(x, y)];
        let all = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| (x, y)));
        let (mut across, mut down) = (Vec::new(), Vec::new());
        for (x, y) in all.filter(|&at| changed(at)) {
            across.push(x);
            down.push(y);
        }
        let extent = |of: &[usize]| of.iter().max().unwrap() + 1 - of.iter().min().unwrap();
        assert_eq!((extent(&across), extent(&down)), (13, 10));
    }

    #[test]
    fn other_sizes_are_left_alone() {
        let plain = ColorImage::filled([336, 468], Color32::BROWN);
        let mut picture = plain.clone();
        stamp(&mut picture);
        assert_eq!(picture, plain);
    }
}
