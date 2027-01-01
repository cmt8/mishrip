//! The plate with the number on a serialized card.
//!
//! It says which of how many copies a card is. Scryfall has one picture for all of them, with
//! "XXX" on the plate, or with the number of the copy that was photographed. So the plate is
//! painted again right on top of itself, with the number of the card that was pulled. The shader
//! then makes everything light on it look like metal that was stamped on the card.

use std::ops::Range;

use eframe::egui::{Color32, ColorImage, Rect, Rgba, Vec2, pos2, vec2};

use crate::images;
use crate::star::{SIZE, covered};

/// Where the upper left corner of a plate can be, measured in the middle of its rim.
const COLUMNS: Range<usize> = 24..110;
const ROWS: Range<usize> = 380..830;
/// How wide it can be, and its height as a share of that.
const WIDTHS: Range<usize> = 140..165;
const TALL: f32 = 0.283;
/// What a plate gets at least when it is compared with the pattern. The faintest one has 84.
const ALIKE: f32 = 65.0;

/// The rim on a scan is about four pixels wide for a 39-pixel field. Its inner edge
/// includes the transition to the dark field, so allow a little extra to cover it.
const RIM: f32 = 0.112;
/// Radius of the corners inside the rim. The outer radius is 42% of the half-height,
/// as in outside_plate in card.frag.
const CORNER: f32 = 0.145;
/// The slash between the two numbers, in heights of the field.
const SLASH_LEANS: f32 = 0.34;
const SLASH_WIDE: f32 = 0.060;
/// The middles of the two numbers, in widths of the plate, and how high they are.
const NUMBERS: [f32; 2] = [0.25, 0.75];
const FIGURES: f32 = 0.50;
/// Between two figures of a number, in heights of a figure.
const SPACE: f32 = 0.12;

/// All plates are stamped in gold or in silver, which can be nearly white.
const GOLD: Color32 = Color32::from_rgb(242, 195, 72);
/// How light silver is at least. Some photos are rather dark, but numbers have to be easy to read.
const SILVER: u8 = 214;

/// Paints the number on the plate, "12 of 500" for example. Returns where the plate is, or
/// nothing if there is none on the picture.
pub fn stamp(picture: &mut ColorImage, number: (u32, u32)) -> Option<Rect> {
    let [width, height] = picture.resolution();
    let scale = vec2(
        width as f32 / SIZE[0] as f32,
        height as f32 / SIZE[1] as f32,
    );
    if scale.min_elem() < 1.0 || (scale.x / scale.y - 1.0).abs() > 0.02 {
        return None;
    }
    // Match at the scale the pattern was measured at. Only the search uses this grid.
    // Stamp directly on the original scan, whose width may differ even at the same height.
    let source = |i: usize, from: usize, to: usize| (2 * i + 1) * to / (2 * from);
    let mut light = Vec::with_capacity(SIZE[0] * SIZE[1]);
    for y in 0..SIZE[1] {
        let row = source(y, SIZE[1], height);
        light.extend((0..SIZE[0]).map(|x| lightness(picture[(source(x, SIZE[0], width), row)])));
    }
    let inside = inside(&light, find(&light)?);
    let origin = (inside.min.to_vec2() * scale).to_pos2();
    let inside = Rect::from_min_size(origin, inside.size() * scale);
    let whole = inside.expand(RIM * inside.height());
    let (ground, metal) = colours(picture, inside);
    let figures = Figures::load();
    let lines = numbers(number).map(|number| figures.line(&number));
    let wide = inside.width() / inside.height();
    // Keep both numbers the same size, with room around the slash even on longer runs.
    let height = FIGURES.min(0.40 * wide / lines[0].width.max(lines[1].width));
    let is_metal = |at: Vec2| {
        let at = at / inside.height();
        let slash = 0.5 * wide + SLASH_LEANS * (0.5 - at.y);
        let on_line = |(line, middle): (&Line, f32)| {
            let at = at - vec2(middle * wide, 0.5 * (1.0 - height));
            figures.is_inside(line, at / height)
        };
        !is_rounded(at, vec2(wide, 1.0), CORNER)
            || (at.x - slash).abs() < 0.5 * SLASH_WIDE
            || lines.iter().zip(NUMBERS).any(on_line)
    };
    let round = (RIM + CORNER) * inside.height();
    let area = whole.expand(1.0);
    for y in area.top() as usize..area.bottom().ceil() as usize {
        for x in area.left() as usize..area.right().ceil() as usize {
            let at = pos2(x as f32, y as f32);
            let share = covered(at - whole.min, |at| is_rounded(at, whole.size(), round));
            let colour = ground.lerp_to_gamma(metal, covered(at - inside.min, is_metal));
            let pixel = &mut picture[(x, y)];
            *pixel = pixel.lerp_to_gamma(colour, share);
        }
    }
    Some(whole)
}

