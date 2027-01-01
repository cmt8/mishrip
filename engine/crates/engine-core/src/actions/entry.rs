//! Create tokens, place entering permanents and handle merged components.

use super::*;

pub(super) fn mutate(
    st: &mut GameState,
    object: ObjectId,
    spell: ObjectId,
    above: bool,
) -> ActionResult {
    debug_assert!(st.still_there(object));
    debug_assert_eq!(st.object(spell).zone, Zone::Stack);
    debug_assert_eq!(st.object(spell).owner, st.object(object).owner);
    let controller = crate::layers::controller_of(st, object);
    let restore = st
        .temporary_copies
        .get(&object)
        .is_some_and(Option::is_some);
    let part = detach(st, spell);
    update_move_links(st, &part, object, true, controller);
    crate::copy::merge(st.object_mut(object), part, above, restore);
    st.layer_cache.invalidate();
    update_world(st, object, None);
    st.emit(Event::Mutated {
        object,
        spell,
        above,
    });
    crate::triggers::detect_mutated(st, object);
    ActionResult::Done
}

pub(super) struct TokenCreation {
    pub(super) creator: PlayerId,
    pub(super) token_pt: Option<(i32, i32)>,
    pub(super) entering: Option<Box<crate::effects::EnteringEffect>>,
    pub(super) token: CardDefId,
    pub(super) controller: PlayerId,
    pub(super) tapped: bool,
    pub(super) counters: Vec<(CounterKind, u32)>,
    pub(super) copy: Option<Box<crate::copy::Copiable>>,
}

pub(super) fn create_token(st: &mut GameState, details: TokenCreation) -> ActionResult {
    let TokenCreation {
        creator,
        token_pt,
        entering,
        token,
        controller,
        tapped,
        counters,
        copy,
    } = details;
    let id = st.alloc_object_id();
    let timestamp = st.alloc_timestamp();
    let card_instance = crate::ids::CardInstanceId(st.next_card_instance);
    st.next_card_instance += 1;
    // CR 707.8a: a double-faced token copy is the card with both its faces, the
    // face that was up on the original up.
    let (token, face) = match &copy {
        Some(v) if v.faces => {
            let card = st.catalog.card_of(v.card);
            (card, (v.card.0 - card.0) as u8)
        }
        _ => (token, 0),
    };
    st.objects.insert(
        id,
        GameObject {
            id,
            card_instance,
            meld: None,
            merged: Vec::new(),
            copy_history: None,
            card: token,
            owner: creator,
            controller,
            zone: Zone::Battlefield,
            timestamp,
            tapped,
            damage_marked: 0,
            tapped_this_turn: false,
            targeted_by_this_turn: Vec::new(),
            damage_history: None,
            summoning_sick: true,
            new_since_upkeep: true,
            face_down: None,
            class_level: None,
            doors: Default::default(),
            solved: false,
            monstrosity: None,
            renowned: false,
            name_stickers: Vec::new(),
            suspected: false,
            saddled: false,
            mounts_saddled: Vec::new(),
            vehicles_crewed: Vec::new(),
            next_adapt: false,
            counters: Default::default(),
            is_token: true,
            deathtouch_damage: false,
            counter_stamps: Default::default(),
            phased: None,
            world_since: None,
            attached_to: None,
            attached_player: None,
            exiled_until: None,
            last_controller: controller,
            protector: None,
            face,
            transforms: 0,
            adventure: None,
            special_exile: None,
            exile_viewers: alloc::vec::Vec::new(),
            cast_with: None,
            kicked_with: None,
            spent_to_cast: Default::default(),
            noted_mana: Vec::new(),
            linked_choices: Vec::new(),
            offspring_with: None,
            chosen: Vec::new(),
            copy: copy.clone(),
            text_change: None,
            token_pt,
            spell_copy: false,
            goaded: Vec::new(),
            emblem: None,
            arrived: Arrived {
                turn: st.turn.turn_number,
                drawn: false,
                discarded: false,
                milled: false,
                from: None,
                cast: None,
            },
        },
    );
    let o = st.object_mut(id);
    for (kind, n) in counters {
        let have = o.counters.entry(kind).or_default();
        *have = have.saturating_add(n);
    }
    st.zones.battlefield.push(id);
    apply_entering_effect(st, id, entering);
    // CR 603.6a: as it entered, with what it entered with.
    note_entry(st, None, id, None, Zone::Battlefield);
    st.emit(Event::TokenCreated {
        object: id,
        card: token,
        controller: creator,
    });
    if let Some(values) = copy {
        st.emit(Event::BecameCopy {
            object: id,
            card: values.card,
        });
    }
    ActionResult::Moved(id)
}

