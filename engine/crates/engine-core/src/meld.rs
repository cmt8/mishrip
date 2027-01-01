//! Paired physical cards and the single object they can become (CR 713).
use crate::ids::{CardInstanceId, ObjectId, PlayerId};
use crate::replacement::{MoveCause, Proposed};
use crate::state::GameState;
use crate::zones::{LibraryPosition, Zone};
use alloc::vec::Vec;
use card_model::{CardType, Layout};
use serde::{Deserialize, Serialize};

/// A single replacement decision covers the entire move (CR 713.8d).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeldMove {
    /// The other object in exile. The primary supplies the combined definition.
    Join(ObjectId),
    /// CR 713.8a–b. Fixed object ids and event order regardless of the chosen order.
    Split { second_first: bool },
    /// CR 903.9c. Only the actual commander goes to the command zone.
    Command {
        other_to: Zone,
        position: LibraryPosition,
    },
    /// CR 731.3e. The top token still has its own proposed move.
    CardsExiled {
        counter: Option<card_model::CounterKind>,
    },
}

impl GameState {
    /// CR 903.9c. A command-zone choice diverts only designated
    /// cards. This lookup also works after the old object has gone.
    pub(crate) fn component_destination(
        &self,
        is_token: bool,
        instance: CardInstanceId,
        destination: (Zone, LibraryPosition),
        movement: Option<MeldMove>,
    ) -> (Zone, LibraryPosition) {
        if !is_token && matches!(movement, Some(MeldMove::CardsExiled { .. })) {
            return (Zone::Exile, LibraryPosition::Top);
        }
        if let Some(MeldMove::Command { other_to, position }) = movement
            && !self.commanders.iter().any(|(_, c)| *c == instance)
        {
            return (other_to, position);
        }
        destination
    }
}

/// D-1480. The intervening condition checks the same graveyard
/// again when the ability resolves, before either permanent moves.
pub(crate) fn enough_land_cards(st: &GameState, player: PlayerId, minimum: Option<u32>) -> bool {
    minimum.is_none_or(|n| {
        st.zones
            .list(Zone::Graveyard, player)
            .iter()
            .filter(|&&id| {
                let o = st.object(id);
                !o.is_token && !o.spell_copy && crate::layers::chars(st, id).is(CardType::Land)
            })
            .take(n as usize)
            .count()
            == n as usize
    })
}

pub(crate) fn candidates(
    st: &GameState,
    source: ObjectId,
    player: PlayerId,
    kind: CardType,
    name: &str,
) -> Vec<ObjectId> {
    if !st.still_there(source) || st.object(source).owner != player || !st.in_game(player) {
        return Vec::new();
    }
    let view = crate::layers::view(st);
    if view.get(&source).is_none_or(|c| c.controller != player) {
        return Vec::new();
    }
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            *id != source
                && st.object(*id).owner == player
                && view
                    .get(id)
                    .is_some_and(|c| c.controller == player && c.is(kind) && c.name == name)
        })
        .collect()
}

/// CR 701.42b–c. The two old ids must both have become real cards
/// in exile. This also rejects a copied ability on the wrong card.
pub(crate) fn join(
    st: &GameState,
    player: PlayerId,
    source: ObjectId,
    other: ObjectId,
    pair: &card_model::MeldPair,
    attacking: bool,
) -> Option<Proposed> {
    let card_model::MeldPair {
        primary,
        partner,
        result,
    } = pair;
    let exiled = |old| {
        let id = st
            .zone_entries
            .iter()
            .rev()
            .find(|m| {
                m.old == Some(old) && m.from == Some(Zone::Battlefield) && m.to == Zone::Exile
            })?
            .new;
        st.objects.get(&id).filter(|o| {
            o.zone == Zone::Exile
                && !o.is_token
                && !o.spell_copy
                && o.owner == player
                && o.face_down.is_none()
                && o.meld.is_none()
        })
    };
    let first = exiled(source)?;
    let second = exiled(other)?;
    let a = st.catalog.get(first.card);
    let b = st.catalog.get(second.card);
    if first.card_instance == second.card_instance
        || a.layout != Layout::Meld
        || b.layout != Layout::Meld
        || &a.name != primary
        || &b.name != partner
        || a.meld_partner.as_deref() != Some(partner)
        || b.meld_partner.as_deref() != Some(primary)
        || a.faces.first().is_none_or(|f| &f.name != result)
        || !b.faces.is_empty()
    {
        return None;
    }
    // CR 508.4. Propose one entry. The ordinary replacement and
    // defender selection paths see only the resulting permanent.
    let cause = if attacking {
        MoveCause::EnterAttacking { defender: None }
    } else {
        MoveCause::Rule
    };
    let mut event = Proposed::moving(first.id, Zone::Battlefield, cause);
    if let Proposed::Move {
        face,
        meld,
        controller,
        tapped,
        ..
    } = &mut event
    {
        *tapped = attacking;
        *face = 1;
        *meld = Some(MeldMove::Join(second.id));
        *controller = Some(player);
    }
    Some(event)
}
