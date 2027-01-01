//! Non-card game pieces supplied with a deck.
use alloc::string::String;
use serde::{Deserialize, Serialize};

/// CR 123.2. The three free name slots, in sheet order. A single
/// slot can supply several words. Other kinds of stickers are separate.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NameStickerSheet {
    pub names: [String; 3],
}

impl NameStickerSheet {
    /// Only canonical, nonempty words are valid setup inputs. The caller
    /// supplies actual sheet definitions, just as for a card catalog.
    pub fn well_formed(&self) -> bool {
        self.names.iter().all(|name| {
            name.split(' ').all(|word| {
                !word.is_empty()
                    && word.chars().any(|c| c.is_alphabetic())
                    && !word.chars().any(|c| c.is_control() || c.is_whitespace())
            })
        })
    }
}