pub(super) fn order_components(
    st: &mut GameState,
    owner: PlayerId,
    zone: Zone,
    cards: Vec<crate::CardInstanceId>,
) -> ActionResult {
    // Preserve every other slot. New ids and the events naming
    // them never depend on a private library ordering decision.
    let positions: Vec<_> = st
        .zones
        .list(zone, owner)
        .iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let o = st.object(*id);
            cards
                .iter()
                .position(|c| *c == o.card_instance)
                .map(|order| (i, order, *id, o.timestamp))
        })
        .collect();
    debug_assert_eq!(positions.len(), cards.len());
    let mut ordered = positions.clone();
    ordered.sort_unstable_by_key(|&(_, order, _, _)| order);
    for ((i, _, _, stamp), (_, _, id, _)) in positions.into_iter().zip(ordered) {
        st.zones.list_mut(zone, owner)[i] = id;
        if zone == Zone::Exile {
            st.object_mut(id).timestamp = stamp;
        }
    }
    st.layer_cache.invalidate();
    ActionResult::Done
}

/// Write down that `new` entered `to` (from `from`, or was created there) as it is now.
pub(super) fn note_entry(
    st: &mut GameState,
    old: Option<ObjectId>,
    new: ObjectId,
    from: Option<Zone>,
    to: Zone,
) {
    st.layer_cache.invalidate();
    let lki = crate::triggers::snapshot(st, new);
    if to == Zone::Battlefield {
        // CR 122.6: starting counters are put on as it enters.
        st.counters_placed_this_turn.extend(
            lki.chars
                .counters
                .iter()
                .filter(|(_, n)| *n > 0)
                .map(|(kind, _)| (new, *kind)),
        );
    }
    if to == Zone::Battlefield && lki.chars.supertypes.contains(&card_model::Supertype::World) {
        let o = st.object_mut(new);
        o.world_since = Some(o.timestamp);
    }
    st.zone_entries.push(crate::state::ZoneEntry {
        old,
        new,
        from,
        to,
        lki,
    });
    // The snapshot read the view before the record existed. "As long as another
    // creature entered this turn" must already see this entry (CR 611.3a).
    st.layer_cache.invalidate();
}

/// CR 704.5k (2026-11-06). A change of face or copy effect can give an existing
/// permanent world or take it away. Keep uninterrupted time with the supertype.
/// Becoming a copy doesn't give the permanent a new layer timestamp (CR 707.4).
pub(super) fn update_world(st: &mut GameState, object: ObjectId, at: Option<Timestamp>) {
    if !crate::layers::chars(st, object)
        .supertypes
        .contains(&card_model::Supertype::World)
    {
        st.object_mut(object).world_since = None;
    } else if st.object(object).world_since.is_none() {
        let since = at.unwrap_or_else(|| st.alloc_timestamp());
        st.object_mut(object).world_since = Some(since);
    }
}

/// CR 713.8, 731.3. One permanent left. Allocate each extra piece
/// in physical order even when the chosen library order is private.
pub(super) fn separate_component(
    st: &mut GameState,
    old: ObjectId,
    new: ObjectId,
    part: crate::objects::MergedPart,
    destination: (Zone, LibraryPosition),
    merged: bool,
    second_first: bool,
) -> ObjectId {
    let (to, position) = destination;
    let mut card = st.object(new).clone();
    // CR 123.5c. Only the owner's chosen component can carry them.
    card.name_stickers.clear();
    let owner = card.owner;
    let first_zone = card.zone;
    let id = st.alloc_object_id();
    card.id = id;
    card.card = part.card;
    card.card_instance = part.instance;
    card.is_token = part.is_token;
    card.zone = to;
    let stamp = st.alloc_timestamp();
    if second_first && first_zone == to {
        st.object_mut(new).timestamp = stamp;
    } else {
        card.timestamp = stamp;
    }
    st.objects.insert(id, card);
    if first_zone == to {
        let list = st.zones.list_mut(to, owner);
        let at = list
            .iter()
            .position(|x| *x == new)
            .expect("first component arrived");
        let after = if merged {
            to != Zone::Library
        } else {
            !second_first
        };
        list.insert(at + usize::from(after), id);
    } else {
        insert_at_destination(st, owner, id, to, position);
    }
    if matches!(to, Zone::Graveyard | Zone::Exile)
        && st.commanders.iter().any(|(_, c)| *c == part.instance)
    {
        st.commander_moved.push(id);
    }
    st.layer_cache.invalidate();
    if to == Zone::Graveyard && !part.is_token {
        record_graveyard_arrival(st, owner, id);
    }
    let position = (to == Zone::Library).then_some(position);
    st.emit(if merged {
        Event::MergedSeparated {
            old,
            new: id,
            owner,
            card: part.card,
            card_instance: part.instance,
            to,
            position,
        }
    } else {
        Event::MeldSeparated {
            old,
            new: id,
            owner,
            card: part.card,
            card_instance: part.instance,
            to,
            position,
        }
    });
    id
}

