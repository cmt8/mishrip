//! Signs for what is special about a place in a pack, which take less room than words.

use eframe::egui::{Color32, FontId, Painter, Pos2};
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
    Headliner,
    /// The card is always rare, or better.
    Rare,
    /// It is now and then.
    Perhaps,
    /// A token lies here, and no card to play with.
    Token,
}

impl Mark {
    /// Every one there is, and what it stands for.
    pub const ALL: [(Self, &str); 4] = [
        (
            Self::Headliner,
            "the headliner slot, with the scarcest cards",
        ),
        (Self::Rare, "always rare or better"),
        (Self::Perhaps, "rare or better now and then"),
        (Self::Token, "the token"),
    ];

    pub fn of(place: Place) -> Option<Self> {
        match place.rare {
            _ if place.headliner => Some(Self::Headliner),
            // In Unlimited, 4 of the 121 rares are Islands.
            rare if rare > 0.9 => Some(Self::Rare),
            rare if rare > 0.045 => Some(Self::Perhaps),
            // Many newer packs have an art card in its place now and then.
            _ => (place.token > 0.5).then_some(Self::Token),
        }
    }

    pub fn sign(self) -> &'static str {
        match self {
            Self::Headliner => "★",
            Self::Rare => "◆",
            Self::Perhaps => "◇",
            // Like the chip that it stands for.
            Self::Token => "◉",
        }
    }

    pub fn colour(self) -> Color32 {
        match self {
            Self::Headliner => theme::HEADLINER,
            Self::Rare | Self::Perhaps => theme::rarity(Rarity::Rare),
            Self::Token => theme::rarity(Rarity::Extra),
        }
    }

    /// What it is called.
    pub fn word(self) -> &'static str {
        match self {
            Self::Headliner => "Headliner",
            Self::Rare => "Rare",
            Self::Perhaps => "Maybe rare",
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
            chance => format!("{often} in {} of packs.", percent(chance)),
        };
        match self {
            Self::Headliner => format!("Headliner: the scarcest cards. {chance}"),
            _ => chance,
        }
    }
}
