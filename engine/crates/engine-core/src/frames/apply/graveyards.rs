//! CR 404.3. One owner decision per simultaneous group, including
//! cards from different zones and components of the same permanent.
use super::*;
use alloc::collections::BTreeSet;

/// CR 404.3, 713.8a, 731.3a (2026-11-06). The owner may interleave
/// the physical cards of a merged permanent with other arrivals. A
/// lone departure already has its own component-ordering decision.
/// Decide which groups need a joint order only after replacements.
pub(super) fn groups(
    st: &GameState,
    ready: &[Proposed],
) -> Vec<(PlayerId, Vec<crate::CardInstanceId>)> {
    if ready.len() < 2 || st.config.decision_version == crate::DecisionVersion::V1 {
        return Vec::new();
    }
    let mut first = None;
    let mut several = false;
    let mut groups = BTreeMap::<PlayerId, Vec<_>>::new();
    for event in ready {
        let Proposed::Move {
            object,
            to,
            position,
            meld,
            ..
        } = *event
        else {
            continue;
        };
        let Some(o) = st.objects.get(&object) else {
            continue;
        };
        // A batch can contain cards from several zones. V2 asked
        // only for battlefield departures in this pass.
        if o.spell_copy
            || o.zone == Zone::Graveyard
            || (o.zone != Zone::Battlefield && !st.config.decision_version.orders_all_arrivals())
        {
            continue;
        }
        for part in core::iter::once(crate::objects::MergedPart::of(o)).chain(o.remaining_parts()) {
            // CR 111.6. A token can die, but it isn't a card. Its
            // nontoken components still have their own destinations.
            if part.is_token
                || st
                    .component_destination(false, part.instance, (to, position), meld)
                    .0
                    != Zone::Graveyard
            {
                continue;
            }
            several |= *first.get_or_insert(object) != object;
            groups.entry(o.owner).or_default().push(part.instance);
        }
    }
    if !several {
        return Vec::new();
    }
    // CR 101.4. Include each affected owner in this pass, even when
    // all of that player's cards were parts of one permanent.
    st.apnap_order()
        .into_iter()
        .filter_map(|owner| {
            let cards = groups.remove(&owner)?;
            (cards.len() > 1).then_some((owner, cards))
        })
        .collect()
}

/// CR 404.3. Each graveyard's owner orders only actual arrivals.
pub(in crate::frames) fn order_arrivals(
    st: &mut GameState,
    player: PlayerId,
    cards: Vec<crate::ids::CardInstanceId>,
    input: Option<Input>,
) -> Flow {
    // The graveyard is in the recorded arrival order. The set is
    // for membership only, including a mill of the whole library.
    let members: BTreeSet<_> = cards.iter().copied().collect();
    let arrived: Vec<_> = st
        .zones
        .list(Zone::Graveyard, player)
        .iter()
        .copied()
        .filter(|id| members.contains(&st.object(*id).card_instance))
        .collect();
    if arrived.len() < 2 || !st.in_game(player) {
        return Flow::done();
    }
    if let Some(inp) = input {
        let cards = inp.order().iter().map(|&i| arrived[i]).collect();
        execute(st, GameAction::OrderGraveyard { player, cards });
        return Flow::done();
    }
    let options = arrived
        .into_iter()
        .map(|card| OptionDesc::Card { card })
        .collect();
    Flow::ask(
        Frame::OrderMilled { player, cards },
        player,
        ChoiceKind::OrderGraveyard,
        Primitive::Order,
        options,
    )
}
