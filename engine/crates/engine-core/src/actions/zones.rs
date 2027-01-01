//! Move an object between zones, maintain links and record its new identity.

use super::*;

pub(super) struct ZoneMove {
    pub(super) object: ObjectId,
    pub(super) to: Zone,
    pub(super) position: LibraryPosition,
    pub(super) controller: Option<PlayerId>,
    pub(super) tapped: bool,
    pub(super) counters: Vec<(CounterKind, u32)>,
    pub(super) face: u8,
    pub(super) copy: Option<Box<crate::copy::Copiable>>,
    pub(super) entering: Option<Box<crate::effects::EnteringEffect>>,
    pub(super) meld: Option<crate::meld::MeldMove>,
}

pub(super) fn move_zone(
    st: &mut GameState,
    movement: MoveContext<'_>,
    details: ZoneMove,
) -> ActionResult {
    let ZoneMove {
        object,
        to,
        position,
        controller,
        tapped,
        counters,
        face,
        copy,
        entering,
        meld,
    } = details;
    let from = st.object(object).zone;
    let mark = st.out.len();
    let new = perform_move(st, object, (to, position), controller, face, movement, meld);
    // CR 400.7j. Keep only the object actually discarded
    // to pay for this activation, including madness exile.
    if from == Zone::Hand && matches!(to, Zone::Graveyard | Zone::Exile) {
        for so in &mut st.stack {
            if let StackKind::Ability {
                source,
                ability,
                triggered: false,
                ..
            } = so.kind
                && source == object
                && st.catalog.ability(ability).shuffles_discarded_source()
            {
                so.facts.moved = Some(new);
            }
        }
    }
    // CR 122.2. A move can put fresh counters on the new object,
    // including on a card exiled by a replacement (D-373).
    let split_counter = match meld {
        Some(crate::meld::MeldMove::CardsExiled { counter }) => counter,
        _ => None,
    };
    if !counters.is_empty() || split_counter.is_some() {
        // CR 713.8c, 731.3c,e. Match each card that actually
        // reached exile, even if the token on top did not.
        let mut arrivals = Vec::new();
        if matches!(to, Zone::Battlefield | Zone::Exile) {
            arrivals.push(new);
        }
        arrivals.extend(st.out[mark..].iter().filter_map(|e| match e {
            Event::MergedSeparated {
                old,
                new,
                to: Zone::Exile,
                ..
            }
            | Event::MeldSeparated {
                old,
                new,
                to: Zone::Exile,
                ..
            } if *old == object => Some(*new),
            _ => None,
        }));
        for id in arrivals {
            let o = st.object_mut(id);
            if let Some(kind) = split_counter
                && !o.is_token
            {
                o.counters.insert(kind, 1);
            } else {
                for &(kind, n) in &counters {
                    let have = o.counters.entry(kind).or_default();
                    *have = have.saturating_add(n);
                }
            }
        }
    }
    if to == Zone::Battlefield {
        st.object_mut(new).tapped = tapped;
        // CR 707.5: it entered as a copy; it never was anything else here.
        if let Some(values) = copy {
            let card = values.card;
            st.object_mut(new).copy = Some(values);
            st.emit(Event::BecameCopy { object: new, card });
        }
        apply_entering_effect(st, new, entering);
        // CR 603.6a: it is looked at as it entered, with its counters and as the
        // copy it entered as.
        note_entry(st, Some(object), new, Some(from), Zone::Battlefield);
        let doors = st.object(new).doors;
        if !doors.locked() {
            let player = crate::layers::controller_of(st, new);
            let door = if doors.left {
                crate::rooms::Door::Left
            } else {
                crate::rooms::Door::Right
            };
            st.emit(Event::DoorUnlocked {
                player,
                object: new,
                door,
            });
        }
    }
    ActionResult::Moved(new)
}

