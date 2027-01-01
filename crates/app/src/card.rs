//! A card as a thing on the table: how it moves, how it is turned and how it looks.
//!
//! Scryfall's image guidelines set the rules here: pictures of cards may not be distorted,
//! recoloured or drawn over. So the picture itself is never touched, except where Scryfall has
//! the same one for cards that differ: for the tiny star that marks a foil, see `star.rs`, for the
//! number of a serialized card, see `plate.rs`, and for a misprint, see `mirage.rs`. A card that
//! lies there looks exactly like it, and only one in the player's hand tilts and reflects light.
//! The reflection is fainter over the line that names the artist.

use std::f32::consts::PI;

use eframe::egui::{
    Align, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Vec2, emath::RectTransform,
    epaint::RectShape, pos2, text::LayoutJob, vec2,
};
use mishrip_core::{Card, Finish};

use crate::images::Picture;
use crate::scene::{Film, Glow, Room, Slab};
use crate::space::Turn;
use crate::theme;

/// Width over height of a card on the table, matching Scryfall's display pictures.
pub const ASPECT: f32 = 672.0 / 936.0;
/// Any larger, and they would look blurred on an ordinary screen.
pub const TALLEST: f32 = 936.0;
/// From front to back, as a share of the height. A bit more than it really is.
pub const THICK: f32 = 0.0045;

/// The sets of 1993 and 1994, whose cards have a dull surface.
const DULL: [&str; 9] = [
    "LEA", "LEB", "2ED", "ARN", "ATQ", "3ED", "LEG", "DRK", "FEM",
];
/// Where the line that names the artist begins, in heights of the card above its middle.
const ARTIST: f32 = -0.452;
const ARTIST_ON_OLD_FRAMES: f32 = -0.400;

/// Where a card is and how it is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub center: Pos2,
    pub height: f32,
    /// Clockwise on the mat, in radians.
    pub angle: f32,
    /// How far its face is turned to the right and upwards, in radians.
    pub tilt: Vec2,
    /// How far it is above the mat, as a share of its height.
    pub lift: f32,
}

impl Pose {
    /// Flat on the mat.
    pub fn new(center: Pos2, height: f32) -> Self {
        Self {
            center,
            height,
            angle: 0.0,
            tilt: Vec2::ZERO,
            lift: 0.012,
        }
    }

    pub fn on(place: Rect) -> Self {
        Self::new(place.center(), place.height())
    }

    /// The area the card covers when it is not turned.
    pub fn rect(self) -> Rect {
        Rect::from_center_size(self.center, vec2(self.height * ASPECT, self.height))
    }
}

/// How a card leans under the mouse, as if it lay on water: the side that is pressed goes
/// down.
pub fn leaning(place: Rect, mouse: Pos2) -> Vec2 {
    let off = (mouse - place.center()) / (0.5 * place.size());
    vec2(
        0.22 * off.x.clamp(-1.0, 1.0),
        -0.17 * off.y.clamp(-1.0, 1.0),
    )
}

/// A card with momentum. It glides to where it belongs and swings back when let go.
#[derive(Clone, Debug)]
pub struct Body {
    pub pose: Pose,
    pace: Pace,
    /// How fast it is turning, in radians per second.
    spin: Vec2,
    /// How often it has been turned over. Odd when its back is up.
    half_turns: i32,
    /// From 0 when it lies there untouched to 1 in the hand.
    lit: f32,
    /// Seconds to go until it starts to move.
    wait: f32,
}

/// How much of a pose changes per second.
#[derive(Clone, Copy, Debug, Default)]
struct Pace {
    center: Vec2,
    height: f32,
    angle: f32,
    lift: f32,
}

impl Body {
    pub fn at(pose: Pose) -> Self {
        Self {
            pose,
            pace: Pace::default(),
            spin: Vec2::ZERO,
            half_turns: 0,
            lit: 0.0,
            wait: 0.0,
        }
    }

    /// Stays where it is for some seconds.
    pub fn wait(&mut self, seconds: f32) {
        self.wait = seconds;
    }

    pub fn is_waiting(&self) -> bool {
        self.wait > 0.0
    }

    /// Moves along with something else, as long as it waits.
    pub fn follow(&mut self, other: &Self) {
        let wait = self.wait;
        *self = Self {
            wait,
            ..other.clone()
        };
    }

