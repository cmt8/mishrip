//! Draw cards, shuffle a selected set and order cards in hidden or public zones.

use super::*;

pub(super) fn draw(st: &mut GameState, player: PlayerId) -> ActionResult {
    let Some(top) = crate::players::library_top(st, player) else {
        st.player_mut(player).drew_from_empty_library = true;
        st.emit(Event::DrewFromEmptyLibrary { player });
        return ActionResult::Drew(None);
    };
    let new = perform_move(
        st,
        top,
        (Zone::Hand, LibraryPosition::Top),
        None,
        0,
        MoveContext::default(),
        None,
    );
    st.object_mut(new).arrived.drawn = true;
    st.player_mut(player).drawn_this_turn += 1;
    st.emit(Event::Drew { player, card: new });
    ActionResult::Drew(Some(new))
}

pub(super) fn shuffle_except(
    st: &mut GameState,
    player: PlayerId,
    found: Vec<ObjectId>,
) -> ActionResult {
    let library = &mut st.zones.libraries[player.index()];
    let mut remaining: Vec<_> = library
        .iter()
        .copied()
        .filter(|id| !found.contains(id))
        .collect();
    st.rng.shuffle(&mut remaining);
    for (slot, card) in library
        .iter_mut()
        .filter(|id| !found.contains(id))
        .zip(remaining)
    {
        *slot = card;
    }
    st.emit(Event::Shuffled { player });
    ActionResult::Done
}

pub(super) fn order_graveyard(
    st: &mut GameState,
    player: PlayerId,
    cards: Vec<ObjectId>,
) -> ActionResult {
    let grave = &mut st.zones.graveyards[player.index()];
    let mut order = cards.iter().copied();
    let members: alloc::collections::BTreeSet<_> = cards.iter().copied().collect();
    for id in grave.iter_mut().filter(|id| members.contains(id)) {
        *id = order
            .next()
            .expect("permutation of the new graveyard cards");
    }
    debug_assert!(order.next().is_none());
    st.emit(Event::GraveyardOrdered { player, cards });
    ActionResult::Done
}

pub(super) fn arrange_library(
    st: &mut GameState,
    player: PlayerId,
    top: Vec<ObjectId>,
    mut bottom: Vec<ObjectId>,
    random_bottom: bool,
) -> ActionResult {
    let mut lib = core::mem::take(&mut st.zones.libraries[player.index()]);
    let here = |id: &ObjectId| lib.contains(id);
    let top: Vec<ObjectId> = top.into_iter().filter(here).collect();
    bottom.retain(|id| lib.contains(id) && !top.contains(id));
    if random_bottom {
        st.rng.shuffle(&mut bottom);
    }
    lib.retain(|id| !top.contains(id) && !bottom.contains(id));
    // Index 0 is the bottom of a library and the last entry its top.
    let mut arranged: Vec<ObjectId> = bottom.iter().rev().copied().collect();
    arranged.append(&mut lib);
    arranged.extend(top.iter().rev().copied());
    st.zones.libraries[player.index()] = arranged;
    st.emit(Event::LibraryArranged {
        player,
        top: top.len() as u32,
        bottom: bottom.len() as u32,
    });
    ActionResult::Done
}