/// CR 708.9. A public reveal names the old battlefield object only.
/// Never associate the new object id with its hidden destination.
pub(super) fn reveal_components(st: &mut GameState, object: ObjectId) {
    let owner = st.object(object).owner;
    for i in 0..st.object(object).merged.len() {
        let p = st.object(object).merged[i];
        if p.face_down.is_some() {
            st.emit(Event::RevealedComponent {
                object,
                card: p.card,
                owner,
            });
        }
    }
}

/// CR 708.9. Group remaining hidden cards by owner, including
/// phased-out permanents, before either the owner or game is gone.
pub(crate) fn reveal_face_down(st: &mut GameState, owner: Option<PlayerId>) {
    let mut groups = alloc::collections::BTreeMap::<PlayerId, Vec<ObjectId>>::new();
    let mut merged = Vec::new();
    for o in st.objects.values() {
        if !o.merged.is_empty() && owner.is_none_or(|p| p == o.owner) {
            merged.push(o.id);
        }
        // CR 406.3, 702.143f, 708.9. A face-down exiled card
        // requires a reveal here only if it was foretold.
        if let Some(how) = o.face_down
            && (st.config.decision_version.legacy_exile_reveals() || !how.private_exile())
            && owner.is_none_or(|p| p == o.owner)
        {
            groups.entry(o.owner).or_default().push(o.id);
        }
    }
    for object in merged {
        reveal_components(st, object);
    }
    for (player, cards) in groups {
        st.emit(Event::Revealed { player, cards });
    }
}

/// CR 611.2e, 613.7n. Apply after the permanent's own timestamp,
/// before taking the entry snapshot. Only layer 1a updates are copiable.
pub(super) fn apply_entering_effect(
    st: &mut GameState,
    new: ObjectId,
    entering: Option<Box<crate::effects::EnteringEffect>>,
) {
    if let Some(e) = entering {
        if !e.copiable.is_empty() {
            // CR 613.2a. Append to any incoming copy effect, or to the
            // physical card's own face. No second copy event occurs.
            let o = st.objects.get_mut(&new).expect("the new permanent");
            let values = o.copy.get_or_insert_with(|| {
                let def = st.catalog.get(o.card);
                Box::new(crate::copy::Copiable {
                    card: st.catalog.face(o.card, o.face),
                    except: Vec::new(),
                    retained: Vec::new(),
                    faces: def.layout.double_faced() && !def.faces.is_empty(),
                    native: true,
                })
            });
            values.except.extend(e.copiable);
        }
        if let Some(text) = e.text_change {
            execute(st, GameAction::ChangeText { object: new, text });
        }
        if !e.player_links.is_empty() {
            st.object_mut(new).linked_choices.extend(e.player_links);
        }
        // CR 114.2. Only a successful entry supplies the object's ID.
        // Store the link on the emblem, which can outlive that object.
        for (owner, ability) in e.emblems {
            let AbilityDef::Replacement {
                with: card_model::ReplaceWith::EntersEmblem { abilities },
                ..
            } = st.catalog.ability(ability)
            else {
                unreachable!("entry emblem replacement")
            };
            let action = GameAction::CreateEmblem {
                owner,
                card: ability.card,
                abilities: abilities.clone(),
            };
            let ActionResult::Moved(emblem) = execute(st, action) else {
                unreachable!("created emblem")
            };
            let choice = crate::objects::LinkedChoice {
                ability: st.catalog.printed_ability(ability),
                value: crate::objects::LinkedValue::Permanent(new),
            };
            st.object_mut(emblem).linked_choices.push(choice);
        }
        for grant in e.temporary {
            execute(
                st,
                GameAction::AddContinuousUntil {
                    source: grant.source,
                    controller: grant.controller,
                    affected: alloc::vec![new],
                    effects: alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![grant.keyword])],
                    until: card_model::EffectBoundary::YourNextTurn,
                    card: grant.card,
                },
            );
        }
        if e.effects.is_empty() {
            return;
        }
        execute(
            st,
            GameAction::AddContinuous {
                source: if e.source == crate::copy::ENTERING_TOKEN {
                    new
                } else {
                    e.source
                },
                controller: e.controller,
                affected: alloc::vec![new],
                effects: e.effects,
                until_end_of_turn: false,
                card: e.card,
            },
        );
    }
}