    /// Goes on towards `target`. Returns whether it is still moving.
    pub fn glide(&mut self, target: Pose, seconds: f32) -> bool {
        if self.wait > 0.0 {
            self.wait -= seconds;
            return self.wait.is_finite();
        }
        self.travel(target, seconds);
        // It leans the way it flies.
        let speed = self.pace.center / self.pose.height;
        let lean = 0.05 * vec2(speed.x, -speed.y);
        let lean = lean / (lean.length() / 0.4).max(1.0);
        let flat = vec2(PI * self.half_turns as f32, 0.0);
        self.swing(flat + target.tilt + lean, seconds);

        let off = self.pose.tilt - flat;
        let touched = target.tilt != Vec2::ZERO || off.length() > 0.02;
        self.light_up(touched, seconds);
        let moving = self.pose.center.distance(target.center) > 0.2
            || (self.pose.height - target.height).abs() > 0.2
            || (self.pose.angle - target.angle).abs() > 1e-3
            || (self.pose.lift - target.lift).abs() > 1e-3
            || (off - target.tilt).length() > 1e-3
            || self.spin.length() > 1e-2;
        if !moving {
            self.spin = Vec2::ZERO;
            self.pace = Pace::default();
            // Whole turns look the same, so there is no need to count them.
            self.half_turns = self.half_turns.rem_euclid(2);
            self.pose = Pose {
                tilt: vec2(PI * self.half_turns as f32, 0.0) + target.tilt,
                ..target
            };
        }
        moving || (self.lit > 0.0 && self.lit < 1.0)
    }

    /// Is taken along by a hand that is at `pose` now.
    pub fn carry(&mut self, pose: Pose, seconds: f32) {
        let (before, seconds) = (self.pose, seconds.max(1e-3));
        self.pace = Pace {
            center: (pose.center - before.center) / seconds,
            height: (pose.height - before.height) / seconds,
            angle: (pose.angle - before.angle) / seconds,
            lift: (pose.lift - before.lift) / seconds,
        };
        self.spin = (pose.tilt - before.tilt) / seconds;
        self.pose = pose;
        self.light_up(true, seconds);
    }

    /// Gives it a push, in heights of the card per second.
    pub fn push(&mut self, way: Vec2, turn: f32) {
        self.pace.center += way * self.pose.height;
        self.pace.angle += turn;
    }

    /// Everything but turning: gently off, and no further than the target.
    fn travel(&mut self, target: Pose, seconds: f32) {
        const PULL: f32 = 17.0;
        // How far a spring gets that is damped just enough.
        let fade = (-PULL * seconds).exp();
        let near = |at: &mut f32, pace: &mut f32, target: f32| {
            let off = *at - target;
            let swing = (*pace + PULL * off) * seconds;
            *at = target + (off + swing) * fade;
            *pace = (*pace - PULL * swing) * fade;
        };
        let (pose, pace) = (&mut self.pose, &mut self.pace);
        near(&mut pose.center.x, &mut pace.center.x, target.center.x);
        near(&mut pose.center.y, &mut pace.center.y, target.center.y);
        near(&mut pose.height, &mut pace.height, target.height);
        near(&mut pose.angle, &mut pace.angle, target.angle);
        near(&mut pose.lift, &mut pace.lift, target.lift);
    }

    /// A spring that pulls it into place and lets it wobble once.
    fn swing(&mut self, rest: Vec2, seconds: f32) {
        const PULL: f32 = 190.0;
        const DRAG: f32 = 17.0;
        // Turning over should take a moment.
        const STRETCH: f32 = 0.9;
        let steps = (seconds * 240.0).ceil().max(1.0);
        let moment = seconds / steps;
        for _ in 0..steps as usize {
            let off = rest - self.pose.tilt;
            let off = off / (off.length() / STRETCH).max(1.0);
            self.spin += (off * PULL - self.spin * DRAG) * moment;
            self.pose.tilt += self.spin * moment;
        }
    }

    fn light_up(&mut self, touched: bool, seconds: f32) {
        let goal = if touched { 1.0 } else { 0.0 };
        self.lit += (goal - self.lit) * (1.0 - (-7.0 * seconds).exp());
        if (self.lit - goal).abs() < 5e-3 {
            self.lit = goal;
        }
    }

    /// Follows the hand: `drag` is how far it has moved since the card was at `start`.
    pub fn hold(&mut self, target: Pose, start: Vec2, drag: Vec2, seconds: f32) {
        self.travel(target, seconds);
        // What is under the finger more or less stays there.
        let turned = start + vec2(drag.x, -drag.y) / (0.36 * self.pose.height);
        // It can go round and round, but not over the top.
        const STEEPEST: f32 = 1.15;
        let turned = vec2(turned.x, STEEPEST * (turned.y / STEEPEST).tanh());
        let speed = (turned - self.pose.tilt) / seconds.max(1e-3);
        self.spin += (speed - self.spin) * (1.0 - (-30.0 * seconds).exp());
        self.pose.tilt = turned;
        self.light_up(true, seconds);
    }