/// Both numbers as they are on the cards: all have as many figures as the last one of the run.
/// Only The One Ring, the single copy there is, has zeros in front of that.
fn numbers((number, run): (u32, u32)) -> [String; 2] {
    let figures = if run < 10 { 3 } else { run.to_string().len() };
    [number, run].map(|number| format!("{number:0figures$}"))
}

fn lightness(colour: Color32) -> u8 {
    colour.r().max(colour.g()).max(colour.b())
}

/// Whether a point is inside a box with round corners, seen from its upper left.
fn is_rounded(at: Vec2, size: Vec2, corner: f32) -> bool {
    let past = (at - 0.5 * size).abs() - 0.5 * size + Vec2::splat(corner);
    past.max(Vec2::ZERO).length() + past.max_elem().min(0.0) < corner
}

/// What a plate of one size looks like: how far places are from its upper left corner, counted
/// in pixels along the rows of the picture.
struct Pattern {
    /// Dark and empty.
    empty: Vec<usize>,
    /// The four sides of the rim, which are light.
    sides: [Vec<usize>; 4],
    /// Where the slash can be. It goes from rim to rim, which no letter does, so its upper end,
    /// its middle and its lower end count for themselves. With each comes what is next to it.
    slashes: [[[Vec<usize>; 2]; 3]; 5],
}

/// Evenly spread values from the first to the last.
fn spread(first: f32, last: f32, count: usize) -> impl Iterator<Item = f32> + Clone {
    (0..count).map(move |i| first + (last - first) * i as f32 / (count - 1) as f32)
}

impl Pattern {
    fn new(width: usize) -> Self {
        let place = |(x, y): (f32, f32)| {
            let width = width as f32;
            let row = (y * TALL * width).round() as usize;
            row * SIZE[0] + (x * width).round() as usize
        };
        // Above and below the numbers, and in front of and behind them.
        let above = spread(0.07, 0.45, 8).chain(spread(0.61, 0.93, 7));
        let below = spread(0.07, 0.38, 7).chain(spread(0.53, 0.93, 9));
        let ends = [0.05, 0.95].into_iter();
        let ends = ends.flat_map(|x| spread(0.25, 0.75, 5).map(move |y| (x, y)));
        let empty = above.map(|x| (x, 0.155)).chain(below.map(|x| (x, 0.845)));
        let level = |y: f32| spread(0.08, 0.92, 15).map(|x| place((x, y))).collect();
        let upright = |x: f32| spread(0.22, 0.78, 7).map(|y| place((x, y))).collect();
        let slash = |x: f32, rows: [f32; 2], beside: &[f32]| {
            let along = spread(rows[0], rows[1], 3).map(|y| (x + 0.093 * (0.5 - y), y));
            let points = along.flat_map(|(x, y)| beside.iter().map(move |off| (x + off, y)));
            points.map(place).collect()
        };
        Self {
            empty: empty.chain(ends).map(place).collect(),
            sides: [level(0.0), level(1.0), upright(0.0), upright(1.0)],
            slashes: [0.474, 0.486, 0.497, 0.509, 0.519].map(|x| {
                [[0.09, 0.20], [0.35, 0.65], [0.80, 0.91]]
                    .map(|rows| [slash(x, rows, &[0.0]), slash(x, rows, &[-0.034, 0.034])])
            }),
        }
    }

