//! Draws a sealed booster pack, and tears it open.

use eframe::egui::{
    Color32, ColorImage, Context, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke,
    TextureHandle, Vec2,
    emath::Rot2,
    epaint::{RectShape, Vertex},
    lerp, pos2, vec2,
};

use crate::{images, theme};

/// Width over height of a pack.
pub const ASPECT: f32 = 0.56;

/// How far down it tears, as a share of the height: just below the crimped end.
const TEAR: f32 = 0.112;
/// Points along the ragged edge.
const JAGS: usize = 84;

macro_rules! pictures {
    ($($file:literal)*) => {
        &[$(($file, include_bytes!(concat!("../assets/packs/", $file)))),*]
    };
}

/// Pictures of closed packs, under the names that products use for them.
const PICTURES: &[(&str, &[u8])] = pictures![
    "lea.webp"
    "2ed.webp"
    "arn.webp"
    "tdm-collector.webp"
    "eoe-collector.webp"
    "ecl-collector.webp"
    "sos-collector.webp"
    "fra-collector.webp"
];

/// A horizontal stretch of the pack, from 0 at the left edge to 1 at the right.
type Span = (f32, f32);

/// The outside of a pack.
#[derive(Clone)]
pub struct Skin {
    texture: TextureHandle,
    /// Where the pack begins and ends along the tear line. The rest is transparent.
    sides: Span,
}

impl Skin {
    pub fn new(ctx: &Context, file: &str) -> Self {
        let picture = picture(file);
        Self {
            sides: sides(&picture),
            texture: ctx.load_texture(file, picture, images::SMOOTH),
        }
    }
}

fn picture(name: &str) -> ColorImage {
    let (_, bytes) = PICTURES
        .iter()
        .find(|(file, _)| *file == name)
        .unwrap_or_else(|| panic!("{name} is missing from PICTURES"));
    images::decode(bytes).expect("the picture is broken")
}

fn sides(picture: &ColorImage) -> Span {
    let width = picture.width();
    let row = (picture.height() as f32 * TEAR) as usize * width;
    let row = &picture.pixels()[row..row + width];
    let opaque = |pixel: &Color32| pixel.a() > 127;
    let first = row.iter().position(opaque).unwrap_or(0);
    let last = row.iter().rposition(opaque).unwrap_or(width);
    (first as f32 / width as f32, last as f32 / width as f32)
}

#[derive(Clone, Copy)]
pub struct Wrapper<'a> {
    pub skin: &'a Skin,
    pub rect: Rect,
    /// Torn starting from the right instead of the left.
    pub from_right: bool,
}

impl Wrapper<'_> {
    /// The pack in one piece, torn open as far as `tear` goes from 0 to 1.
    pub fn paint(&self, painter: &Painter, tear: f32) {
        self.paint_shadow(painter, if tear > 0.0 { TEAR } else { 0.0 });
        painter.add(self.body());
        let (torn, kept, hinge) = if self.from_right {
            ((1.0 - tear, 1.0), (0.0, 1.0 - tear), 1.0 - tear)
        } else {
            ((0.0, tear), (tear, 1.0), tear)
        };
        if tear < 1.0 {
            painter.add(self.strip(kept));
        }
        if tear > 0.0 {
            let lift = 0.10 + 0.42 * tear;
            let lift = Rot2::from_angle(if self.from_right { -lift } else { lift });
            painter.add(Shape::line(self.tear_edge(torn), raw_edge()));
            self.paint_flap(painter, torn, self.point(hinge, TEAR), lift, Vec2::ZERO);
        }
    }

    /// The pack after the strip along the top has come off.
    pub fn paint_open(&self, painter: &Painter) {
        self.paint_shadow(painter, TEAR);
        painter.add(self.body());
    }

    /// That strip, flying away as `t` goes from 0 to 1.
    pub fn paint_loose_strip(&self, painter: &Painter, t: f32) {
        let side = if self.from_right { -1.0 } else { 1.0 };
        let hinge = self.point(if self.from_right { 0.0 } else { 1.0 }, TEAR);
        let throw = self.rect.width() * vec2(side * 0.9 * t, -0.9 * t + 1.5 * t * t);
        let turn = Rot2::from_angle(side * (0.52 + 1.6 * t));
        let mut painter = painter.clone();
        painter.set_opacity(1.0 - theme::smooth(t * 1.6 - 0.6));
        self.paint_flap(&painter, (0.0, 1.0), hinge, turn, throw);
    }

    /// Where to tear, for a pack that is still closed.
    pub fn paint_guide(&self, painter: &Painter, strength: f32) {
        let ends = [self.point(0.05, TEAR), self.point(0.95, TEAR)];
        // Both a light and a dark line, to show up on any pack.
        for (offset, line) in [(1.0, Color32::BLACK), (0.0, Color32::WHITE)] {
            let line = Stroke::new(1.5, line.gamma_multiply(0.75 * strength));
            let ends = ends.map(|at| at + vec2(0.0, offset));
            painter.extend(Shape::dashed_line(&ends, line, 6.0, 5.0));
        }
    }

    /// The shadow of the pack from `top` down.
    fn paint_shadow(&self, painter: &Painter, top: f32) {
        let depth = self.rect.height() * 0.018;
        let rect = self.rect.with_min_y(self.point(0.0, top).y);
        painter.add(
            RectShape::filled(
                rect.shrink(depth).translate(vec2(0.0, depth * 1.6)),
                CornerRadius::ZERO,
                Color32::from_black_alpha(150),
            )
            .with_blur_width(depth * 3.0),
        );
    }

    /// Part of the strip that has come loose: turned around `hinge`, then moved.
    fn paint_flap(&self, painter: &Painter, span: Span, hinge: Pos2, turn: Rot2, throw: Vec2) {
        let mut mesh = self.strip(span);
        mesh.rotate(turn, hinge);
        mesh.translate(throw);
        painter.add(mesh);
        let edge = self.tear_edge(span).into_iter();
        let edge = edge.map(|point| hinge + turn * (point - hinge) + throw);
        painter.add(Shape::line(edge.collect(), raw_edge()));
    }

    /// Everything below the tear line.
    fn body(&self) -> Mesh {
        self.patch((0.0, 1.0), tear_line, |_| 1.0)
    }

    /// Part of the strip above it.
    fn strip(&self, span: Span) -> Mesh {
        self.patch(span, |_| 0.0, tear_line)
    }

    fn tear_edge(&self, (start, end): Span) -> Vec<Pos2> {
        let span = (start.max(self.skin.sides.0), end.min(self.skin.sides.1));
        if span.0 >= span.1 {
            return Vec::new();
        }
        steps(span).map(|u| self.point(u, tear_line(u))).collect()
    }

    /// The place `u` of the way across the pack and `v` of the way down.
    fn point(&self, u: f32, v: f32) -> Pos2 {
        pos2(lerp(self.rect.x_range(), u), lerp(self.rect.y_range(), v))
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

/// How far down the ragged tear is, `u` of the way across.
fn tear_line(u: f32) -> f32 {
    TEAR + 0.0035 * theme::jitter((u * JAGS as f32).round() as usize)
}

/// The torn edge of the foil.
fn raw_edge() -> Stroke {
    Stroke::new(1.5, Color32::from_white_alpha(200))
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
            let (left, right) = sides(&picture);
            assert!(
                left < 0.1 && right > 0.9,
                "{file} is too narrow where it tears"
            );
        }
    }
}
