//! Draws a sealed booster pack, and tears it open.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{
    Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, Vec2,
    emath::Rot2, epaint::Vertex, lerp, pos2, vec2,
};

use crate::card::Pose;
use crate::images::{Arrival, Done};
use crate::scene::{Piece, Pouch, Room, SIDES, Side};
use crate::space::{Turn, Vec3};
use crate::{images, theme};

/// Width over height of a pack.
pub const ASPECT: f32 = 0.56;

/// How far down it tears, as a share of the height: just below the crimped end.
pub const TEAR: f32 = 0.112;
/// From the middle of a pack to its front, as a share of the height. That is enough for 16 cards.
pub const THICK: f32 = 0.023;
/// How tall the cards inside are and how far below its middle theirs is, as shares of the height.
pub const CARDS: f32 = 0.63;
pub const CARDS_DOWN: f32 = 0.017;
/// How far they have to be pulled until all of them is out.
pub const CARDS_OUT: f32 = CARDS_DOWN + 0.5 * CARDS + 0.5 - TEAR + 0.03;
/// Corners along the torn edge. Film tears almost straight, so they are few.
const JAGS: usize = 18;

#[cfg(not(target_arch = "wasm32"))]
macro_rules! pictures {
    ($($file:literal)*) => {
        &[$(($file, include_bytes!(concat!("../assets/packs/", $file)))),*]
    };
}

/// Pictures of closed packs, under the names that products use for them.
///
/// On the web they are not in here but next to the page, so that it has less to load before it
/// can start.
#[cfg(not(target_arch = "wasm32"))]
const PICTURES: &[(&str, &[u8])] = pictures![
    "lea.webp"
    "2ed.webp"
    "arn.webp"
    "atq.webp"
    "3ed.webp"
    "leg.webp"
    "drk.webp"
    "fem.webp"
    "4ed.webp"
    "ice.webp"
    "mir.webp"
    "tmp.webp"
    "usg.webp"
    "ulg.webp"
    "6ed.webp"
    "uds.webp"
    "inv.webp"
    "pls.webp"
    "apc.webp"
    "lrw.webp"
    "zen.webp"
    "wwk.webp"
    "roe.webp"
    "som.webp"
    "nph.webp"
    "dka.webp"
    "rtr.webp"
    "mma.webp"
    "ktk.webp"
    "soi.webp"
    "ema.webp"
    "emn.webp"
    "aer.webp"
    "hou.webp"
    "xln.webp"
    "dom.webp"
    "uma.webp"
    "war.webp"
    "eld-collector.webp"
    "iko.webp"
    "2xm.webp"
    "cmr-draft.webp"
    "tsr.webp"
    "stx.webp"
    "mh2-draft.webp"
    "neo.webp"
    "one-collector.webp"
    "mom-collector.webp"
    "ltr-collector.webp"
    "woe-collector.webp"
    "ltr-special.webp"
    "lci-collector.webp"
    "rvr-collector.webp"
    "mkm-play.webp"
    "mkm-collector.webp"
    "otj-collector.webp"
    "mh3-collector.webp"
    "acr-collector.webp"
    "blb-collector.webp"
    "dsk-collector.webp"
    "fdn-collector.webp"
    "inr-collector.webp"
    "dft-collector.webp"
    "tdm-collector.webp"
    "fin-collector.webp"
    "eoe-collector.webp"
    "spm-collector.webp"
    "tla-collector.webp"
    "ecl-collector.webp"
    "tmt-collector.webp"
    "sos-collector.webp"
    "msh-collector.webp"
    "hob-collector.webp"
    "fra-collector.webp"
    "trk-collector.webp"
];

/// The outside of a pack.
pub struct Skin {
    texture: TextureHandle,
    /// Where the pack begins and ends. The rest of the picture is transparent.
    sides: [Side; SIDES],
    /// How far in from the ends its film has no ink on it, as a share of the height.
    bare: f32,
    /// Gives it folds of its own.
    seed: f32,
}

impl Skin {
    fn new(ctx: &Context, file: &str, picture: ColorImage) -> Self {
        Self {
            sides: sides(&picture),
            bare: bare(&picture),
            texture: ctx.load_texture(file, picture, images::SMOOTH),
            seed: file.bytes().map(f32::from).sum::<f32>() % 61.0,
        }
    }
}