    /// How much a place looks like that. Nothing if it is not even dark.
    fn compare(&self, light: &[u8], corner: usize) -> Option<f32> {
        /// More than this is as good, however light the metal is.
        const ENOUGH: f32 = 70.0;
        let mean = |points: &[usize]| {
            let sum: u32 = points
                .iter()
                .map(|point| u32::from(light[corner + point]))
                .sum();
            sum as f32 / points.len() as f32
        };
        let dark = mean(&self.empty);
        if dark > ENOUGH {
            return None;
        }
        let off = self.empty.iter().map(|point| {
            let off = f32::from(light[corner + point]) - dark;
            off * off
        });
        let uneven = (off.sum::<f32>() / self.empty.len() as f32).sqrt();
        let slash = self.slashes.each_ref().map(|parts| {
            let ahead = parts.each_ref().map(|[on, beside]| mean(on) - mean(beside));
            ahead.into_iter().fold(f32::MAX, f32::min)
        });
        let slash = slash.into_iter().fold(f32::MIN, f32::max);
        let [a, b, c, d] = self.sides.each_ref().map(|side| mean(side) - dark);
        let ahead = [a, b, c, d, slash].map(|ahead| ahead.min(ENOUGH));
        let least = ahead.into_iter().fold(f32::MAX, f32::min);
        let all: f32 = ahead.iter().sum();
        Some(least + all / 5.0 - 0.6 * dark - 0.8 * uneven)
    }
}

/// Where the plate is: its left, its top and its width, measured in the middle of its rim.
fn find(light: &[u8]) -> Option<[usize; 3]> {
    let best = |places: &mut dyn Iterator<Item = (usize, usize)>, widths: &[usize]| {
        let patterns: Vec<_> = widths
            .iter()
            .map(|&width| (width, Pattern::new(width)))
            .collect();
        let mut best = (0.0, None);
        for (x, y) in places {
            for (width, pattern) in &patterns {
                if let Some(alike) = pattern.compare(light, y * SIZE[0] + x)
                    && alike > best.0
                {
                    best = (alike, Some([x, y, *width]));
                }
            }
        }
        best
    };
    // Roughly at first, as there are many places.
    let rows = ROWS.step_by(2);
    let mut places = rows.flat_map(|y| COLUMNS.step_by(2).map(move |x| (x, y)));
    let widths: Vec<_> = WIDTHS.step_by(4).collect();
    let (_, found) = best(&mut places, &widths);
    let [x, y, width] = found?;
    let mut places = (y - 3..=y + 3).flat_map(|y| (x - 4..=x + 4).map(move |x| (x, y)));
    let widths: Vec<_> = (width - 4..=width + 4).collect();
    let (alike, found) = best(&mut places, &widths);
    found.filter(|_| alike > ALIKE)
}

/// The dark box inside of the rim, more exactly than in whole pixels.
fn inside(light: &[u8], [x, y, width]: [usize; 3]) -> Rect {
    let height = (TALL * width as f32).round() as usize;
    let mean = |points: &mut dyn Iterator<Item = (usize, usize)>| {
        let (mut sum, mut count) = (0.0, 0.0);
        for (x, y) in points {
            sum += f32::from(light[y * SIZE[0] + x]);
            count += 1.0;
        }
        sum / count
    };
    let across = |y: usize| mean(&mut (x + 12..x + width - 12).map(|x| (x, y)));
    let down = |x: usize| mean(&mut (y + 11..y + height - 11).map(|y| (x, y)));
    // From a place that is surely dark towards the rim, until it gets lighter.
    let edge = |start: usize, step: isize, light: &dyn Fn(usize) -> f32| {
        const LIGHTER: f32 = 48.0;
        let dark = light(start);
        let mut before = dark;
        for i in 1..16 {
            let at = start.wrapping_add_signed(i * step);
            let now = light(at);
            if now > dark + LIGHTER {
                let share = (dark + LIGHTER - before) / (now - before);
                let steps = i as f32 - 1.0 + share;
                return start as f32 + 0.5 + step as f32 * steps;
            }
            before = now;
        }
        start as f32
    };
    let min = pos2(edge(x + 9, -1, &down), edge(y + 7, -1, &across));
    let max = pos2(
        edge(x + width - 9, 1, &down),
        edge(y + height - 7, 1, &across),
    );
    Rect::from_min_max(min, max)
}

