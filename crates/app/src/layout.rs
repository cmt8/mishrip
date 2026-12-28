//! What kind of screen the game is on, and how much of it goes to the buttons.

use eframe::egui::{Rect, Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// A phone in one hand, or a narrow window. The thumb is at the bottom.
    Upright,
    /// A phone on its side, held with both hands. There is hardly any height to spare.
    Low,
    /// A tablet or a desktop.
    Wide,
}

impl Screen {
    pub fn of(size: Vec2) -> Self {
        // Half the screen of a phone can also be wider than high, but has no room for two columns.
        if size.y < 480.0 && size.x > 1.4 * size.y {
            Self::Low
        } else if size.x < 680.0 {
            Self::Upright
        } else {
            Self::Wide
        }
    }

    /// Whether it is that of a phone, where all that the thumb should reach has to be large.
    pub fn is_small(self) -> bool {
        self != Self::Wide
    }

    /// The height of the row at the top, with the logo.
    pub fn header(self) -> f32 {
        match self {
            Self::Upright => 58.0,
            Self::Low => 48.0,
            Self::Wide => 60.0,
        }
    }

    /// The height of the row at the bottom, with the keys.
    pub fn bar(self) -> f32 {
        match self {
            Self::Upright => 74.0,
            Self::Low => 60.0,
            Self::Wide => 62.0,
        }
    }

    /// The height of the keys in it.
    pub fn key(self) -> f32 {
        match self {
            Self::Upright => 58.0,
            Self::Low => 50.0,
            Self::Wide => 48.0,
        }
    }
}

/// How far text and buttons stay away from the sides of an area.
pub fn side_margin(area: Rect) -> f32 {
    (0.03 * area.width()).clamp(12.0, 32.0)
}

/// The part of an area that is for text and buttons.
pub fn inside(area: Rect) -> Rect {
    area.shrink2(vec2(side_margin(area), 0.0))
}

/// Takes the row with the keys off the bottom of an area.
pub fn above_bar(area: Rect, screen: Screen) -> (Rect, Rect) {
    area.split_top_bottom_at_y(area.bottom() - screen.bar())
}

/// On a phone on its side, the player holds things from the top of the screen to the bottom.
/// Returns where, and what is left next to that.
pub fn beside_hand(area: Rect) -> (Rect, Rect) {
    const GAP: f32 = 24.0;
    const EDGE: f32 = 10.0;
    let width = (0.70 * area.height()).min(0.45 * area.width());
    let (hand, rest) = area.split_left_right_at_x(area.left() + width);
    let rest = Rect::from_min_max(rest.min + vec2(GAP, EDGE), rest.max);
    (hand.shrink2(vec2(0.0, EDGE)), rest)
}
