//! CR 400.7. Carry only the relevant information across a change of zones.

use super::*;

/// CR 400.7, 731.3. Retain both identities through this move only.
struct CompletedMove {
    object: ObjectId,
    new: ObjectId,
    owner: PlayerId,
    was_controller: PlayerId,
    controller: Option<PlayerId>,
    cause: MoveCause,
    to: Zone,
    first_card: Option<ObjectId>,
    other: Vec<ObjectId>,
}

impl CompletedMove {
    fn exiled_cards(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.first_card
            .into_iter()
            .chain(self.other.iter().copied())
    }
}

/// Results needed for triggers and follow-up events after all moves.
#[derive(Default)]
pub(super) struct ZoneChanges<'a> {
    exile_links: &'a [(ObjectId, ObjectId, card_model::AbilityId)],
    exile_triggers: BTreeMap<ObjectId, crate::triggers::PendingTrigger>,
    pub(super) destroyed_by: BTreeMap<ObjectId, PlayerId>,
    pub(super) revealed_discards: Vec<ObjectId>,
    pub(super) discard_shuffles: Vec<PlayerId>,
    pub(super) airbender: Option<PlayerId>,
    pub(super) milled: Vec<ObjectId>,
    pub(super) connive_counters: BTreeMap<(ObjectId, PlayerId), u32>,
    pub(super) departed_auras: Vec<(ObjectId, ObjectId, ObjectId)>,
    pub(super) madness_triggers: Vec<(ObjectId, card_model::AbilityId)>,
    pub(super) opponent_discards: Vec<(ObjectId, PlayerId)>,
}

impl<'a> ZoneChanges<'a> {
    pub(super) fn new(
        st: &GameState,
        exile_links: &'a [(ObjectId, ObjectId, card_model::AbilityId)],
    ) -> Self {
        // CR 603.7f, 603.12. The replacement's source may itself leave
        // in this batch. Capture its controller before any departure.
        let mut exile_triggers = BTreeMap::new();
        for &(object, source, ability) in exile_links {
            if let card_model::AbilityDef::Replacement {
                with: card_model::ReplaceWith::ExileThenTrigger { trigger },
                ..
            } = st.catalog.ability(ability)
            {
                let c = chars(st, source);
                exile_triggers.insert(
                    object,
                    crate::triggers::PendingTrigger {
                        controller: c.controller,
                        source,
                        source_card: st.face_card(source),
                        ability: card_model::AbilityId::granted(ability.card, *trigger),
                        source_lki: Some(c),
                        subject: None,
                        subject_lki: None,
                        facts: Default::default(),
                        remembered: Vec::new(),
                        token_group: Vec::new(),
                    },
                );
            }
        }

        Self {
            exile_links,
            exile_triggers,
            ..Self::default()
        }
    }