/// The outsides of packs. Together they are large, so only those that are needed are here.
pub struct Skins {
    ctx: Context,
    /// By the names of their files. Nothing while a picture is on its way.
    skins: HashMap<String, Option<Skin>>,
    sender: Sender<(String, Arrival)>,
    receiver: Receiver<(String, Arrival)>,
}

impl Skins {
    pub fn new(ctx: Context) -> Self {
        let (sender, receiver) = channel();
        Self {
            ctx,
            skins: HashMap::new(),
            sender,
            receiver,
        }
    }

    pub fn get(&self, file: &str) -> Option<&Skin> {
        self.skins.get(file)?.as_ref()
    }

    /// Starts to load one, unless it is already here or on its way.
    pub fn request(&mut self, file: &str) {
        if self.skins.contains_key(file) {
            return;
        }
        self.skins.insert(file.to_owned(), None);
        let (sender, ctx, name) = (self.sender.clone(), self.ctx.clone(), file.to_owned());
        let done: Done = Box::new(move |arrival| {
            // Fails only when the app is closing.
            sender.send((name, arrival)).ok();
            ctx.request_repaint();
        });
        load(file, done);
    }

    /// Forgets all others.
    pub fn keep(&mut self, files: &HashSet<&str>) {
        self.skins.retain(|file, _| files.contains(file.as_str()));
    }

