//! Just enough geometry for things that can be turned in the hand.
//!
//! Lengths are in points like everything on screen, but counted from the middle of the
//! window, with y pointing up and z from the mat towards the eye.

use eframe::egui::{Pos2, Rect, Vec2, vec2};

/// How far the eye is from the mat, in heights of the window.
pub const EYE: f32 = 2.2;
/// The lamp that casts the shadows: where it is and how large, in heights of the window.
pub const MAIN_LAMP: Vec3 = Vec3::new(-0.52, 0.80, 1.35);
pub const MAIN_LAMP_SIZE: f32 = 0.26;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// `self` and `other` in the given amounts.
    pub fn mix(self, amount: f32, other: Self, of_other: f32) -> Self {
        Self::new(
            self.x * amount + other.x * of_other,
            self.y * amount + other.y * of_other,
            self.z * amount + other.z * of_other,
        )
    }
}

/// Where the x, y and z of a thing point when it is turned.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Turn {
    /// Lying on the mat, turned clockwise by `roll`; then its face to the right by `yaw`;
    /// then upwards by `pitch`. All in radians.
    pub fn new(yaw: f32, pitch: f32, roll: f32) -> Self {
        let tip = |v: Vec3| {
            let (sin, cos) = pitch.sin_cos();
            Vec3::new(v.x, v.y * cos + v.z * sin, v.z * cos - v.y * sin)
        };
        let (sin, cos) = yaw.sin_cos();
        let right = tip(Vec3::new(cos, 0.0, -sin));
        let up = tip(Vec3::new(0.0, 1.0, 0.0));
        let (roll_sin, roll_cos) = roll.sin_cos();
        Self {
            x: right.mix(roll_cos, up, -roll_sin),
            y: right.mix(roll_sin, up, roll_cos),
            z: tip(Vec3::new(sin, 0.0, cos)),
        }
    }

    /// From the thing's own directions to those of the world.
    pub fn apply(&self, v: Vec3) -> Vec3 {
        self.x.mix(v.x, self.y, v.y).mix(1.0, self.z, v.z)
    }
}

/// The window, looked through from above its middle.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub window: Rect,
}

impl View {
    pub fn eye(self) -> Vec3 {
        Vec3::new(0.0, 0.0, EYE * self.window.height())
    }

    /// How much smaller something has to be to look the same size `lift` above the mat.
    pub fn shrink(self, lift: f32) -> f32 {
        1.0 - lift / self.eye().z
    }

    /// The point that is seen at `at` on screen and is `lift` above the mat.
    pub fn place(self, at: Pos2, lift: f32) -> Vec3 {
        let off = (at - self.window.center()) * self.shrink(lift);
        Vec3::new(off.x, -off.y, lift)
    }

    /// Where a point is seen on screen.
    pub fn project(self, point: Vec3) -> Pos2 {
        let nearer = 1.0 / self.shrink(point.z.min(0.95 * self.eye().z));
        self.window.center() + vec2(point.x, -point.y) * nearer
    }

    /// Where the main lamp throws the shadow of a point.
    pub fn shadow(self, point: Vec3) -> Pos2 {
        let scale = self.window.height();
        let lamp = MAIN_LAMP.mix(scale, MAIN_LAMP, 0.0);
        let way = lamp.z / (lamp.z - point.z.min(0.9 * lamp.z));
        let at = vec2(
            lamp.x + (point.x - lamp.x) * way,
            lamp.y + (point.y - lamp.y) * way,
        );
        self.window.center() + vec2(at.x, -at.y)
    }
}

/// The smallest area with all of these points.
pub fn around(points: impl IntoIterator<Item = Pos2>) -> Rect {
    let mut area = Rect::NOTHING;
    for point in points {
        area.extend_with(point);
    }
    area
}

/// The corners of a rectangle around the middle of a thing.
pub fn corners(size: Vec2) -> [Vec3; 4] {
    let (x, y) = (size.x / 2.0, size.y / 2.0);
    [(-x, y), (x, y), (x, -y), (-x, -y)].map(|(x, y)| Vec3::new(x, y, 0.0))
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    const VIEW: View = View {
        window: Rect::from_min_max(Pos2::ZERO, pos2(1000.0, 800.0)),
    };

    #[test]
    fn turning_keeps_directions_at_right_angles() {
        for (yaw, pitch, roll) in [(0.3, -0.2, 0.0), (2.0, 0.9, 0.4), (-3.1, -1.2, 1.0)] {
            let turn = Turn::new(yaw, pitch, roll);
            for (one, other, expected) in [
                (turn.x, turn.x, 1.0),
                (turn.y, turn.y, 1.0),
                (turn.z, turn.z, 1.0),
                (turn.x, turn.y, 0.0),
                (turn.y, turn.z, 0.0),
                (turn.z, turn.x, 0.0),
            ] {
                assert!((one.dot(other) - expected).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn a_face_turns_the_way_it_is_pushed() {
        let faces = |yaw, pitch| Turn::new(yaw, pitch, 0.0).z;
        assert!(faces(0.3, 0.0).x > 0.0, "to the right");
        assert!(faces(0.0, 0.3).y > 0.0, "upwards");
        // On screen, clockwise takes the top edge to the right.
        assert!(Turn::new(0.0, 0.0, 0.3).y.x > 0.0);
    }

    #[test]
    fn lifting_a_thing_does_not_move_it_on_screen() {
        for lift in [0.0, 40.0, 300.0] {
            let at = pos2(120.0, 700.0);
            let seen = VIEW.project(VIEW.place(at, lift));
            assert!(seen.distance(at) < 0.01, "{seen:?} at a height of {lift}");
        }
    }
}
