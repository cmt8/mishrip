//! Signs that take less room than words: what is special about a place in a pack, and small round
//! buttons.

use eframe::egui::{
    Color32, CornerRadius, CursorIcon, FontId, Painter, Pos2, Response, Sense, Stroke, Ui,
    WidgetInfo, accesskit::Role, vec2,
};
use mishrip_core::{Place, Rarity};

use crate::odds::percent;
use crate::theme;

/// Paints a sign with its middle at a point, wherever its font puts it on the line.
pub fn paint(painter: &Painter, sign: &str, font: FontId, middle: Pos2, colour: Color32) {
    let sign = painter.layout_no_wrap(sign.to_owned(), font, colour);
    let corner = middle - sign.mesh_bounds.center().to_vec2();
    painter.galley(corner, sign, colour);
}

/// What sets a place in a pack apart from the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The scarcest cards of all turn up here.
    Hit,
    /// The card is always rare, or better.
    Rare,
    /// It is now and then.
    Perhaps,
    /// A token lies here, and no card to play with.
    Token,
}

impl Mark {
    pub fn of(place: Place) -> Option<Self> {
        match place.rare {
            _ if place.hit => Some(Self::Hit),
            // In Unlimited, 4 of the 121 rares are Islands.
            rare if rare > 0.9 => Some(Self::Rare),
            rare if rare > 0.045 => Some(Self::Perhaps),
            // Many newer packs have an art card in its place now and then.
            _ => (place.token > 0.5).then_some(Self::Token),
        }
    }

    pub fn sign(self) -> &'static str {
        match self {
            Self::Hit => "★",
            Self::Rare => "◆",
            Self::Perhaps => "◇",
            // Like the chip that it stands for.
            Self::Token => "◉",
        }
    }

    pub fn colour(self) -> Color32 {
        match self {
            Self::Hit => theme::HIT,
            Self::Rare | Self::Perhaps => theme::rarity(Rarity::Rare),
            Self::Token => theme::rarity(Rarity::Extra),
        }
    }

    /// What it says next to the sign, where there is room.
    pub fn word(self) -> &'static str {
        match self {
            Self::Hit => "Hit",
            Self::Rare => "Rare",
            Self::Perhaps => "Rare?",
            Self::Token => "Token",
        }
    }

    /// The whole story.
    pub fn meaning(self, place: Place) -> String {
        let (always, often, chance) = match self {
            Self::Token => ("Always a token.", "A token", place.token),
            _ => ("Always rare or better.", "Rare or better", place.rare),
        };
        let chance = match chance {
            chance if chance > 0.999 => always.to_owned(),
            chance => format!("{often} in {} of all packs.", percent(chance)),
        };
        match self {
            Self::Hit => format!("The hit slot: the scarcest cards turn up here. {chance}"),
            _ => chance,
        }
    }
}

/// An "i" in a circle, for what only some players want to know.
pub fn info(ui: &mut Ui, label: &str) -> Response {
    let (response, colour) = round(ui, label);
    let (painter, middle) = (ui.painter(), response.rect.center());
    painter.circle_stroke(middle, 9.5, Stroke::new(1.5, colour));
    paint(painter, "i", theme::serif(14.0), middle, colour);
    response
}

/// A loudspeaker, which is crossed out while the sound is off.
pub fn loudspeaker(ui: &mut Ui, muted: bool) -> Response {
    let (sign, label) = match muted {
        true => ("🔇", "Turn the sound on"),
        false => ("🔊", "Turn the sound off"),
    };
    let (response, colour) = round(ui, label);
    let middle = response.rect.center();
    paint(ui.painter(), sign, theme::body(19.0), middle, colour);
    response
}

/// A button that is no more than a sign, and the colour to paint it in. A finger needs more room
/// than the sign takes.
fn round(ui: &mut Ui, label: &str) -> (Response, Color32) {
    const SIZE: f32 = 34.0;
    let (rect, response) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let active = response.hovered() || response.has_focus();
    if active {
        let corners = CornerRadius::same((SIZE / 2.0) as u8);
        let fill = theme::MAT_LINE.gamma_multiply(0.14);
        ui.painter().rect_filled(rect, corners, fill);
    }
    let colour = if active { theme::BLADE } else { theme::INK_DIM };
    (response.on_hover_cursor(CursorIcon::PointingHand), colour)
}