/// What the plate and the metal on it look like in the picture.
fn colours(picture: &ColorImage, inside: Rect) -> (Color32, Color32) {
    // With just the inner half of the rim, as it can be narrow.
    let area = inside.expand(2.0);
    let rows = area.top() as usize..area.bottom() as usize;
    let columns = area.left() as usize..area.right() as usize;
    let pixels = rows.flat_map(|y| columns.clone().map(move |x| (x, y)));
    let mut pixels: Vec<_> = pixels.map(|at| picture[at]).collect();
    pixels.sort_by_key(|pixel| lightness(*pixel));
    let mean = |pixels: &[Color32]| {
        let sum = pixels
            .iter()
            .fold(Rgba::TRANSPARENT, |sum, &pixel| sum + Rgba::from(pixel));
        Color32::from(sum * (1.0 / pixels.len() as f32))
    };
    // More than half of a plate is empty, and a good tenth of it is metal.
    let share = |hundredths: Range<usize>| {
        let at = |hundredths| pixels.len() * hundredths / 100;
        mean(&pixels[at(hundredths.start)..at(hundredths.end)])
    };
    let (ground, metal) = (share(10..50), share(88..98));
    let is_gold = f32::from(metal.r()) > 1.12 * f32::from(metal.b());
    let silver = Color32::from_gray(lightness(metal).max(SILVER));
    (ground, if is_gold { GOLD } else { silver })
}

/// The ten figures as a picture, all of the same height, with empty columns between them.
struct Figures {
    sheet: ColorImage,
    columns: Vec<Range<usize>>,
}

/// A line of figures with the place where each of them begins, in heights and from its middle.
struct Line {
    figures: Vec<(usize, f32)>,
    width: f32,
}

impl Figures {
    /// Rows above and below the figures. Round ones reach a little into them.
    const MARGIN: usize = 2;

    /// They were drawn with Montserrat Bold.
    fn load() -> Self {
        let sheet = images::decode(include_bytes!("../assets/digits.webp"));
        let sheet = sheet.expect("it comes with the app");
        let [width, height] = sheet.resolution();
        let is_used = |x: usize| (0..height).any(|y| sheet[(x, y)].r() > 64);
        let mut columns = Vec::new();
        let mut start = None;
        for x in 0..width {
            match (is_used(x), start) {
                (true, None) => start = Some(x),
                (false, Some(first)) => {
                    columns.push(first..x);
                    start = None;
                }
                _ => {}
            }
        }
        Self { sheet, columns }
    }

    fn height(&self) -> f32 {
        (self.sheet.resolution()[1] - 2 * Self::MARGIN) as f32
    }

    fn width(&self, figure: usize) -> f32 {
        self.columns[figure].len() as f32 / self.height()
    }

    fn line(&self, number: &str) -> Line {
        let figures = number.bytes().map(|figure| usize::from(figure - b'0'));
        let whole: f32 = figures
            .clone()
            .map(|figure| self.width(figure) + SPACE)
            .sum();
        let mut at = 0.5 * (SPACE - whole);
        let place = |figure| {
            let start = at;
            at += self.width(figure) + SPACE;
            (figure, start)
        };
        Line {
            figures: figures.map(place).collect(),
            width: whole - SPACE,
        }
    }