    pub(super) fn move_object(
        &mut self,
        st: &mut GameState,
        i: usize,
        event: Proposed,
        lki: &BTreeMap<ObjectId, Lki>,
        arrivals: &mut Arrivals<'_>,
    ) {
        let Proposed::Move {
            object,
            to,
            position,
            controller,
            cause,
            madness,
            discarded_by,
            prepared,
            tapped,
            counters,
            shuffle,
            attach_to,
            face,
            copy,
            entering,
            meld,
        } = event
        else {
            unreachable!("dispatched by perform")
        };
        let Some(o) = st.objects.get(&object) else {
            return; // already gone (e.g. moved earlier in this batch)
        };
        let other_cards: Vec<_> = o
            .remaining_parts()
            .filter(|p| !p.is_token)
            .map(|p| p.instance)
            .collect();
        // CR 111.8: a token that has left the battlefield can't move again.
        if o.is_token && o.zone != Zone::Battlefield {
            return;
        }
        // CR 704.5e / 707.10a: a copy of a spell put anywhere but onto the
        // battlefield ceases to exist (it is no card to be put there).
        if o.spell_copy && to != Zone::Battlefield {
            execute(st, GameAction::CeaseToExist { object });
            return;
        }
        // CR 701.9c. Discards redirected to a hidden zone
        // without being revealed have undefined characteristics.
        if let MoveCause::Connive {
            permanent,
            revealed,
        } = cause
            && (revealed || !matches!(to, Zone::Library | Zone::Hand))
            && !chars(st, object).is(card_model::CardType::Land)
        {
            // The owner of the discarded card is the player
            // who connived and puts the counters on it (CR 701.50a).
            *self
                .connive_counters
                .entry((permanent, o.owner))
                .or_default() += 1;
        }
        // CR 701.21a: a stolen permanent is sacrificed by its
        // controller immediately before the batch (layer 2).
        let owner = o.owner;
        let was_controller = lki.get(&object).map_or(o.controller, |l| l.controller);
        // CR 707.10: include a resolving spell copy. A card
        // put onto the battlefield from another zone has no X.
        let choices = if to == Zone::Battlefield
            && o.zone == Zone::Stack
            && cause != MoveCause::Countered
        {
            st.stack_object(object)
                .map(|so| crate::triggers::EntryChoices {
                    x: so.x,
                    multikicker: so.multikicker(),
                    paired_kicker: so.paired_kicker(),
                    offspring: so.offspring_grants.clone(),
                    gift: match so.optional {
                        Some(card_model::OptionalCostKind::Gift(seat)) => {
                            Some((o.card, PlayerId(seat)))
                        }
                        _ => None,
                    },
                    squad: match so.optional {
                        Some(card_model::OptionalCostKind::Squad(n)) if n > 0 => Some((o.card, n)),
                        _ => None,
                    },
                })
        } else {
            None
        };
        // D-1558. CR 607.2q. A payment belongs to this
        // spell alone, even when the spell was copied.
        let paid_links: Vec<_> = if choices.is_some() {
            st.linked_exile(object, st.face_card(object))
                .filter_map(|id| {
                    let Some(crate::objects::SpecialExile::Linked { ability, .. }) =
                        st.object(id).special_exile
                    else {
                        return None;
                    };
                    match st.catalog.ability(ability) {
                        card_model::AbilityDef::AdditionalCost(c) if c.behold_exile.is_some() => {
                            Some((id, ability))
                        }
                        _ => None,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        // The stack object is gone after the move. Keep the
        // ordinary Resolve cause for all entry replacements.
        let fixed_defender = match cause {
            MoveCause::Ninjutsu(defender) => Some(defender),
            MoveCause::Resolve if to == Zone::Battlefield => {
                st.stack_object(object).and_then(|so| so.sneak_defender)
            }
            _ => None,
        };
        // CR 603.7d,f, 608.3g. The spell on the stack is the source.
        // Rebound remembers the exiled card. Dash, blitz and warp remember
        // the permanent created by this resolution.
        let on_resolution = match cause {
            MoveCause::Rebound { upkeep } => Some((upkeep, Zone::Exile)),
            MoveCause::Resolve if to == Zone::Battlefield => {
                crate::frames::altcost::permanent_delay(st, object).map(|a| (a, Zone::Battlefield))
            }
            _ => None,
        }
        .map(|(ability, zone)| {
            (
                zone,
                crate::effects::Delayed {
                    subject_lki: None,
                    until_your_turn: false,
                    through_next_turn_of: None,
                    until_end_of_combat: false,
                    id: 0,
                    ability,
                    source: object,
                    source_card: st.face_card(object),
                    source_lki: Some(chars(st, object)),
                    controller: was_controller,
                    facts: Default::default(),
                    from_turn: st.turn.turn_number,
                    until_turn: None,
                    objects: Vec::new(),
                    every_time: false,
                },
            )
        });
        // CR 702.143a. Keep the original hand characteristics for
        // replacements and last known information. Conceal the card
        // before emitting the move, only if it actually reaches exile.
        if to == Zone::Exile {
            let how = match cause {
                MoveCause::Foretell => Some(card_model::FaceDown::Foretell),
                MoveCause::Hideaway { .. } => Some(card_model::FaceDown::Hideaway),
                MoveCause::ExileFaceDown | MoveCause::ExileLinkedPrivate { .. } => {
                    Some(card_model::FaceDown::Exiled)
                }
                _ => None,
            };
            if let Some(how) = how {
                execute(st, GameAction::FaceDown { object, how });
            }
        }
        let new = match crate::actions::execute_move(
            st,
            GameAction::MoveZone {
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
            },
            crate::actions::MoveContext {
                countered: cause == MoveCause::Countered,
                before: lki.get(&object),
                sticker_recipients: arrivals.entries.sticker_recipients,
            },
        ) {
            crate::actions::ActionResult::Moved(id) => id,
            r => unreachable!("{r:?}"),
        };
        if let Some(order) = arrivals
            .entries
            .component_orders
            .iter()
            .find(|o| o.object == object)
        {
            execute(
                st,
                GameAction::OrderComponents {
                    owner,
                    zone: order.zone,
                    cards: order.instances.clone(),
                },
            );
        }
        // CR 701.8. Record only an actual destruction by the
        // resolving spell or ability. A state-based action can
        // occur with an unrelated spell still on the stack.
        if cause.destroyed_by_effect()
            && lki.contains_key(&object)
            && let Some(Frame::Resolve(parent)) = st.frames.last()
        {
            self.destroyed_by.insert(object, parent.controller);
        }
        if cause == MoveCause::Foretell && to == Zone::Exile {
            crate::triggers::detect_foretell(st, was_controller);
        }
        for (object, ability) in paid_links {
            execute(
                st,
                GameAction::LinkExile {
                    object,
                    source: new,
                    ability,
                    viewer: None,
                },
            );
        }
        // CR 731.3c. The top component may be a token while
        // some lower components are cards, or vice versa.
        let first_card = (st.object(new).zone == Zone::Exile
            && crate::copy::is_card(st.object(new)))
        .then_some(new);
        let other: Vec<_> = other_cards
            .into_iter()
            .filter_map(|instance| {
                st.objects
                    .values()
                    .find(|c| c.card_instance == instance && c.zone == Zone::Exile)
                    .map(|o| o.id)
            })
            .collect();

        let moved = CompletedMove {
            object,
            new,
            owner,
            was_controller,
            controller,
            cause,
            to,
            first_card,
            other,
        };
        if let MoveCause::EnterAttacking { defender } = cause
            && to == Zone::Battlefield
        {
            // CR 508.4a. Keep even a departed player as the
            // restriction. No other attack can replace it.
            arrivals.entered_attacking.push((
                new,
                defender.into_iter().collect(),
                if defender.is_some() {
                    DefenderLimit::Players
                } else {
                    DefenderLimit::Any
                },
            ));
        }
        if let MoveCause::EnterAgainstDefenderOrWalker(defender) = cause
            && to == Zone::Battlefield
        {
            arrivals.entered_attacking.push((
                new,
                alloc::vec![defender],
                DefenderLimit::PlayersOrWalkers,
            ));
        }

        self.exile_links_for_move(st, &moved);
        if prepared && to == Zone::Battlefield {
            arrivals.prepare.push(new);
        }
        // CR 702.49c, 702.190b, 508.4a. The cost fixes the
        // defender. A missing player or planeswalker doesn't
        // authorize a substitute. Enter before checking triggers.
        if to == Zone::Battlefield
            && let Some(defender) = fixed_defender
        {
            let attack = match defender {
                DamageTarget::Player(defender) => OptionDesc::Attack {
                    attacker: new,
                    defender,
                },
                DamageTarget::Object(battle)
                    if st
                        .objects
                        .get(&battle)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                        && chars(st, battle).is(card_model::CardType::Battle) =>
                {
                    OptionDesc::AttackBattle {
                        attacker: new,
                        battle,
                    }
                }
                DamageTarget::Object(planeswalker) => OptionDesc::AttackPlaneswalker {
                    attacker: new,
                    planeswalker,
                },
            };
            if defender_options(st, new).contains(&attack) {
                place_attacker(st, &attack);
            }
        }
        if to == Zone::Exile
            && let Some(trigger) = madness
        {
            self.madness_triggers.push((new, trigger));
        }
        if cause == MoveCause::MadnessUncast
            && matches!(
                to,
                Zone::Graveyard | Zone::Exile | Zone::Battlefield | Zone::Command
            )
        {
            execute(st, GameAction::FollowMadness { old: object, new });
        }
        // CR 702.62a. On the new object only, within the same
        // move batch, before any triggers see the exiled card.
        if to == Zone::Exile
            && let MoveCause::Suspend { n } = cause
        {
            execute(
                st,
                GameAction::PutCounters {
                    object: new,
                    kind: card_model::CounterKind::TIME,
                    n,
                },
            );
        }
        // CR 702.185a–b. Only this actual move creates the
        // permission. The owner may differ from the last controller.
        if let MoveCause::Warp { source, permission } = cause
            && to == Zone::Exile
            && !st.object(new).is_token
        {
            execute(
                st,
                GameAction::AddLasting {
                    fixed_count: None,
                    affected_player: None,
                    spell_name: None,
                    source,
                    controller: owner,
                    abilities: alloc::vec![permission],
                    about: None,
                    until_end_of_turn: false,
                    until_end_of_combat: false,
                    while_controlled: false,
                    while_counter: None,
                    while_source: false,
                    objects: alloc::vec![new],
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            );
        }
        if let Some((zone, mut delayed)) = on_resolution {
            if to == zone {
                delayed.objects.push(new);
            }
            execute(st, GameAction::AddDelayed { delayed });
        }
        // CR 400.7f (2026-11-06): only the actual move to a graveyard,
        // simultaneous with the host leaving or by the unattached Aura SBA.
        if to == Zone::Graveyard
            && let Some(last) = lki.get(&object)
            && let Some(host) = last.chars.attached_to
            && (lki.contains_key(&host) || cause == MoveCause::UnattachedAura)
            && last.chars.has_subtype("Aura")
        {
            self.departed_auras.push((object, host, new));
        }
        // (Only if it did enter: an effect may have sent it elsewhere instead.)
        if to == Zone::Battlefield {
            if let Some(choice) = choices
                && (choice.x > 0
                    || choice.multikicker > 0
                    || !choice.offspring.is_empty()
                    || choice.squad.is_some()
                    || choice.gift.is_some())
            {
                arrivals.entry_choices.insert(new, choice);
            }
            arrivals.apply_choices(st, i, new);
        }

        self.record_cause(st, &moved, lki, discarded_by);
        if shuffle {
            if cause.effect_discard() {
                // A shuffle caused by another discarded card
                // includes the complete simultaneous batch.
                self.discard_shuffles.push(owner);
            } else {
                execute(st, GameAction::Shuffle { player: owner });
            }
        }
        if let Some(target) = attach_to
            && to == Zone::Battlefield
        {
            // CR 303.4, 301.5. An Aura already had a legal
            // host. Non-Aura Equipment can enter unattached.
            if let Target::Object(host) = target {
                let c = chars(st, new);
                if crate::attach::kind(&c) != crate::attach::Kind::Aura
                    && !crate::attach::may_equip(st, new, &c, host)
                {
                    return;
                }
            }
            let action = match target {
                Target::Object(to) => {
                    arrivals.choose_attachment(st, i, new);
                    GameAction::Attach { aura: new, to }
                }
                Target::Player(player) => GameAction::AttachToPlayer { aura: new, player },
            };
            execute(st, action);
        }
    }

    /// Use actual cards in exile. A token can be the top component of a
    /// permanent which yields several linked cards.
    fn exile_links_for_move(&mut self, st: &mut GameState, moved: &CompletedMove) {
        let &CompletedMove {
            object,
            new,
            cause,
            to,
            ..
        } = moved;
        if let MoveCause::SearchGrant(player) = cause
            && to == Zone::Exile
        {
            execute(
                st,
                GameAction::GrantSearchCard {
                    object: new,
                    player,
                },
            );
        }
        // CR 400.7j. Use only the resulting exile objects.
        if let MoveCause::Encode { bearer, trigger } = cause
            && to == Zone::Exile
            && st.zones.battlefield.contains(&bearer)
        {
            execute(
                st,
                GameAction::Encode {
                    card: new,
                    bearer,
                    trigger,
                },
            );
        }
        // CR 702.167c. Record the new exile objects, not
        // the proposed payment or the craft source itself.
        if let MoveCause::CraftMaterial(activation) = cause
            && to == Zone::Exile
        {
            for card in moved.exiled_cards() {
                if !st.object(card).is_token {
                    execute(st, GameAction::RememberCraftMaterial { activation, card });
                }
            }
        }
        if let MoveCause::Crafted(activation) = cause
            && to == Zone::Battlefield
            && let Some(so) = st.stack.iter().find(|so| so.id == activation)
            && let crate::stack::StackKind::Ability { ability, .. } = so.kind
        {
            let player = so.controller;
            for card in so.crafted_with.clone() {
                if st.objects.get(&card).is_some_and(|o| o.zone == Zone::Exile) {
                    execute(
                        st,
                        GameAction::ChooseLinked {
                            source: new,
                            player,
                            choice: crate::objects::LinkedChoice {
                                ability,
                                value: crate::objects::LinkedValue::CraftMaterial(card),
                            },
                        },
                    );
                }
            }
        }
        if let MoveCause::ExileForActivation(activation) = cause
            && to == Zone::Exile
        {
            // CR 713.8, 731.3. Exile links can find all the cards.
            for card in moved.exiled_cards() {
                execute(st, GameAction::RememberPaidExile { activation, card });
            }
        }
        // CR 400.7. Use the resulting exile object and
        // only a replacement chosen for this exact move.
        if cause == MoveCause::Airbend && (to == Zone::Exile || !moved.other.is_empty()) {
            if let Some(Frame::Resolve(parent)) = st.frames.last() {
                self.airbender = Some(parent.controller);
            }
            for object in moved.exiled_cards() {
                execute(st, GameAction::MarkAirbent { object });
            }
        }
        let link = match cause {
            MoveCause::LinkedExile { source, ability }
            | MoveCause::ExileLinkedPrivate {
                source, ability, ..
            } => Some((source, ability)),
            _ => self
                .exile_links
                .iter()
                .find_map(|&(id, source, ability)| (id == object).then_some((source, ability))),
        };
        // CR 603.7a–d, 731.3. One delayed ability per replaced
        // departure. Its source was the resolving spell. Its lasting
        // effect still identifies the controller through cleanup.
        if let Some(trigger) = self.exile_triggers.remove(&object) {
            // CR 731.3. Once for a merged permanent, even if
            // several cards reached exile or the top was a token.
            if to == Zone::Exile || moved.exiled_cards().next().is_some() {
                crate::triggers::queue_reflexive(st, trigger);
            }
        } else if let Some((source, ability)) = link
            && let card_model::AbilityDef::Replacement {
                with: card_model::ReplaceWith::ExileUntilEndStep { trigger },
                ..
            } = st.catalog.ability(ability)
            && let Some(controller) = st
                .lasting
                .iter()
                .find(|e| {
                    e.source == source
                        && e.abilities.contains(&ability)
                        && e.about.is_none_or(|id| id == object)
                })
                .map(|e| e.controller)
        {
            let delayed = crate::effects::Delayed {
                subject_lki: None,
                until_your_turn: false,
                through_next_turn_of: None,
                until_end_of_combat: false,
                id: 0,
                ability: card_model::AbilityId::granted(ability.card, *trigger),
                source,
                source_card: ability.card,
                source_lki: None,
                controller,
                facts: Default::default(),
                from_turn: st.turn.turn_number,
                until_turn: None,
                objects: moved.exiled_cards().collect(),
                every_time: false,
            };
            execute(st, GameAction::AddDelayed { delayed });
        } else if let Some((source, ability)) = link {
            for object in moved.exiled_cards() {
                // Unlike hideaway, the look permission belongs only
                // to the resolving trigger's controller (CR 406.3).
                if let MoveCause::ExileLinkedPrivate { viewer, .. } = cause {
                    execute(
                        st,
                        GameAction::LookInExile {
                            object,
                            player: viewer,
                        },
                    );
                }
                execute(
                    st,
                    GameAction::LinkExile {
                        object,
                        source,
                        ability,
                        viewer: None,
                    },
                );
            }
        }
        if let MoveCause::Hideaway {
            source,
            ability,
            viewer,
        } = cause
            && to == Zone::Exile
        {
            execute(
                st,
                GameAction::LinkExile {
                    object: new,
                    source,
                    ability,
                    viewer: Some(viewer),
                },
            );
        }
    }

    fn record_cause(
        &mut self,
        st: &mut GameState,
        moved: &CompletedMove,
        lki: &BTreeMap<ObjectId, Lki>,
        discarded_by: Option<PlayerId>,
    ) {
        let &CompletedMove {
            object,
            new,
            cause,
            to,
            owner,
            was_controller,
            controller,
            ..
        } = moved;
        if cause.revealed_discard() {
            self.revealed_discards.push(new);
        }
        match cause {
            MoveCause::Mill if !matches!(to, Zone::Library | Zone::Hand) => {
                st.object_mut(new).arrived.milled = true;
                self.milled.push(new);
            }
            MoveCause::Discard
            | MoveCause::EffectDiscard { .. }
            | MoveCause::Cycle
            | MoveCause::RevealedDiscard { .. }
            | MoveCause::Connive { .. } => {
                // CR 603.2f, 701.9c. An unrevealed card discarded
                // to a hidden zone cannot supply a printed ability.
                if let Some(by) = discarded_by
                    && (cause.revealed_discard() || !matches!(to, Zone::Hand | Zone::Library))
                {
                    self.opponent_discards.push((new, by));
                }
                // CR 702.187. Track the resulting object, after replacements.
                if st.object(new).zone == Zone::Graveyard
                    || (matches!(to, Zone::Hand | Zone::Library) && !cause.revealed_discard())
                {
                    st.object_mut(new).arrived.discarded = true;
                }
                execute(
                    st,
                    GameAction::RecordDiscard {
                        player: owner,
                        card: new,
                        revealed: cause.revealed_discard(),
                    },
                );
                // CR 702.29c–d. Cycling a card is discarding it.
                if matches!(
                    cause,
                    MoveCause::Cycle | MoveCause::RevealedDiscard { cycling: true }
                ) {
                    st.emit(Event::Cycled {
                        player: owner,
                        card: new,
                    });
                }
            }
            MoveCause::Sacrifice | MoveCause::Exploit { .. } => {
                // D-1136. Preserve only the controller's public
                // totals, based on the pre-batch characteristics.
                use card_model::SacrificeKind;
                let last = &lki[&object];
                let mut kinds = vec![SacrificeKind::Permanent];
                if !last.is_token {
                    kinds.push(SacrificeKind::Nontoken);
                }
                if last.chars.is(card_model::CardType::Artifact) {
                    kinds.push(SacrificeKind::Artifact);
                }
                if last.chars.has_subtype("Food") {
                    kinds.push(SacrificeKind::Food);
                }
                if last.chars.has_subtype("Clue") {
                    kinds.push(SacrificeKind::Clue);
                }
                execute(
                    st,
                    GameAction::RecordSacrifice {
                        player: was_controller,
                        object: new,
                        kinds,
                    },
                );
            }
            // CR 610.3, 111.8: keep only a card that actually reached exile.
            MoveCause::ExileUntilOpponentMonarch(controller) if to == Zone::Exile => {
                for card in moved.exiled_cards() {
                    execute(
                        st,
                        GameAction::SetMonarchExile {
                            card,
                            controller: Some(controller),
                        },
                    );
                }
            }
            MoveCause::ExileUntilSourceLeaves(source) if to == Zone::Exile => {
                for card in moved.exiled_cards() {
                    execute(
                        st,
                        GameAction::SetExileDuration {
                            card,
                            source: Some(source),
                        },
                    );
                }
            }
            MoveCause::PlayLand
            | MoveCause::PlayLandGranted { .. }
            | MoveCause::PlayLinkedLand { .. } => {
                let player = controller.unwrap_or(owner);
                if let MoveCause::PlayLandGranted { source, grant } = cause
                    && to == Zone::Battlefield
                {
                    execute(
                        st,
                        GameAction::AddContinuous {
                            source,
                            controller: player,
                            affected: vec![new],
                            effects: vec![card_model::ContinuousEffect::GrantAbilities(vec![
                                grant.index,
                            ])],
                            until_end_of_turn: false,
                            card: grant.card,
                        },
                    );
                }
                st.emit(Event::LandPlayed { player, land: new });
                if let MoveCause::PlayLinkedLand { source, ability } = cause {
                    crate::triggers::detect_linked_play(st, source, ability, player);
                }
            }
            _ => {}
        }
    }
}