    /// Lets go. It settles on the side that its momentum takes it to.
    pub fn let_go(&mut self) {
        let fastest = 14.0;
        self.spin = self.spin.clamp(Vec2::splat(-fastest), Vec2::splat(fastest));
        self.half_turns = ((self.pose.tilt.x + 0.16 * self.spin.x) / PI).round() as i32;
    }

    pub fn turn_over(&mut self) {
        self.half_turns += 1;
    }

    pub fn face_up(&mut self) {
        if self.shows_back() {
            // The shorter way round.
            let past = self.pose.tilt.x - PI * self.half_turns as f32;
            self.half_turns += if past < 0.0 { -1 } else { 1 };
        }
    }

    /// Whether it lies on its face, or is about to.
    pub fn shows_back(&self) -> bool {
        self.half_turns % 2 != 0
    }
}

/// How a card looks.
pub struct CardView<'a> {
    pub card: &'a Card,
    pub finish: Finish,
    pub front: &'a Picture,
    pub back: &'a Picture,
    /// How many cards are lying on top of it, and how many it is itself, if this is a pile.
    pub under: usize,
    pub count: usize,
    /// How dark its shadow is, from 0 to 1.
    pub shadow: f32,
    /// Light from under it.
    pub glow: Option<Glow>,
    pub seed: f32,
}

impl CardView<'_> {
    /// `body` is the card on top, if there are any on top of it.
    pub fn paint(&self, painter: &Painter, room: &Room<'_>, body: &Body) {
        let pose = body.pose;
        let turn = Turn::new(pose.tilt.x, pose.tilt.y, pose.angle);
        // Its lowest corner stays above the mat.
        let tipped = (ASPECT * turn.x.z.abs() + turn.y.z.abs()).min(1.0);
        let lift = pose.height * (pose.lift + 0.5 * tipped);
        let height = pose.height * room.view().shrink(lift);
        let deep = THICK * height * (self.under as f32 + 0.5 * (self.count - 1) as f32);
        let center = room.view().place(pose.center, lift);
        let set = self.card.set.as_str();
        let dull = DULL.contains(&set);
        let corner = if set == "LEA" { 0.0765 } else { 0.051 };
        let mut slab = Slab {
            center: center.mix(1.0, turn.z, -deep),
            height,
            turn,
            thick: THICK * self.count as f32,
            border: if self.card.white_border { 0.60 } else { 0.010 },
            corner: ASPECT * corner,
            picture: None,
            film: Film::for_card(self.card, self.finish),
            gloss: if dull { 0.0 } else { 1.0 },
            artist: if self.card.old_frame {
                ARTIST_ON_OLD_FRAMES
            } else {
                ARTIST
            },
            plate: None,
            lit: body.lit,
            shadow: self.shadow,
            glow: self.glow,
            seed: self.seed,
        };
        let shows_back = room.shows_back(&slab);
        let picture = if shows_back { self.back } else { self.front };
        if let Picture::Ready(texture, plate) = picture {
            slab.picture = Some(texture.id());
            slab.plate = plate.map(|plate| {
                // The original and display scans have slightly different aspect ratios.
                let scan = Rect::from_min_size(Pos2::ZERO, texture.resolution_vec2());
                let face = Rect::from_center_size(Pos2::ZERO, vec2(ASPECT, 1.0));
                RectTransform::from_to(scan, face).transform_rect(plate)
            });
        }
        if slab.picture.is_none() || (shows_back && !self.card.double_faced) {
            slab.film = Film::PLAIN;
        }
        if !room.paint_card(painter, &slab) {
            paint_flat(painter, room, &slab);
        }
        if !matches!(self.front, Picture::Ready(..)) && !shows_back {
            self.paint_name(painter, pose);
        }
    }

    /// What there is to see until the picture arrives.
    fn paint_name(&self, painter: &Painter, pose: Pose) {
        let failed = matches!(self.front, Picture::Failed);
        // Small cards are blank for a moment. They only get their name if nothing else is coming.
        if pose.height < if failed { 60.0 } else { 180.0 } {
            return;
        }
        let mut painter = painter.clone();
        // egui cannot tilt it.
        painter.multiply_opacity(1.0 - theme::smooth(6.0 * pose.tilt.length() - 1.0));

        let large = pose.height > 260.0;
        let (font, size): (fn(f32) -> FontId, f32) = match large {
            true => (theme::serif, 19.0),
            false => (theme::body, 12.0),
        };
        let width = pose.rect().width() * 0.84;
        // It rather gets smaller than that a word is broken.
        let words = self.card.name.split(' ').map(|word| {
            let word = painter.layout_no_wrap(word.to_owned(), font(size), theme::INK);
            word.size().x
        });
        let size = size * (0.96 * width / words.fold(1.0, f32::max)).clamp(0.5, 1.0);
        let name = centered(&self.card.name, font(size), theme::INK, width);
        let name = painter.layout_job(name);
        let half = vec2(0.0, name.size().y / 2.0);
        painter.galley(pose.center - half, name, theme::INK);

        if large {
            let status = match failed {
                true => "Picture did not load",
                false => "Loading picture",
            };
            let status = centered(status, theme::body(13.0), theme::INK_DIM, width);
            let below = pose.center + half + vec2(0.0, 8.0);
            painter.galley(below, painter.layout_job(status), theme::INK_DIM);
        }
    }
}