/// Convenience wrapper: move an object and return its new id.
pub fn move_object(
    st: &mut GameState,
    object: ObjectId,
    to: Zone,
    position: LibraryPosition,
    controller: Option<PlayerId>,
) -> ObjectId {
    match execute(
        st,
        GameAction::MoveZone {
            object,
            to,
            position,
            controller,
            tapped: false,
            meld: None,
            counters: Vec::new(),
            copy: None,
            entering: None,
            face: 0,
        },
    ) {
        ActionResult::Moved(id) => id,
        other => unreachable!("move returned {other:?}"),
    }
}

/// `move_object`, putting the card onto the stack or battlefield with face `face` up
/// (CR 712.8b: a modal double-faced card cast with its back face).
pub fn move_object_face(
    st: &mut GameState,
    object: ObjectId,
    to: Zone,
    controller: Option<PlayerId>,
    face: u8,
) -> ObjectId {
    match execute(
        st,
        GameAction::MoveZone {
            object,
            to,
            position: LibraryPosition::Top,
            controller,
            tapped: false,
            meld: None,
            counters: Vec::new(),
            face,
            copy: None,
            entering: None,
        },
    ) {
        ActionResult::Moved(id) => id,
        other => unreachable!("move returned {other:?}"),
    }
}

pub(super) fn detach(st: &mut GameState, id: ObjectId) -> GameObject {
    if st.object(id).zone == Zone::Graveyard {
        remember_graveyard_types(st, id, None);
    }
    if st.object(id).zone == Zone::Stack
        && (st.stack.iter().any(|s| s.subject == Some(id))
            || st.pending_triggers.iter().any(|t| t.subject == Some(id)))
    {
        let chars = crate::layers::chars(st, id);
        remember_subject(st, id, &chars);
    }
    // CR 113.7a, 602.2a, 608.2h. A revealed activation source
    // can leave the hand in payment. A later ability targeting
    // the activation can still ask for the source's type or color.
    if st.object(id).zone == Zone::Hand && st.stack.iter().any(|s| s.revealed_source() == Some(id))
    {
        let last = crate::layers::chars(st, id);
        for ability in &mut st.stack {
            if ability.revealed_source() == Some(id) {
                ability.source_lki = Some(last.clone());
            }
        }
    }
    // CR 608.2h. Resolve the spell with current information in hand
    // until the revealed object leaves that zone.
    if st.object(id).zone == Zone::Hand
        && st
            .stack
            .iter()
            .any(|s| s.revealed_payment.as_ref().is_some_and(|c| c.card == id))
    {
        let chars = crate::layers::chars(st, id);
        for spell in &mut st.stack {
            if let Some(payment) = spell.revealed_payment.as_deref_mut()
                && payment.card == id
            {
                payment.last = Some(chars.clone());
            }
        }
    }
    if st.object(id).zone == Zone::Battlefield {
        // CR 608.2h, 707.2. A model leaving play does not end the
        // replacement. Keep only its public copiable characteristics.
        for effect in &mut st.lasting {
            if effect.about == Some(id)
                && let [ability] = effect.abilities.as_slice()
                && matches!(
                    st.catalog.ability(*ability),
                    card_model::AbilityDef::Replacement {
                        with: card_model::ReplaceWith::EntersAsRememberedCopy,
                        ..
                    }
                )
            {
                effect.copy_lki = Some(alloc::boxed::Box::new(crate::copy::of_object(
                    &st.catalog,
                    &st.objects[&id],
                )));
                effect.about = None;
            }
        }
        end_presence_durations(st, id);
    }
    // CR 400.7. Phasing does not detach an object.
    for p in &mut st.players {
        if let Some(ring) = &mut p.ring {
            if ring.emblem == id {
                p.ring = None;
            } else if ring.bearer == Some(id) {
                ring.bearer = None;
            }
        }
    }
    forget_attachment(st, id);
    st.temporary_copies.remove(&id);
    st.harnessed.remove(&id);
    if !st.prepared.is_empty() {
        expire_prepare_copy(st, id);
        st.prepared.remove(&id);
        if let Some(source) = st.prepared_source(id) {
            st.prepared.insert(source, None);
        }
    }
    st.attack_this_turn.remove(&id);
    st.turn.attack_this_combat.remove(&id);
    st.block_requirements
        .retain(|r| r.attacker != id && r.blocker != id);
    let old = st
        .objects
        .remove(&id)
        .unwrap_or_else(|| panic!("move of missing object {id:?}"));
    if old.zone == Zone::Stack {
        let before = st.stack.len();
        if let Some(so) = st.stack.iter().find(|s| s.id == id).cloned() {
            st.left_stack.push((so, Some(old.clone())));
        }
        let revealed = st
            .stack_object(id)
            .into_iter()
            .flat_map(StackObject::revealed_cards)
            .collect::<Vec<_>>();
        st.stack.retain(|s| s.id != id);
        let cards: Vec<_> = revealed
            .into_iter()
            .filter(|&c| {
                st.objects.get(&c).is_some_and(|o| o.zone == Zone::Hand) && !st.revealed_in_hand(c)
            })
            .collect();
        if !cards.is_empty() {
            st.emit(Event::NoLongerRevealed { cards });
        }
        debug_assert_eq!(st.stack.len() + 1, before, "{id:?} not on the stack");
        forget_left_stack(st);
    } else {
        let list = st.zones.list_mut(old.zone, old.owner);
        let pos = list
            .iter()
            .position(|x| *x == id)
            .unwrap_or_else(|| panic!("{id:?} not in its zone list"));
        list.remove(pos);
    }
    // CR 701.3d, 702.103f. A host's departure ends bestow
    // immediately, even between instructions in one resolution.
    if old.zone == Zone::Battlefield {
        let falling: Vec<_> =
            st.continuous
                .iter()
                .filter_map(|ci| {
                    (ci.expiry == Some(Expiry::Bestow)
                        && st.objects.get(&ci.source).is_some_and(|o| {
                            o.zone == Zone::Battlefield && o.attached_to == Some(id)
                        }))
                    .then_some(ci.source)
                })
                .collect();
        for object in falling {
            execute(st, GameAction::Unattach { object });
        }
        end_bestow(st, id);
    }
    // CR 506.4: a permanent that leaves the battlefield is removed from combat.
    if old.zone == Zone::Battlefield
        && let Some(c) = st.combat.as_mut()
    {
        c.remove_creature(id);
    }
    old
}

