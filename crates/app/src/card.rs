//! Draws a card lying on the mat.
//!
//! Scryfall's image guidelines set the rules here: pictures of cards may not be skewed,
//! recoloured or drawn over. So a card only ever moves, turns and scales evenly, and a foil
//! shimmers around its edge instead of across its face.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use eframe::egui::{
    Align, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
    ecolor::Hsva,
    emath::Rot2,
    epaint::{Mesh, RectShape},
    pos2,
    text::LayoutJob,
    vec2,
};
use mishrip_core::{Card, Finish};

use crate::images::Picture;
use crate::theme;

/// Width over height of Scryfall's card pictures.
pub const ASPECT: f32 = 672.0 / 936.0;

/// Where a card is and how it lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub center: Pos2,
    pub height: f32,
    /// Clockwise, in radians.
    pub angle: f32,
}

impl Pose {
    pub fn new(center: Pos2, height: f32) -> Self {
        Self {
            center,
            height,
            angle: 0.0,
        }
    }

    /// The area the card covers when lying straight.
    pub fn rect(self) -> Rect {
        Rect::from_center_size(self.center, vec2(self.height * ASPECT, self.height))
    }

    /// Glides towards `target` and says whether it is still on its way.
    pub fn approach(&mut self, target: Self, seconds: f32) -> bool {
        let step = 1.0 - (-13.0 * seconds).exp();
        self.center += (target.center - self.center) * step;
        self.height += (target.height - self.height) * step;
        self.angle += (target.angle - self.angle) * step;
        let moving = self.center.distance(target.center) > 0.3
            || (self.height - target.height).abs() > 0.3
            || (self.angle - target.angle).abs() > 0.001;
        if !moving {
            *self = target;
        }
        moving
    }
}

pub struct CardView<'a> {
    pub card: &'a Card,
    pub finish: Finish,
    pub picture: &'a Picture,
    pub time: f64,
}