/// For computers whose graphics driver is too old for more.
fn paint_flat(painter: &Painter, room: &Room<'_>, slab: &Slab) {
    let height = slab.height / room.view().shrink(slab.center.z);
    let size = vec2(ASPECT * slab.turn.x.x.abs(), slab.turn.y.y) * height;
    let rect = Rect::from_center_size(room.view().project(slab.center), size);
    let corners = CornerRadius::same((slab.corner * height).round() as u8);
    let depth = height * 0.012 + 1.5;
    painter.add(
        RectShape::filled(
            rect.translate(vec2(0.0, depth)),
            corners,
            Color32::from_black_alpha((130.0 * slab.shadow) as u8),
        )
        .with_blur_width(depth * 3.5),
    );
    let Some(picture) = slab.picture else {
        painter.rect_filled(rect, corners, theme::MAT);
        return;
    };
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    painter.add(
        RectShape::filled(rect, CornerRadius::ZERO, Color32::WHITE)
            .with_texture(picture, whole)
            .with_round_to_pixels(false),
    );
}

/// Text centred on the position it is painted at.
pub fn centered(text: &str, font: FontId, colour: Color32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, colour, wrap_width);
    job.halign = Align::Center;
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    fn card() -> Body {
        let mut card = Body::at(Pose::new(pos2(40.0, 900.0), 150.0));
        settle(&mut card);
        card
    }

    /// Drags by `way` within `frames`, lets go and waits.
    fn drag(body: &mut Body, way: Vec2, frames: usize) {
        let (target, start) = (body.pose, body.pose.tilt);
        for frame in 1..=frames {
            body.hold(target, start, way * frame as f32 / frames as f32, FRAME);
        }
        body.let_go();
        settle(body);
    }

    fn settle(body: &mut Body) {
        let target = Pose::new(pos2(300.0, 300.0), 400.0);
        let frames = (0..600).take_while(|_| body.glide(target, FRAME)).count();
        assert!(frames < 180, "it takes {frames} frames to come to rest");
    }

    #[test]
    fn a_card_swings_back_unless_it_is_turned_far() {
        let mut card = card();
        drag(&mut card, vec2(90.0, -60.0), 40);
        assert!(!card.shows_back());
        assert_eq!(card.pose.tilt, Vec2::ZERO);
        drag(&mut card, vec2(330.0, 20.0), 40);
        assert!(card.shows_back());
        card.face_up();
        settle(&mut card);
        assert!(!card.shows_back());
    }

    #[test]
    fn a_flick_turns_a_card_over() {
        for way in [vec2(110.0, 0.0), vec2(-110.0, 30.0)] {
            let mut card = card();
            drag(&mut card, way, 5);
            assert!(card.shows_back(), "after {way:?}");
        }
    }

    #[test]
    fn a_card_cannot_be_tipped_over_the_top() {
        let mut card = card();
        let target = card.pose;
        card.hold(target, Vec2::ZERO, vec2(0.0, -5000.0), FRAME);
        assert!(card.pose.tilt.y < 1.2);
        // However fast it was.
        card.let_go();
        for _ in 0..60 {
            card.glide(target, FRAME);
            assert!(card.pose.tilt.y.abs() < 1.5, "{:?}", card.pose.tilt);
        }
    }

    #[test]
    fn slow_frames_do_not_make_it_go_wild() {
        let mut card = card();
        card.turn_over();
        let target = card.pose;
        for _ in 0..100 {
            card.glide(target, 0.05);
            assert!(card.pose.tilt.x.abs() < 1.3 * PI, "{:?}", card.pose.tilt);
        }
        assert!((card.pose.tilt.x - PI).abs() < 0.01);
    }
}
