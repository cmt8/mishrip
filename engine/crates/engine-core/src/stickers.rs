//! CR 103.2d and 123.2. Constructed sticker-sheet registration and access.
//! Only name slots are modeled. They have no ticket costs.
use crate::{Event, GameConfig, GameState, PlayerId, engine::SetupError};
use alloc::{collections::BTreeSet, vec::Vec};
use card_model::NameStickerSheet;

pub(crate) fn validate(config: &GameConfig) -> Result<(), SetupError> {
    for (&player, sheets) in &config.name_sticker_sheets {
        if player.0 >= config.num_players
            || sheets.len() < 10
            || sheets.len() > u32::MAX as usize
            || !sheets.iter().all(NameStickerSheet::well_formed)
            || sheets.iter().collect::<BTreeSet<_>>().len() != sheets.len()
        {
            return Err(SetupError::InvalidStickerSheets(player));
        }
    }
    Ok(())
}

/// Use the first three steps of Fisher–Yates. The registered order
/// belongs to the game inputs and is never changed by the selection.
pub(crate) fn reveal(st: &mut GameState, player: PlayerId) {
    let Some(sheets) = st.config.name_sticker_sheets.get(&player) else {
        return;
    };
    if st.player(player).selected_sticker_sheets.is_some() {
        return;
    }
    let mut pool: Vec<u32> = (0..sheets.len() as u32).collect();
    let selected = core::array::from_fn(|_| {
        let i = st.rng.below(pool.len() as u64) as usize;
        pool.swap_remove(i)
    });
    let sheets = sheets.clone();
    st.player_mut(player).selected_sticker_sheets = Some(selected);
    st.emit(Event::StickerSheetsRevealed {
        player,
        sheets,
        selected,
    });
}

/// The three revealed sheets remain public. Indices within this
/// slice identify the player's slots for the duration of the game.
pub fn active(st: &GameState, player: PlayerId) -> Option<[&NameStickerSheet; 3]> {
    let indices = st.player(player).selected_sticker_sheets?;
    let sheets = st.config.name_sticker_sheets.get(&player)?;
    Some(indices.map(|i| &sheets[i as usize]))
}

use crate::{ObjectId, Timestamp, zones::Zone};
use alloc::string::String;
use serde::{Deserialize, Serialize};

/// The slot is stable even when two available stickers have identical words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NameStickerId {
    /// Index into the three selected sheets, not the registration.
    pub sheet: u8,
    pub slot: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameSticker {
    pub id: NameStickerId,
    pub after: u32,
    pub timestamp: Timestamp,
}

impl NameStickerId {
    pub fn word(self, st: &GameState, owner: PlayerId) -> Option<&str> {
        let sheets = active(st, owner)?;
        Some(
            sheets
                .get(self.sheet as usize)?
                .names
                .get(self.slot as usize)?
                .as_str(),
        )
    }
}

/// CR 123.3. Count each physical slot exactly once. Phased-out
/// objects retain their stickers even while not in the battlefield list.
pub fn available(st: &GameState, player: PlayerId) -> Vec<NameStickerId> {
    if active(st, player).is_none() {
        return Vec::new();
    }
    let used: BTreeSet<_> = st
        .objects
        .values()
        .filter(|o| o.owner == player)
        .flat_map(|o| o.name_stickers.iter().map(|s| s.id))
        .collect();
    (0..3)
        .flat_map(|sheet| (0..3).map(move |slot| NameStickerId { sheet, slot }))
        .filter(|id| !used.contains(id))
        .collect()
}

/// CR 400.2, 123.5. A card can be visible in a hidden zone.
pub(crate) fn retains(zone: Zone) -> bool {
    !matches!(zone, Zone::Hand | Zone::Library)
}

fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split_whitespace()
        .filter(|w| !w.bytes().all(|b| b == b'_'))
}

pub(crate) fn boundaries(name: &str) -> core::ops::RangeInclusive<u32> {
    0..=words(name).count() as u32
}

/// CR 123.6a–c. If a new base name is shorter, append to it without
/// changing the stored position. A second sticker sees the first's words.
pub(crate) fn insert(name: &str, word: &str, after: u32) -> String {
    let mut current: Vec<_> = words(name).collect();
    current.insert(current.len().min(after as usize), word);
    current.join(" ")
}

impl NameSticker {
    pub(crate) fn apply(self, st: &GameState, owner: PlayerId, name: &mut String) {
        if let Some(word) = self.id.word(st, owner) {
            *name = insert(name, word, self.after);
        }
    }
}

pub(crate) fn place(
    st: &mut GameState,
    player: PlayerId,
    object: ObjectId,
    id: NameStickerId,
    after: u32,
) {
    if !st
        .objects
        .get(&object)
        .is_some_and(|o| o.owner == player && o.zone == Zone::Battlefield)
        || !available(st, player).contains(&id)
        || !boundaries(&crate::layers::chars(st, object).name).contains(&after)
    {
        return;
    }
    let sticker = NameSticker {
        id,
        after,
        timestamp: st.alloc_timestamp(),
    };
    st.object_mut(object).name_stickers.push(sticker);
    st.layer_cache.invalidate();
    let name = crate::layers::chars(st, object).name;
    st.emit(Event::NameStickerPlaced {
        player,
        object,
        sticker,
        name,
    });
}
