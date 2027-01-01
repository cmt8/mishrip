//! Recognize linked instructions before describing the steps separately.

mod cards;
mod linked;
mod outcomes;
mod steps;
mod values;

use crate::{Effect, Mode};
use alloc::string::String;

pub(super) fn sequence(mode: &Mode, e: &Effect, v: &[Effect]) -> String {
    linked::linked_objects(mode, e, v)
        .or_else(|| linked::other_targets(mode, v))
        .or_else(|| linked::search_or_removal(mode, e, v))
        .or_else(|| outcomes::marked_objects(mode, v))
        .or_else(|| outcomes::damage_and_payments(mode, v))
        .or_else(|| outcomes::destruction_and_rewards(mode, v))
        .or_else(|| cards::moving_cards(mode, v))
        .or_else(|| cards::playing_cards(mode, e, v))
        .or_else(|| values::chosen_values(mode, v))
        .or_else(|| values::payments_and_targets(mode, v))
        .unwrap_or_else(|| steps::separate(mode, v))
}