/// `move_object` (spec §5): the only code that changes an object's zone.
pub(super) fn perform_move(
    st: &mut GameState,
    id: ObjectId,
    destination: (Zone, LibraryPosition),
    controller: Option<PlayerId>,
    face: u8,
    movement: MoveContext<'_>,
    meld: Option<crate::meld::MeldMove>,
) -> ObjectId {
    // CR 903.9c. The replacement names the command zone once,
    // but only the actual commander card takes that route.
    let (to, position) = st.component_destination(
        st.object(id).is_token,
        st.object(id).card_instance,
        destination,
        meld,
    );
    // CR 701.42. If entry itself is replaced, follow the actual destination.
    let mut stickers = Vec::new();
    let joining = if let Some(crate::meld::MeldMove::Join(other)) = meld {
        if to == Zone::Battlefield {
            let half = detach(st, other);
            stickers = half.name_stickers;
            Some(crate::objects::MeldPart {
                former: other,
                instance: half.card_instance,
                card: half.card,
            })
        } else {
            // CR 400.8. Exiling this card again gives it a new
            // object identity too, including another CR 903.9a check.
            if st.objects.contains_key(&other) {
                perform_move(
                    st,
                    other,
                    destination,
                    None,
                    0,
                    MoveContext::default(),
                    None,
                );
            }
            None
        }
    } else {
        None
    };

    // CR 611.3d. Capture the grants before leaving the hand. They
    // survive even if a source leaves while paying additional costs.
    let evokes = if to == Zone::Stack
        && st.object(id).zone == Zone::Hand
        && controller == Some(st.object(id).owner)
    {
        crate::frames::altcost::hand_evokes(st, id, face)
    } else {
        Vec::new()
    };
    // CR 702.74a: a permanent spell's alternative cost is known to the permanent it becomes
    // ("if its evoke cost was paid").
    // A spell card put onto the battlefield by a counterspell
    // has not resolved into the permanent (CR 400.7d, 701.6a).
    let becomes_permanent =
        to == Zone::Battlefield && st.object(id).zone == Zone::Stack && !movement.countered;
    let spell = becomes_permanent.then(|| st.stack_object(id)).flatten();
    let cast_with = spell.and_then(|s| s.alt);
    // CR 400.7d. Other zone changes clear payment history. Copies
    // carry no payment, even if they copied a spell's announced X.
    let spent_to_cast = spell.map_or_else(Default::default, |_| st.object(id).spent_to_cast);
    // CR 400.7d, 707.10f. A copied spell has its original's
    // decisions even though the copy itself was never cast.
    let kicked_with = spell.filter(|s| s.kicked()).map(|_| st.object(id).card);
    let offspring_with = spell
        .filter(|s| s.optional == Some(card_model::OptionalCostKind::Offspring))
        .map(|_| st.object(id).card);
    // What it was where it was, for the event and the turn's record (CR 608.2h).
    let before = movement
        .before
        .cloned()
        .unwrap_or_else(|| crate::triggers::snapshot(st, id));
    let was_creature = before.chars.is(card_model::CardType::Creature);
    let was_face = st.object(id).face;
    // CR 401.5. A spell moving to the stack from the library,
    // or an activation milling as a cost. The new card supplies
    // no abilities until the action completes.
    if st.object(id).zone == Zone::Library
        && (to == Zone::Stack || crate::players::casting(st))
        && crate::players::library_top(st, before.owner) == Some(id)
    {
        st.hidden_top = Some(before.owner);
    }
    // CR 701.40a, 701.58a, 708.4, 708.9. Carry status into a
    // face-down cast or entry. Reveal spells and permanents on exit
    // while preserving the pre-move snapshot for leaves triggers.
    let face_down = st.object(id).face_down.filter(|how| {
        if *how == card_model::FaceDown::Cyberman {
            return st.object(id).zone == Zone::Library && to == Zone::Battlefield;
        }
        // CR 708.2a, 708.3. A graveyard return can specify
        // the default 2/2 creature or a Forest land.
        if matches!(
            how,
            card_model::FaceDown::Forest | card_model::FaceDown::Turned
        ) {
            return st.object(id).zone == Zone::Graveyard && to == Zone::Battlefield;
        }
        if *how == card_model::FaceDown::Foretell {
            return st.object(id).zone == Zone::Hand && to == Zone::Exile;
        }
        if *how == card_model::FaceDown::Exiled {
            return matches!(st.object(id).zone, Zone::Library | Zone::Hand) && to == Zone::Exile;
        }
        if *how == card_model::FaceDown::Hideaway {
            return st.object(id).zone == Zone::Library && to == Zone::Exile;
        }
        to == Zone::Stack
            || (to == Zone::Battlefield
                && (st.object(id).zone == Zone::Stack
                    || (how.can_show_creature()
                        && matches!(st.object(id).zone, Zone::Library | Zone::Hand))))
    });
    if !st.object(id).merged.is_empty() {
        reveal_components(st, id);
    }
    if st.object(id).face_down.is_some()
        && face_down.is_none()
        && matches!(st.object(id).zone, Zone::Stack | Zone::Battlefield)
    {
        st.emit(Event::Revealed {
            player: st.object(id).owner,
            cards: alloc::vec![id],
        });
    }
    let prepared_by = if to == Zone::Stack {
        st.prepared_source(id)
    } else {
        None
    };
    // CR 400.7, 601.2a. The permission refers to the card in
    // exile or on top of a library. Capture it before detaching.
    let cast_any_color = to == Zone::Stack
        && crate::players::permission_any_color(st, controller.unwrap_or(before.owner), id);
    let colorless_as_color = to == Zone::Stack
        && st.object(id).zone == Zone::Exile
        && crate::players::exile_colorless_as_color(st, controller.unwrap_or(before.owner), id);
    // CR 108.2, 400.7, 601.2a. The actual destination is known.
    // Check all zones for the watcher before detaching even the card
    // being cast from this graveyard.
    if st.object(id).zone == Zone::Graveyard
        && to != Zone::Graveyard
        && crate::copy::is_card(st.object(id))
        && st.needs_graveyard_departures()
    {
        let player = st.player_mut(st.object(id).owner);
        player.graveyard_departures_this_turn =
            player.graveyard_departures_this_turn.saturating_add(1);
    }
    let mut old = detach(st, id);
    // CR 123.5. Preserve timestamp order even when two piles join.
    if stickers.is_empty() {
        stickers = core::mem::take(&mut old.name_stickers);
    } else {
        stickers.append(&mut old.name_stickers);
        stickers.sort_by_key(|s| s.timestamp);
    }
    let recipient = movement
        .sticker_recipients
        .and_then(|map| map.get(&id))
        .copied()
        .unwrap_or(old.card_instance);
    if old.zone == Zone::Battlefield && to != Zone::Battlefield {
        // CR 603.10a. Use its controller just before it left.
        st.player_mut(before.controller).permanent_left_this_turn = true;
        st.void_this_turn |= !before.chars.is(card_model::CardType::Land);
    }
    // CR 712.6a: off the stack and battlefield a card has only its front face up. CR
    // 712.10: a resolving spell becomes a permanent with the face it had on the stack.
    let face = match to {
        Zone::Battlefield | Zone::Stack if face != 0 => face,
        Zone::Battlefield if old.zone == Zone::Stack => old.face,
        _ => 0,
    };
    // CR 400.7 (2026-11-06): a new object with no memory of its previous existence.
    let new_id = st.alloc_object_id();
    if let Some(source) = prepared_by {
        st.prepared.insert(source, Some(new_id));
    }
    let timestamp = st.alloc_timestamp();
    let controller = match to {
        Zone::Battlefield | Zone::Stack => controller.unwrap_or(old.owner),
        _ => old.owner,
    };
    // CR 400.7h, 601.2a, 608.2h (2026-11-06). A delayed cast
    // trigger follows just this move. Retain the pre-move card,
    // even when the spell is cast using a different face.
    if old.zone == Zone::Graveyard && to == Zone::Stack {
        for d in &mut st.delayed {
            if d.objects == [id]
                && matches!(
                    st.catalog.ability(d.ability),
                    AbilityDef::Triggered {
                        when: card_model::Trigger::CastRememberedCard,
                        ..
                    }
                )
            {
                d.objects[0] = new_id;
                d.subject_lki = Some(alloc::boxed::Box::new(before.chars.clone()));
            }
        }
    }
    update_move_links(st, &old, new_id, becomes_permanent, controller);
    // CR 601.2a: a card is put on the stack only to be cast (`frames/cast.rs`, the one
    // caller), by the player who becomes its controller, from where it was. CR 400.7d: the
    // permanent a cast spell becomes as it resolves knows it was cast. Anything else that
    // enters (a card put onto the battlefield, one returned from exile, a token, a resolved
    // copy of a spell — never moved here from the stack as a card) was not cast.
    let cast = match to {
        Zone::Stack => Some(crate::objects::CastBy {
            spell: Some(new_id),
            first_treasure: false,
            first_exile: false,
            jump_started: false,
            foretold: old.zone == Zone::Exile
                && old
                    .special_exile
                    .is_some_and(crate::objects::SpecialExile::foretold),
            by: controller,
            from: old.zone,
            card_copy: old.spell_copy,
        }),
        Zone::Battlefield if becomes_permanent && !old.spell_copy => old.arrived.cast,
        _ => None,
    };
    // CR 709.5b–d. Preserve both halves, even on a spell copy.
    // Only a half actually cast contributes a designation.
    let mut doors = crate::rooms::Doors::default();
    let mut copy = if old.spell_copy && matches!(to, Zone::Battlefield | Zone::Stack) {
        old.copy.clone()
    } else {
        None
    };
    let face = if to == Zone::Battlefield && st.catalog.get(old.card).is_room() {
        if becomes_permanent && old.arrived.cast.is_some() {
            doors.left = old.face == 1;
            doors.right = old.face == 2;
        }
        if let Some(v) = &mut copy {
            v.card = st.catalog.card_of(v.card);
        }
        0
    } else {
        face
    };
    let obj = GameObject {
        id: new_id,
        card_instance: old.card_instance,
        meld: joining,
        merged: Vec::new(),
        copy_history: None,
        card: old.card,
        // CR 112.2. Control of the prepared permanent can change.
        owner: if prepared_by.is_some() {
            controller
        } else {
            old.owner
        },
        controller,
        zone: to,
        timestamp,
        tapped: false,
        damage_marked: 0,
        tapped_this_turn: false,
        targeted_by_this_turn: Vec::new(),
        damage_history: None,
        summoning_sick: to == Zone::Battlefield,
        new_since_upkeep: to == Zone::Battlefield,
        face_down,
        class_level: None,
        solved: false,
        monstrosity: None,
        renowned: false,
        name_stickers: if recipient == old.card_instance && crate::stickers::retains(to) {
            core::mem::take(&mut stickers)
        } else {
            Vec::new()
        },
        suspected: false,
        saddled: false,
        mounts_saddled: Vec::new(),
        vehicles_crewed: Vec::new(),
        next_adapt: false,
        counters: Default::default(),
        // CR 608.3f: a copy of a permanent spell becomes a token as it enters, with the
        // characteristics of the spell it was (CR 111.13).
        is_token: old.is_token || (old.spell_copy && to == Zone::Battlefield),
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
        exile_viewers: alloc::vec::Vec::new(),
        special_exile: if cast_any_color {
            Some(crate::objects::SpecialExile::CastAnyColor { player: controller })
        } else if colorless_as_color {
            Some(crate::objects::SpecialExile::CastColorlessAsColor { player: controller })
        } else if old.zone == Zone::Exile
            && to == Zone::Stack
            && matches!(
                old.special_exile,
                Some(crate::objects::SpecialExile::SearchGrant { .. })
            )
        {
            old.special_exile
        } else {
            (face_down == Some(card_model::FaceDown::Foretell)).then(|| {
                let turn = st.turn.turn_number;
                if st.catalog.get(old.card).has_foretell() {
                    crate::objects::SpecialExile::Foretold { turn }
                } else {
                    crate::objects::SpecialExile::ForetoldForLess { turn }
                }
            })
        },
        // CR 716.3d: what was sent on an Adventure may be cast while it stays exiled.
        adventure: if old.zone == Zone::Stack && to == Zone::Exile {
            old.adventure
        } else {
            None
        },
        cast_with,
        kicked_with,
        spent_to_cast,
        noted_mana: Vec::new(),
        linked_choices: Vec::new(),
        offspring_with,
        chosen: Vec::new(),
        copy,
        doors,
        text_change: None,
        token_pt: old.token_pt,
        spell_copy: old.spell_copy && to != Zone::Battlefield,
        goaded: Vec::new(),
        emblem: None,
        arrived: Arrived {
            turn: st.turn.turn_number,
            drawn: false,
            discarded: false,
            milled: false,
            from: Some(old.zone),
            cast,
        },
    };
    st.objects.insert(new_id, obj);
    if to == Zone::Stack {
        st.stack.push(StackObject {
            previous_controllers: Vec::new(),
            remembered: Vec::new(),
            token_group: Vec::new(),
            id: new_id,
            controller,
            kind: StackKind::Spell,
            source_lki: None,
            subject: None,
            subject_lki: None,
            modes: Vec::new(),
            x: 0,
            targets: Vec::new(),
            target_gaps: Default::default(),
            divisions: Vec::new(),
            sacrificed_power: 0,
            sacrifices: Vec::new(),
            paid_discard: None,
            convokers: Vec::new(),
            departed_targets: Vec::new(),
            sneak_defender: None,
            ninjutsu: None,
            reveals_hand_source: false,
            revealed_payment: None,
            spliced: Vec::new(),
            facts: Default::default(),
            source_transforms: None,
            alt: None,
            optional: None,
            replicate_grants: Vec::new(),
            casualty_grants: Vec::new(),
            offspring_grants: Vec::new(),
            returned_mana_value: None,
            crafted_with: Vec::new(),
            uncounterable: false,
            phyrexian_life: 0,
            chosen: Vec::new(),
        });
    } else {
        insert_at_destination(st, old.owner, new_id, to, position);
    }
    // CR 400.7b, 611.3d. Layer six grants are not copiable. The
    // existing spell duration follows this identity through entry only.
    for grant in evokes {
        begin_continuous(
            st,
            new_id,
            controller,
            alloc::vec![new_id],
            alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![
                grant.index,
                grant.index + 1
            ])],
            Duration::Spell {
                until_end_of_turn: false,
            },
            grant.card,
        );
    }
    // CR 702.103b. The new permanent retains bestow through
    // layer 4 and layer 6, including during the CR 614.12 preview.
    if let Some(enchant) = crate::frames::altcost::bestow(st, cast_with) {
        begin_continuous(
            st,
            new_id,
            controller,
            alloc::vec![new_id],
            alloc::vec![
                ContinuousEffect::SetTypes {
                    card_types: alloc::vec![card_model::CardType::Enchantment],
                    subtypes: alloc::vec!["Aura".into()]
                },
                ContinuousEffect::GrantAbilities(alloc::vec![enchant.index])
            ],
            Duration::Until(Expiry::Bestow),
            enchant.card,
        );
    }
    // The turn's record of zone changes. An object entering the battlefield is recorded
    // by its caller once it has everything it enters with (`MoveZone`).
    if to != Zone::Battlefield {
        st.zone_entries.push(crate::state::ZoneEntry {
            old: Some(id),
            new: new_id,
            from: Some(old.zone),
            to,
            lki: before,
        });
    }
    // CR 903.9a: remember commanders put into a graveyard or exile until SBAs are checked.
    if matches!(to, Zone::Graveyard | Zone::Exile)
        && st.commanders.iter().any(|(_, c)| *c == old.card_instance)
    {
        st.commander_moved.push(new_id);
    }
    let mut previous = new_id;
    for part in old.remaining_parts() {
        let at = st.component_destination(part.is_token, part.instance, destination, meld);
        let merged = !old.merged.is_empty();
        let first = matches!(
            meld,
            Some(crate::meld::MeldMove::Split { second_first: true })
        );
        let next = separate_component(st, id, previous, part, at, merged, first);
        if recipient == part.instance && crate::stickers::retains(at.0) {
            st.object_mut(next).name_stickers = core::mem::take(&mut stickers);
        }
        // Keep the insertion point in the common destination if a
        // commander went separately to the command zone.
        if at.0 != Zone::Command {
            previous = next;
        }
    }
    st.emit(Event::ZoneChange {
        old: id,
        new: new_id,
        card_instance: old.card_instance,
        from: old.zone,
        to,
        creature: was_creature,
        face: was_face,
        position: (to == Zone::Library).then_some(position),
    });
    // The layered view worked out above for `was_creature` is of the game before this move,
    // at a generation the move doesn't change: drop it (derived; no hash moves).
    st.layer_cache.invalidate();
    if to == Zone::Graveyard && !old.is_token && !old.spell_copy {
        record_graveyard_arrival(st, old.owner, new_id);
    }
    if let Some(part) = joining {
        st.emit(Event::Melded {
            object: new_id,
            partner: part.former,
        });
    }
    new_id
}