    /// Whether there is something of a line at a place, seen from the middle of its upper edge.
    fn is_inside(&self, line: &Line, at: Vec2) -> bool {
        let row = at.y * self.height() + Self::MARGIN as f32;
        if row < 0.0 || row >= self.sheet.resolution()[1] as f32 {
            return false;
        }
        line.figures.iter().any(|&(figure, start)| {
            let column = (at.x - start) * self.height();
            let columns = &self.columns[figure];
            (0.0..columns.len() as f32).contains(&column)
                && self.sheet[(columns.start + column as usize, row as usize)].r() > 127
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Color32 = Color32::from_gray(28);
    const LIGHT: Color32 = Color32::from_gray(240);

    /// Something like a drawing, with light and dark patches of all sizes.
    fn drawing() -> ColorImage {
        let pixel = |x: usize, y: usize| {
            let patches = (x * y / 90 + x / 7 + y / 13) % 11;
            Color32::from_rgb(20 * patches as u8, 200 - 15 * patches as u8, 90)
        };
        let pixels = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| pixel(x, y)));
        ColorImage::new(SIZE, pixels.collect())
    }

    /// Puts a plate with "XXX" on it where the inside of its rim is `inside`.
    fn with_plate(mut picture: ColorImage, inside: Rect) -> ColorImage {
        let area = inside.expand(5.0);
        for y in area.top() as usize..area.bottom() as usize {
            for x in area.left() as usize..area.right() as usize {
                let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let slash = inside.center().x + 0.4 * (inside.center().y - at.y);
                let row = (at.y - inside.top()) / inside.height();
                let column = (at.x - inside.left()) / inside.width();
                let is_letter = (0.26..0.74).contains(&row)
                    && ((0.08..0.42).contains(&column) || (0.6..0.9).contains(&column))
                    && x % 18 < 12;
                let is_light = !inside.contains(at) || (at.x - slash).abs() < 1.5 || is_letter;
                picture[(x, y)] = if is_light { LIGHT } else { DARK };
            }
        }
        picture
    }

    #[test]
    fn the_number_goes_on_the_plate() {
        for (left, top) in [(48.0, 466.0), (93.0, 455.0), (45.0, 790.0)] {
            let inside = Rect::from_min_size(pos2(left, top), vec2(150.0, 39.0));
            let before = with_plate(drawing(), inside);
            let stamped = |number| {
                let mut picture = before.clone();
                let place = stamp(&mut picture, (number, 500)).expect("there is a plate");
                (picture, place)
            };
            let ((one, place), (other, _)) = (stamped(12), stamped(13));
            let off = place.expand(-RIM * inside.height());
            assert!(
                (off.min - inside.min).length() < 1.5,
                "{off} is not {inside}"
            );
            assert!(
                (off.max - inside.max).length() < 1.5,
                "{off} is not {inside}"
            );
            let mut differ = 0;
            for y in 0..SIZE[1] {
                for x in 0..SIZE[0] {
                    let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    if !place.expand(1.0).contains(at) {
                        assert_eq!(one[(x, y)], before[(x, y)], "{at} is not on the plate");
                    }
                    differ += usize::from(one[(x, y)] != other[(x, y)]);
                }
            }
            // The figures next to a wider one move a little.
            assert!((60..600).contains(&differ), "{differ} pixels differ");
        }
    }

    #[test]
    fn pictures_without_a_plate_stay_as_they_are() {
        for before in [
            drawing(),
            ColorImage::filled([200, 300], DARK),
            ColorImage::filled([745, 1040], Color32::LIGHT_GRAY),
        ] {
            let mut after = before.clone();
            assert_eq!(stamp(&mut after, (12, 500)), None);
            assert_eq!(after, before);
        }
    }

    #[test]
    fn high_resolution_stamps_keep_their_native_bounds_and_clear_the_slash() {
        // The Aetherspark's dark field on a lossless scan. Other scans are a pixel wider.
        let inside = Rect::from_min_size(pos2(50.0, 441.0), vec2(163.0, 43.0));
        for width in [744, 745] {
            let mut picture = with_plate(ColorImage::filled([width, 1040], Color32::GRAY), inside);
            let plate = stamp(&mut picture, (888, 1000)).expect("there is a plate");
            assert!((plate.center() - inside.center()).length() < 1.0);
            assert!((plate.size() - inside.expand(4.0).size()).length() < 2.0);
            // There is a gap on either side of the divider, even for four digits.
            for y in 454..471 {
                let x = (plate.center().x + SLASH_LEANS * (plate.center().y - y as f32)) as usize;
                assert_eq!(picture[(x - 4, y)], DARK);
                assert_eq!(picture[(x + 4, y)], DARK);
                assert!(lightness(picture[(x, y)]) > 180);
            }
            assert_eq!(picture[(45, 430)], Color32::GRAY);
        }
    }

    #[test]
    fn all_plates_are_gold_or_silver() {
        let inside = Rect::from_min_size(pos2(48.0, 466.0), vec2(150.0, 39.0));
        let photo = |metal: Color32| {
            let mut picture = with_plate(drawing(), inside);
            let light = picture
                .pixels_mut()
                .iter_mut()
                .filter(|pixel| **pixel == LIGHT);
            light.for_each(|pixel| *pixel = metal);
            colours(&picture, inside).1
        };
        assert_eq!(photo(Color32::from_rgb(230, 170, 120)), GOLD);
        assert_eq!(
            photo(Color32::from_rgb(130, 120, 150)),
            Color32::from_gray(SILVER)
        );
        assert_eq!(photo(LIGHT), LIGHT);
    }

    #[test]
    fn numbers_have_as_many_figures_as_on_the_cards() {
        let line = |number| numbers(number).join("/");
        assert_eq!(line((12, 500)), "012/500");
        assert_eq!(line((7, 77)), "07/77");
        assert_eq!(line((1, 1)), "001/001");
    }

    #[test]
    fn there_are_ten_figures_of_about_the_same_width() {
        let figures = Figures::load();
        assert_eq!(figures.columns.len(), 10);
        for figure in 0..10 {
            let width = figures.width(figure);
            // The 1 is the narrowest.
            assert!((0.4..1.0).contains(&width), "{figure} is {width} wide");
        }
    }
}
