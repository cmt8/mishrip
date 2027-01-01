//! CR 111.6–8, 121.1, 401.2, 704.5d–e. Leave objects in their
//! zones for triggers and SBAs, and count only cards for library rules.
use super::{GameState, ObjectId, PlayerId, PlayerRule, about};
use crate::copy::is_card;
use alloc::vec::Vec;

/// Top card first. The backing zone stores the bottom at index zero.
pub(crate) fn library_cards(
    st: &GameState,
    owner: PlayerId,
) -> impl DoubleEndedIterator<Item = ObjectId> + '_ {
    st.zones.libraries[owner.index()]
        .iter()
        .rev()
        .copied()
        .filter(|&id| is_card(st.object(id)))
}

/// The top card of `owner`'s library, if any.
pub fn library_top(st: &GameState, owner: PlayerId) -> Option<ObjectId> {
    library_cards(st, owner).next()
}

/// Short-circuit a zero cost without scanning the library.
pub(crate) fn has_library_cards(st: &GameState, owner: PlayerId, n: usize) -> bool {
    n == 0
        || (st.zones.libraries[owner.index()].len() >= n
            && library_cards(st, owner).nth(n - 1).is_some())
}

pub(crate) fn library_size(st: &GameState, owner: PlayerId) -> usize {
    library_cards(st, owner).count()
}

/// CR 401.7. Split the underlying zone immediately below the top
/// n cards. Preserve their relative order across insertions and shuffles.
pub(crate) fn library_cut(st: &GameState, owner: PlayerId, n: usize) -> usize {
    let zone = &st.zones.libraries[owner.index()];
    if n == 0 {
        return zone.len();
    }
    zone.iter()
        .enumerate()
        .rev()
        .filter(|(_, id)| is_card(st.object(**id)))
        .nth(n - 1)
        .map_or(0, |(index, _)| index)
}

/// CR 701.23f. Apply the restriction before matching and keep
/// the zone's original order in the result, just as for a full search.
pub(crate) fn searched_library(
    st: &GameState,
    searcher: PlayerId,
    owner: PlayerId,
) -> Vec<ObjectId> {
    let cards = library_cards(st, owner);
    if about(st, searcher).any(|r| matches!(r.rule, PlayerRule::SearchTopFour)) {
        let mut prefix: Vec<_> = cards.take(4).collect();
        prefix.reverse();
        prefix
    } else {
        cards.rev().collect()
    }
}