impl CardView<'_> {
    pub fn paint(&self, painter: &Painter, pose: Pose) {
        let rect = pose.rect();
        let radius = rect.width() * 0.051;
        let corners = CornerRadius::same(radius.round() as u8);

        let depth = pose.height * 0.012 + 1.5;
        painter.add(
            RectShape::filled(
                rect.translate(vec2(0.0, depth)),
                corners,
                Color32::from_black_alpha(130),
            )
            .with_blur_width(depth * 3.5)
            .with_angle(pose.angle),
        );
        if self.finish != Finish::Nonfoil {
            painter.add(self.shimmer(pose, radius));
        }
        match self.picture {
            Picture::Ready(texture) => {
                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                painter.add(
                    RectShape::filled(rect, CornerRadius::ZERO, Color32::WHITE)
                        .with_texture(texture.id(), whole)
                        .with_angle(pose.angle)
                        .with_round_to_pixels(false),
                );
            }
            Picture::Loading | Picture::Failed => self.paint_blank(painter, pose, corners),
        }
    }

    fn paint_blank(&self, painter: &Painter, pose: Pose, corners: CornerRadius) {
        let rect = pose.rect();
        let line = Stroke::new(1.0, theme::rarity(self.card.rarity).gamma_multiply(0.5));
        painter.add(
            RectShape::new(rect, corners, theme::MAT, line, StrokeKind::Inside)
                .with_angle(pose.angle),
        );
        if pose.height < 180.0 {
            return;
        }
        let status = match self.picture {
            Picture::Failed => "Picture did not load",
            _ => "Loading picture",
        };
        let width = rect.width() * 0.8;
        let name = centered(&self.card.name, theme::serif(19.0), theme::INK, width);
        let name = painter.layout_job(name);
        let below = rect.center() + vec2(0.0, name.size().y / 2.0 + 8.0);
        painter.galley(
            rect.center() - vec2(0.0, name.size().y / 2.0),
            name,
            theme::INK,
        );
        let status = centered(status, theme::body(13.0), theme::INK_DIM, width);
        painter.galley(below, painter.layout_job(status), theme::INK_DIM);
    }

    /// A thin bright edge just outside the picture that fades into a glow.
    fn shimmer(&self, pose: Pose, radius: f32) -> Shape {
        let points = outline(pose.rect(), radius);
        let strong = match self.finish {
            Finish::Nonfoil | Finish::Foil | Finish::Galaxy => false,
            Finish::SilverScroll | Finish::GoldStamped => false,
            Finish::DoubleRainbow | Finish::Fracture | Finish::Facet => true,
            Finish::Halo | Finish::Dragonscale | Finish::Singularity => true,
        };
        let edge = (pose.height * if strong { 0.011 } else { 0.007 }).max(1.5);
        let glow = edge * if strong { 6.0 } else { 3.5 };
        let mut mesh = Mesh::default();
        let count = points.len() as u32;
        for (i, &(point, out)) in points.iter().enumerate() {
            let colour = self.shimmer_colour(i as f32 / count as f32);
            mesh.colored_vertex(point - out, colour);
            mesh.colored_vertex(point + out * edge, colour);
            let faint = colour.gamma_multiply(0.45);
            mesh.colored_vertex(point + out * edge, faint);
            mesh.colored_vertex(point + out * (edge + glow), Color32::TRANSPARENT);
            let (here, next) = (i as u32 * 4, (i as u32 + 1) % count * 4);
            for side in [0, 2] {
                mesh.add_triangle(here + side, here + side + 1, next + side);
                mesh.add_triangle(next + side, here + side + 1, next + side + 1);
            }
        }
        mesh.rotate(Rot2::from_angle(pose.angle), pose.center);
        Shape::mesh(mesh)
    }

    /// `around` runs from 0 to 1 along the edge of the card.
    fn shimmer_colour(&self, around: f32) -> Color32 {
        let cycle = |seconds: f64| (self.time / seconds).fract() as f32;
        let rainbow = |turns: f32, seconds: f64, saturation: f32| {
            let hue = (around * turns + cycle(seconds)).fract();
            Hsva::new(hue, saturation, 1.0, 1.0).into()
        };
        // Broken into pieces, each with a colour of its own.
        let shards = |seconds: f64, saturation: f32| {
            let piece = (around * 20.0).floor();
            let hue = (piece * 0.382 + cycle(seconds)).fract();
            Hsva::new(hue, saturation, 1.0, 1.0).into()
        };
        // Between two colours, in waves.
        let metal = |dark: [u8; 3], bright: [u8; 3]| {
            let wave = ((around * 5.0 + cycle(4.0)) * TAU).sin();
            let [dark, bright] = [dark, bright].map(|[r, g, b]| Color32::from_rgb(r, g, b));
            dark.lerp_to_gamma(bright, 0.5 + 0.5 * wave)
        };
        match self.finish {
            Finish::Nonfoil => Color32::TRANSPARENT,
            Finish::Foil => rainbow(2.0, 9.0, 0.5),
            Finish::DoubleRainbow => rainbow(4.0, 4.0, 0.75),
            Finish::Halo => rainbow(1.0, 5.0, 0.35),
            Finish::Fracture => shards(6.0, 0.7),
            Finish::Facet => shards(8.0, 0.3),
            Finish::SilverScroll => metal([0x7c, 0x8a, 0x92], [0xf6, 0xfb, 0xff]),
            Finish::GoldStamped => metal([0x9a, 0x74, 0x24], [0xff, 0xe9, 0xa6]),
            Finish::Dragonscale => metal([0x1c, 0x7a, 0x56], [0xf2, 0xe0, 0x7a]),
            Finish::Galaxy => metal([0x52, 0x38, 0xb8], [0xf0, 0xb4, 0xff]),
            Finish::Singularity => metal([0x3c, 0x14, 0x78], [0xff, 0xa8, 0x48]),
        }
    }
}

/// Points along the edge of a rounded rectangle, each with the direction facing outwards.
pub fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    const ARC: usize = 6;
    const SIDE: usize = 9;
    let inner = rect.shrink(radius);
    let corners = [
        (inner.right_top(), -FRAC_PI_2),
        (inner.right_bottom(), 0.0),
        (inner.left_bottom(), FRAC_PI_2),
        (inner.left_top(), PI),
    ];
    let mut points = Vec::with_capacity(4 * (ARC + SIDE));
    for (i, &(corner, start)) in corners.iter().enumerate() {
        for step in 0..=ARC {
            let out = Vec2::angled(start + FRAC_PI_2 * step as f32 / ARC as f32);
            points.push((corner + out * radius, out));
        }
        let out = Vec2::angled(start + FRAC_PI_2);
        let next = corners[(i + 1) % corners.len()].0;
        for step in 1..SIDE {
            let along = corner.lerp(next, step as f32 / SIDE as f32);
            points.push((along + out * radius, out));
        }
    }
    points
}

/// Text centred on the position it is painted at.
pub fn centered(
    text: &str,
    font: eframe::egui::FontId,
    colour: Color32,
    wrap_width: f32,
) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, colour, wrap_width);
    job.halign = Align::Center;
    job
}