    /// Call once per frame: takes in what has arrived, one at a time to not hold up the frame.
    pub fn update(&mut self) {
        let Ok((file, arrival)) = self.receiver.try_recv() else {
            return;
        };
        // It may have been forgotten while it was on its way.
        if let Some(skin) = self.skins.get_mut(&file) {
            match arrival() {
                Ok(picture) => *skin = Some(Skin::new(&self.ctx, &file, picture)),
                Err(error) => log::warn!("{file}: {error}"),
            }
        }
        self.ctx.request_repaint();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load(file: &str, done: Done) {
    let bytes = embedded(file);
    std::thread::spawn(move || {
        let picture = images::decode(bytes);
        done(Box::new(|| picture));
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn embedded(name: &str) -> &'static [u8] {
    let found = PICTURES.iter().find(|(file, _)| *file == name);
    found
        .unwrap_or_else(|| panic!("{name} is missing from PICTURES"))
        .1
}

#[cfg(target_arch = "wasm32")]
fn load(file: &str, done: Done) {
    images::fetch(format!("packs/{file}"), images::decode, done);
}

fn sides(picture: &ColorImage) -> [Side; SIDES] {
    let [width, height] = picture.resolution();
    std::array::from_fn(|i| {
        let row = (2 * i + 1) * height / (2 * SIDES) * width;
        let row = &picture.pixels()[row..row + width];
        let opaque = |pixel: &Color32| pixel.a() > 127;
        let first = row.iter().position(opaque).unwrap_or(0);
        let last = row.iter().rposition(opaque).map_or(width, |last| last + 1);
        [first, last].map(|x| (x as f32 - 0.5 * width as f32) / height as f32)
    })
}

/// How far in from the ends the film is bare.
///
/// The oldest packs are plain foil with a printed label in the middle. Most later ones are printed
/// all the way, and if they are white, only their crimps look like foil. Photographs of real foil
/// come with a light and dark of their own, and are better left alone.
fn bare(picture: &ColorImage) -> f32 {
    const LABEL: f32 = 0.165;
    const CRIMP: f32 = 0.085;
    let ends = plain(picture, 0.01..0.08) + plain(picture, 0.92..0.99);
    if ends < 1.2 {
        0.0
    } else if plain(picture, 0.19..0.23) < 0.15 {
        LABEL
    } else {
        CRIMP
    }
}

/// How much of a picture between two heights is pale, almost without colour, and no lighter or
/// darker than right next to it, as a share.
fn plain(picture: &ColorImage, down: Range<f32>) -> f32 {
    let [width, height] = picture.resolution();
    // It is looked at in small squares, so that the ridges of the crimps do not matter.
    let size = width.div_ceil(56);
    let rows = [down.start, down.end].map(|y| (y * height as f32) as usize / size);
    let (mut all, mut plain) = (0, 0);
    for row in rows[0]..rows[1] {
        let mut before = None;
        for column in 0..width / size {
            let mut sum = [0; 4];
            for y in 0..size {
                let start = (row * size + y) * width + column * size;
                for pixel in &picture.pixels()[start..start + size] {
                    for (sum, part) in sum.iter_mut().zip(pixel.to_array()) {
                        *sum += usize::from(part);
                    }
                }
            }
            let [r, g, b, a] = sum.map(|sum| sum / (size * size));
            if a < 250 {
                continue;
            }
            let (dark, light) = (r.min(g).min(b), r.max(g).max(b));
            let pale = dark > 140 && light - dark < 36;
            all += 1;
            plain += usize::from(pale && before.is_some_and(|before| dark.abs_diff(before) < 16));
            before = Some(dark);
        }
    }
    plain as f32 / all.max(1) as f32
}

#[derive(Clone, Copy)]
pub struct Wrapper<'a> {
    pub skin: &'a Skin,
    pub pose: Pose,
    /// Torn starting from the right instead of the left.
    pub from_right: bool,
    /// How far the cards have come out of it, as a share of its height.
    pub pulled: f32,
    /// From 0 when it lies there untouched to 1 in the hand.
    pub lit: f32,
}

impl<'a> Wrapper<'a> {
    /// The pack in one piece, torn open as far as `tear` goes from 0 to 1.
    pub fn paint(&self, painter: &Painter, room: &Room<'_>, tear: f32) {
        use Piece::{Front, Inside, Shadow, Strip};
        let all = [Shadow, Inside, Front, Strip];
        let whole = [Shadow, Front];
        let pieces = if tear > 0.0 { &all[..] } else { &whole };
        let pouch = self.pouch(room, tear);
        if room.paint_pack(painter, &pouch, pieces) {
            return;
        }
        let (torn, kept) = if self.from_right {
            ((1.0 - tear, 1.0), (0.0, 1.0 - tear))
        } else {
            ((0.0, tear), (tear, 1.0))
        };
        painter.add(self.body());
        painter.add(self.strip(kept));
        self.paint_flap(painter, torn, 0.42 * tear, Vec2::ZERO);
    }

    /// What is behind the cards that come out of the pack without its strip.
    pub fn paint_mouth(&self, painter: &Painter, room: &Room<'_>) {
        let pouch = self.pouch(room, 1.0);
        room.paint_pack(painter, &pouch, &[Piece::Shadow, Piece::Inside]);
    }

    /// What is in front of them.
    pub fn paint_open(&self, painter: &Painter, room: &Room<'_>) {
        if !room.paint_pack(painter, &self.pouch(room, 1.0), &[Piece::Front]) {
            painter.add(self.body());
        }
    }

    /// The strip along the top, flying away as `t` goes from 0 to 1.
    pub fn paint_loose_strip(&self, painter: &Painter, room: &Room<'_>, t: f32) {
        let mut painter = painter.clone();
        // By then it has left all but the widest windows.
        painter.multiply_opacity(1.0 - theme::smooth(5.0 * t - 4.0));
        if !room.paint_pack(&painter, &self.thrown(room, t), &[Piece::Strip]) {
            let side = if self.from_right { -1.0 } else { 1.0 };
            let throw = self.rect().height() * vec2(side * 1.6 * t, -0.35 * t + 1.1 * t * t);
            self.paint_flap(&painter, (0.0, 1.0), 0.42 + 2.2 * t, throw);
        }
    }

    /// Where to tear, for a pack that is still closed.
    pub fn paint_guide(&self, painter: &Painter, room: &Room<'_>, strength: f32) {
        let pouch = self.pouch(room, 0.0);
        let ends = [-0.45 * ASPECT, 0.45 * ASPECT].map(|x| {
            let at = Vec3::new(x, 0.5 - TEAR, 0.0);
            let at = pouch.turn.apply(at);
            room.view().project(at.mix(pouch.height, pouch.center, 1.0))
        });
        // Both a light and a dark line, to show up on any pack.
        for (offset, line) in [(1.0, Color32::BLACK), (0.0, Color32::WHITE)] {
            let line = Stroke::new(1.5, line.gamma_multiply(0.75 * strength));
            let ends = ends.map(|at| at + vec2(0.0, offset));
            painter.extend(Shape::dashed_line(&ends, line, 6.0, 5.0));
        }
    }

    fn pouch(&self, room: &Room<'_>, tear: f32) -> Pouch<'a> {
        let Pose { tilt, height, .. } = self.pose;
        // Turned about its middle, it must not sink into the mat.
        let (right, up) = (tilt.x.sin().abs(), tilt.y.sin().abs());
        let lift = height * (self.pose.lift + THICK + 0.5 * (ASPECT * right + up));
        Pouch {
            center: room.view().place(self.pose.center, lift),
            height: height * room.view().shrink(lift),
            turn: Turn::new(tilt.x, tilt.y, self.pose.angle),
            picture: self.skin.texture.id(),
            sides: &self.skin.sides,
            bare: self.skin.bare,
            tear,
            from_right: self.from_right,
            pulled: self.pulled,
            flown: 0.0,
            lit: self.lit,
            seed: self.skin.seed,
        }
    }

    /// Where the rest of the pack would be if the loose strip took it along.
    fn thrown(&self, room: &Room<'_>, t: f32) -> Pouch<'a> {
        let pouch = self.pouch(room, 1.0);
        let side = if self.from_right { -1.0 } else { 1.0 };
        let way = Vec3::new(side * 0.95 * t, -0.20 * t - 1.30 * t * t, 0.45 * t);
        let tilt = self.pose.tilt + vec2(-side * 2.6, 1.8) * t;
        let turn = Turn::new(tilt.x, tilt.y, self.pose.angle + side * 1.5 * t);
        // It tumbles about its own middle.
        let middle = Vec3::new(side * 0.48, 0.48, 0.13);
        let middle = pouch.turn.apply(middle).mix(1.0, turn.apply(middle), -1.0);
        Pouch {
            center: middle
                .mix(1.0, way, 1.0)
                .mix(pouch.height, pouch.center, 1.0),
            turn,
            flown: t,
            ..pouch
        }
    }

    /// Part of the strip that has come loose, turned around where it was attached last.
    fn paint_flap(&self, painter: &Painter, span: Span, turn: f32, throw: Vec2) {
        let (hinge, turn) = if self.from_right {
            (self.point(span.0, TEAR), -turn)
        } else {
            (self.point(span.1, TEAR), turn)
        };
        let mut mesh = self.strip(span);
        mesh.rotate(Rot2::from_angle(turn), hinge);
        mesh.translate(throw);
        painter.add(mesh);
    }

    /// Everything below the tear line.
    fn body(&self) -> Mesh {
        self.patch((0.0, 1.0), tear_line, |_| 1.0)
    }

    /// Part of the strip above it.
    fn strip(&self, span: Span) -> Mesh {
        self.patch(span, |_| 0.0, tear_line)
    }

    /// The area it covers when it is not turned.
    fn rect(&self) -> Rect {
        Rect::from_center_size(self.pose.center, self.pose.height * vec2(ASPECT, 1.0))
    }

    /// The place `u` of the way across the pack and `v` of the way down.
    fn point(&self, u: f32, v: f32) -> Pos2 {
        let rect = self.rect();
        pos2(lerp(rect.x_range(), u), lerp(rect.y_range(), v))
    }

    /// The part of the picture between two edges.
    fn patch(&self, span: Span, top: impl Fn(f32) -> f32, bottom: impl Fn(f32) -> f32) -> Mesh {
        let mut mesh = Mesh::with_texture(self.skin.texture.id());
        for (column, u) in steps(span).enumerate() {
            for v in [top(u), bottom(u)] {
                mesh.vertices.push(Vertex {
                    pos: self.point(u, v),
                    uv: pos2(u, v),
                    color: Color32::WHITE,
                });
            }
            if column > 0 {
                let here = 2 * column as u32;
                mesh.add_triangle(here - 2, here - 1, here);
                mesh.add_triangle(here - 1, here, here + 1);
            }
        }
        mesh
    }
}

/// A horizontal stretch of the pack, from 0 at the left edge to 1 at the right.
type Span = (f32, f32);

/// How far down the torn edge is, `u` of the way across.
fn tear_line(u: f32) -> f32 {
    TEAR + 0.0016 * theme::jitter((u * JAGS as f32).round() as usize)
}

/// Every jag within the span, plus its two ends.
fn steps((start, end): Span) -> impl Iterator<Item = f32> {
    let jags = (1..JAGS).map(|jag| jag as f32 / JAGS as f32);
    let inside = jags.filter(move |u| *u > start && *u < end);
    std::iter::once(start).chain(inside).chain([end])
}

#[cfg(test)]
mod tests {
    use mishrip_core::catalog;

    use super::*;
    use crate::card;

    fn picture(file: &str) -> ColorImage {
        images::decode(embedded(file)).expect("the picture is broken")
    }

    fn any_skin() -> Skin {
        let (file, _) = PICTURES[0];
        Skin::new(&Context::default(), file, picture(file))
    }

    #[test]
    fn every_pack_has_a_picture_that_is_not_stretched() {
        for product in catalog() {
            let file = &product.wrapper.picture;
            let picture = picture(file);
            let aspect = picture.width() as f32 / picture.height() as f32;
            assert!(
                (aspect - ASPECT).abs() < 0.002,
                "{file} is {:?}",
                picture.resolution()
            );
            // The cards need a little room to either side.
            let half = 0.5 * CARDS * card::ASPECT + 0.004;
            for [left, right] in sides(&picture) {
                assert!(left < -half && right > half, "{file} is too narrow");
            }
        }
    }

    #[test]
    fn the_film_has_room_for_a_usual_pack() {
        let cards = catalog()
            .iter()
            .map(|product| product.slots.iter().map(|slot| slot.count).sum::<usize>())
            .filter(|cards| *cards <= 16)
            .max();
        let pile = cards.unwrap() as f32 * card::THICK * CARDS;
        assert!(pile < 2.0 * THICK, "{pile}");
    }

    #[test]
    fn only_plain_foil_counts_as_bare() {
        for (file, expected) in [
            ("lea.webp", 0.165),
            ("leg.webp", 0.165),
            ("fem.webp", 0.165),
            ("dom.webp", 0.085),
            ("acr-collector.webp", 0.085),
            // Photographs, and packs that are printed all over.
            ("ice.webp", 0.0),
            ("mir.webp", 0.0),
            ("xln.webp", 0.0),
        ] {
            let found = bare(&picture(file));
            assert!((found - expected).abs() < 1e-6, "{file}: {found}");
        }
    }

    const ROOM: Room<'static> = Room {
        scene: None,
        window: Rect::from_min_max(Pos2::ZERO, pos2(1200.0, 900.0)),
        dot: 1.0,
        time: 0.0,
        hand: Pos2::ZERO,
        hand_light: 0.0,
    };

    fn in_hand(skin: &Skin, tilt: Vec2) -> Wrapper<'_> {
        Wrapper {
            skin,
            pose: Pose {
                tilt,
                ..Pose::new(pos2(500.0, 420.0), 600.0)
            },
            from_right: false,
            pulled: 0.0,
            lit: 1.0,
        }
    }

    #[test]
    fn a_tilted_pack_stays_above_the_mat_and_in_its_place() {
        let skin = any_skin();
        for (yaw, pitch) in [(0.0, 0.0), (0.6, 0.0), (-0.3, 0.6), (0.6, -0.6)] {
            let tilt = vec2(yaw, pitch);
            let wrapper = in_hand(&skin, tilt);
            let pouch = wrapper.pouch(&ROOM, 0.0);
            for corner in crate::space::corners(pouch.height * vec2(ASPECT, 1.0)) {
                let corner = pouch.turn.apply(corner).mix(1.0, pouch.center, 1.0);
                assert!(corner.z > 0.0, "{corner:?} at {tilt:?}");
            }
            let seen = ROOM.view().project(pouch.center);
            assert!(seen.distance(wrapper.pose.center) < 0.01, "{seen:?}");
        }
    }

    #[test]
    fn the_strip_flies_off_from_where_it_was_torn() {
        let skin = any_skin();
        for from_right in [false, true] {
            let wrapper = Wrapper {
                from_right,
                ..in_hand(&skin, vec2(0.2, -0.1))
            };
            let (torn, thrown) = (wrapper.pouch(&ROOM, 1.0), wrapper.thrown(&ROOM, 0.0));
            let way = thrown.center.mix(1.0, torn.center, -1.0);
            assert!(way.dot(way) < 1e-4, "it jumps by {way:?}");
            assert!(thrown.turn.x.dot(torn.turn.x) > 0.9999, "it jerks");
        }
    }
}