/// CR 700.11, 712.8a. Count every permanent card in its actual
/// destination, including each component of a merged object and
/// later arrivals even after the first land of the turn.
pub(super) fn record_graveyard_arrival(st: &mut GameState, owner: PlayerId, id: ObjectId) {
    let card = crate::layers::chars(st, id);
    let p = st.player_mut(owner);
    if card.is_permanent_type() {
        if p.descended_this_turn {
            p.additional_descents_this_turn = p.additional_descents_this_turn.saturating_add(1);
        } else {
            p.descended_this_turn = true;
        }
    }
    if card.is(card_model::CardType::Land) && p.first_graveyard_land_this_turn.is_none() {
        p.first_graveyard_land_this_turn = Some(id);
    }
}

/// CR 400.7a, 702.140f. A resolving permanent spell can be followed
/// both when it enters and when it merges without entering.
pub(super) fn update_move_links(
    st: &mut GameState,
    old: &GameObject,
    new_id: ObjectId,
    becomes_permanent: bool,
    controller: PlayerId,
) {
    // D-359. Follow only a cast spell to the permanent it
    // becomes. Further moves break the link (CR 400.7, 603.7c).
    if becomes_permanent {
        for d in &mut st.delayed {
            if d.source == old.id
                && d.objects == [old.id]
                && matches!(
                    st.catalog.ability(d.ability),
                    card_model::AbilityDef::Triggered {
                        when: card_model::Trigger::BeginningOf {
                            step: card_model::TriggerStep::Cleanup,
                            ..
                        },
                        ..
                    }
                )
            {
                d.objects[0] = new_id;
            }
        }
    }
    // CR 702.99c. Moving either object ends encoding. Phasing,
    // control changes and type changes do not create new objects.
    if matches!(old.zone, Zone::Battlefield | Zone::Exile | Zone::PhasedOut) {
        st.continuous.retain(|ci| {
            ci.expiry != Some(Expiry::Encoded)
                || (ci.source != old.id && !ci.affected.contains(&old.id))
        });
    }
    // CR 702.62a, 400.7. The same effect with its original
    // timestamp follows the spell to the permanent it becomes.
    if matches!(old.zone, Zone::Stack | Zone::Battlefield) {
        st.continuous.retain_mut(|ci| {
            if ci.expiry == Some(Expiry::Attachment) && ci.source == old.id {
                return false;
            }
            if !ci.expiry.is_some_and(Expiry::follows_spell) || !ci.affected.contains(&old.id) {
                return true;
            }
            if becomes_permanent
                && (ci.expiry != Some(Expiry::Control) || ci.controller == controller)
            {
                ci.affected[0] = new_id;
                true
            } else {
                false
            }
        });
    }
    // CR 609.7a. Only the permanent the chosen spell becomes
    // inherits this link. A later blink creates a different source.
    if becomes_permanent {
        for shield in &mut st.shields {
            if let Some(r) = &mut shield.reflection
                && r.chosen == old.id
            {
                r.chosen = new_id;
            }
        }
    }
}

/// CR 401.7. Single cards and separated components use the same
/// physical offset below a number of actual library cards.
pub(super) fn insert_at_destination(
    st: &mut GameState,
    owner: PlayerId,
    id: ObjectId,
    to: Zone,
    position: LibraryPosition,
) {
    match (to, position) {
        (Zone::Library, LibraryPosition::Bottom) => st.zones.list_mut(to, owner).insert(0, id),
        (Zone::Library, LibraryPosition::Beneath(n)) => {
            let at = crate::players::library_cut(st, owner, n as usize);
            st.zones.list_mut(to, owner).insert(at, id);
        }
        _ => st.zones.list_mut(to, owner).push(id),
    }
}
