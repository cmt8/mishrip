//! Game configuration: format and the numbers that vary by format (docs/decisions.md D-004).

use crate::ids::PlayerId;
use alloc::{collections::BTreeMap, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    /// Traditional 60-card constructed (1v1).
    Constructed,
    /// Commander (CR 903). Command zone, tax and commander damage arrive in M3.
    Commander,
}

/// D-2522. Which questions the game asks. A saved stream has no
/// implicit answers for questions introduced after it was recorded.
/// This is independent of the Comprehensive Rules publication date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecisionVersion {
    /// Resolve simultaneous battlefield deaths in arrival order.
    V1,
    /// Also order simultaneous battlefield departures by owner.
    V2,
    /// Order every simultaneous graveyard batch after replacements.
    V3,
}

impl DecisionVersion {
    pub const CURRENT: Self = Self::V3;

    /// D-2547. V1 and V2 still use the individual instructions
    /// that originally asked graveyard questions.
    pub(crate) fn orders_all_arrivals(self) -> bool {
        match self {
            Self::V1 | Self::V2 => false,
            Self::V3 => true,
        }
    }

    /// D-2549. Previous internal logs included all exile printings.
    /// Client projections keep private cards hidden in every version.
    pub(crate) fn legacy_exile_reveals(self) -> bool {
        match self {
            Self::V1 | Self::V2 => true,
            Self::V3 => false,
        }
    }

    fn original() -> Self {
        Self::V1
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GameConfig {
    pub format: Format,
    pub num_players: u8,
    /// CR 103.4 (2026-11-06): 20 normally; 40 in Commander (CR 103.4c).
    pub starting_life: i32,
    /// CR 103.5 (2026-11-06): normally seven.
    pub starting_hand_size: u32,
    /// CR 402.2 (2026-11-06): normally seven.
    pub max_hand_size: u32,
    /// Absent in saves that predate explicit decision versions.
    #[serde(default = "DecisionVersion::original")]
    pub decision_version: DecisionVersion,
    /// CR 123.2a. Optional, ordered, constructed registrations. Omit
    /// a seat that does not use stickers. Selection occurs during setup.
    #[serde(default)]
    pub name_sticker_sheets: BTreeMap<PlayerId, Vec<card_model::NameStickerSheet>>,
}

crate::hash::serialize_with_extensions!(GameConfig {
    fields: [format, num_players, starting_life, starting_hand_size, max_hand_size],
    added: [
        decision_version => *decision_version != DecisionVersion::V1,
        name_sticker_sheets => !name_sticker_sheets.is_empty(),
    ],
});

impl GameConfig {
    pub fn constructed_1v1() -> Self {
        GameConfig {
            format: Format::Constructed,
            num_players: 2,
            starting_life: 20,
            starting_hand_size: 7,
            max_hand_size: 7,
            decision_version: DecisionVersion::CURRENT,
            name_sticker_sheets: BTreeMap::new(),
        }
    }

    /// A free-for-all multiplayer game (CR 806) with the attack-multiple-players option
    /// (CR 802) and constructed decks: 20 life (CR 103.4).
    pub fn free_for_all(num_players: u8) -> Self {
        GameConfig {
            format: Format::Constructed,
            num_players,
            starting_life: 20,
            starting_hand_size: 7,
            max_hand_size: 7,
            decision_version: DecisionVersion::CURRENT,
            name_sticker_sheets: BTreeMap::new(),
        }
    }

    pub fn commander(num_players: u8) -> Self {
        GameConfig {
            format: Format::Commander,
            num_players,
            starting_life: 40,
            starting_hand_size: 7,
            max_hand_size: 7,
            decision_version: DecisionVersion::CURRENT,
            name_sticker_sheets: BTreeMap::new(),
        }
    }

    /// "Multiplayer" in the CR sense: more than two players (CR 103.5c, 103.8).
    pub fn is_multiplayer(&self) -> bool {
        self.num_players > 2
    }
}
