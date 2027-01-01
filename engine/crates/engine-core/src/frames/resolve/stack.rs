//! CR 608, 701.6. Start and finish resolution, check targets and
//! coordinate departures from the stack.

use super::*;

impl ResolveFrame {
    /// CR 608.2a–b and 608.3. Returns `Some` if resolution ends here.
    pub(super) fn start(&mut self, st: &mut GameState) -> Option<Flow> {
        let top = st.stack.last().expect("resolve with empty stack").clone();
        self.object = Some(top.id);
        // CR 608.2: it begins to resolve.
        st.emit(Event::ResolutionBegan { object: top.id });
        self.controller = top.controller;
        self.x = top.x;
        self.sacrificed_power = top.sacrificed_power;
        self.facts = top.facts;
        self.card = match &top.kind {
            StackKind::Spell => st.face_card(top.id),
            StackKind::Ability { ability, .. } => ability.card,
        };
        self.targets = top.targets.clone();
        self.target_gaps = top.target_gaps.clone();
        self.chosen = top.chosen.clone();
        self.source_lki = top.source_lki.clone();
        self.subject = top.subject;
        self.subject_lki = top.subject_lki.clone();
        // CR 603.7c: a delayed ability's objects are "those cards" — each while it is still
        // the object it remembered (a new object after a zone change, CR 400.7).
        // CR 702.26b: a phased-out object retains its ID but is treated as absent.
        for &object in &top.remembered {
            if let Some(o) = st.objects.get(&object)
                && o.zone != Zone::PhasedOut
            {
                self.noted.push(NotedCard {
                    object,
                    at: o.zone,
                    findable: true,
                    before: None,
                    was_source: false,
                });
            }
        }
        let body: Body = match &top.kind {
            StackKind::Spell => {
                self.source = top.id;
                if chars(st, top.id).is_permanent_type() {
                    // CR 702.140b–c. An illegal target permits normal
                    // entry. A legal one leads to a merge without entry.
                    if mutating(st, &top)
                        && let Some(target @ Target::Object(object)) =
                            top.targets.first().and_then(|t| t.first()).copied()
                        && is_legal(
                            st,
                            &TargetFilter::Mutate,
                            target,
                            top.controller,
                            Some(top.id),
                            None,
                        )
                    {
                        self.work.push(Work::Mutate {
                            object,
                            spell: top.id,
                        });
                        return None;
                    }
                    // CR 608.3b: an Aura spell checks its target; if it's illegal, the spell
                    // doesn't resolve and goes to its owner's graveyard.
                    let mut attach = None;
                    let bestowed = super::super::altcost::bestow(st, top.alt).is_some();
                    if let Some(filter) = aura_target(st, &top) {
                        let target = top.targets.first().and_then(|t| t.first()).copied();
                        match target {
                            Some(t)
                                if is_legal(st, &filter, t, top.controller, Some(top.id), None) =>
                            {
                                attach = Some(t)
                            }
                            // CR 702.103e. Continue resolving the
                            // original creature spell without a host.
                            _ if bestowed => {
                                execute(st, GameAction::EndBestow { spell: top.id });
                            }
                            _ => {
                                st.emit(Event::Fizzled { object: top.id });
                                return Some(self.leave_stack(st, MoveCause::Fizzled));
                            }
                        }
                    }
                    // CR 608.3a: it becomes a permanent under its controller's control (an
                    // Aura enters attached to its target, CR 303.4).
                    st.emit(Event::Resolved { spell: top.id });
                    let mut mv = Proposed::moving(top.id, Zone::Battlefield, MoveCause::Resolve);
                    if let Proposed::Move {
                        controller,
                        attach_to,
                        tapped,
                        ..
                    } = &mut mv
                    {
                        // CR 702.190b. Include tapped status in the
                        // proposed entry, before replacements.
                        *tapped = top.sneak_defender.is_some();
                        *controller = Some(top.controller);
                        *attach_to = attach;
                    }
                    return Some(Flow::then(Frame::Apply(ApplyFrame::new(st, vec![mv]))));
                }
                // CR 702.96c: as an overload cost changed its text.
                super::super::altcost::spell_body(st, top.id)
                    .expect("instants and sorceries have a spell ability")
            }
            StackKind::Ability {
                source, ability, ..
            } => {
                self.source = *source;
                match st.catalog.ability(*ability) {
                    AbilityDef::Activated { body, .. } => body.clone(),
                    AbilityDef::Triggered {
                        body,
                        intervening_if,
                        when,
                        ..
                    } => {
                        let suspend_failed = match when {
                            card_model::Trigger::Suspend { last } => {
                                !crate::triggers::suspend_condition(st, *source, *last)
                            }
                            card_model::Trigger::WhileSuspended(_) => {
                                !crate::triggers::suspend_condition(st, *source, false)
                            }
                            _ => false,
                        };
                        // CR 603.4 / 608.2a: re-check an intervening "if" on resolution.
                        if suspend_failed
                            || (matches!(when, card_model::Trigger::MilledWhileInGraveyard { .. })
                                && st.objects.get(source).is_none_or(|o| {
                                    o.zone != Zone::Graveyard || o.owner != top.controller
                                }))
                            || (matches!(
                                when,
                                card_model::Trigger::UnblockedWhileInExile(_)
                                    | card_model::Trigger::EntersWhileInExile(_)
                            ) && st.objects.get(source).is_none_or(|o| o.zone != Zone::Exile))
                            || (*when == card_model::Trigger::EndStepIfStillExiled
                                && !crate::triggers::any_still_exiled(st, &top.remembered))
                            || !crate::triggers::trigger_condition_holds(
                                st,
                                intervening_if.as_ref(),
                                top.controller,
                                (*source, ability.card),
                                top.source_lki.as_ref(),
                                &top.facts,
                                (top.subject, top.subject_lki.as_ref()),
                            )
                        {
                            execute(
                                st,
                                GameAction::RemoveAbility {
                                    ability: top.id,
                                    reason: crate::events::StackExit::ConditionFalse,
                                },
                            );
                            return Some(Flow::done());
                        }
                        body.clone()
                    }
                    other => unreachable!("not a stack ability: {other:?}"),
                }
            }
        };
        // CR 608.2b. A permanent now controlled by a different
        // opponent no longer qualifies for its chosen seat. Keep
        // the stack record intact. From here the variable instruction
        // needs just the candidates that still match their own player.
        for (k, &m) in top.modes.iter().enumerate() {
            // D-989. A player becoming illegal doesn't change the
            // owner of the graveyard. Legal cards can still keep
            // this spell resolving even if that player can't shuffle.
            if body.modes()[m as usize].targets.get(1)
                == Some(&TargetFilter::TargetPlayersGraveyard)
                && let Some(&Target::Player(owner)) = top.targets[k].first()
            {
                self.targets[k].retain(|&t| {
                    t == Target::Player(owner) || crate::targeting::for_seat(st, t, owner.index())
                });
            }
            // CR 608.2b,h. A lost relationship invalidates
            // each target that required it.
            if let Some(pair) = body.modes()[m as usize].groups.iter().find_map(|g| g.pair)
                && let [a, b] = top.targets[k].as_slice()
                && !crate::targeting::paired(st, pair, *a, *b, Some(&top))
            {
                if pair == card_model::TargetRelation::ControllersGraveyard {
                    // Only the card depends on the other target.
                    self.targets[k].truncate(1);
                } else {
                    self.targets[k].clear();
                }
            }
            // D-846, D-1778. Copy effects can change mana values,
            // and power may change even in a graveyard.
            if let Some(limit) = body.modes()[m as usize]
                .variable_targets()
                .and_then(|g| crate::targeting::group_limit(g, top.facts.amount, top.x))
                && !limit.accepts(st, &top, top.targets[k].iter().copied())
            {
                self.targets[k].clear();
            }
            if body.modes()[m as usize].variable_targets()
                == Some(card_model::VariableTargets::EqualToughness)
                && !crate::targeting::equal_toughness(st, &top, top.targets[k].iter().copied())
            {
                self.targets[k].clear();
            }
            let mode = &body.modes()[m as usize];
            if mode.variable_targets() == Some(card_model::VariableTargets::DistinctControllers) {
                // CR 608.2b. Test all otherwise legal targets together
                // before removing any colliding controllers.
                let controller = |t| {
                    crate::targeting::is_legal(
                        st,
                        &mode.targets[0],
                        t,
                        top.controller,
                        Some(top.id),
                        None,
                    )
                    .then(|| crate::targeting::target_controller(st, t))
                    .flatten()
                };
                let players: Vec<_> = top.targets[k]
                    .iter()
                    .copied()
                    .filter_map(controller)
                    .collect();
                self.targets[k].retain(|&t| {
                    controller(t).is_some_and(|c| players.iter().filter(|&&p| p == c).count() == 1)
                });
            }
            if matches!(
                mode.variable_targets(),
                Some(card_model::VariableTargets::DifferentNamesUpTo(_))
            ) {
                // CR 400.7. The name is fixed in this graveyard.
                // On leaving it the card becomes a different object.
                self.targets[k].retain(|&t| crate::targeting::graveyard_name(st, t).is_some());
            }
            // D-562. A departed target cannot supply its mana value.
            // A distinct graveyard card at that value remains unaffected.
            if body.modes()[m as usize].variable_targets()
                == Some(card_model::VariableTargets::DifferentManaValuesUpToX)
            {
                let value = |t| crate::targeting::graveyard_value(st, t, top.x);
                self.targets[k].retain(|&t| {
                    value(t).is_some_and(|v| {
                        !top.targets[k]
                            .iter()
                            .any(|&u| t != u && value(u) == Some(v))
                    })
                });
            }
            if body.modes()[m as usize]
                .variable_targets()
                .is_some_and(|v| v.per_seat().is_some())
            {
                self.targets[k] = top.targets[k]
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(i, t)| {
                        crate::targeting::for_seat(st, t, top.target_gaps.slot(k, i)).then_some(t)
                    })
                    .collect();
                self.target_gaps.clear_mode(k);
            }
        }
        self.filters = top
            .modes
            .iter()
            .enumerate()
            .map(|(k, &m)| {
                let mode = &body.modes()[m as usize];
                if mode.groups.last().is_some_and(|g| g.variable.is_some()) {
                    // CR 608.2b. Include gaps so the first chosen member of
                    // a later group can never use an omitted target's filter.
                    (0..self.target_gaps.slot(k, self.targets[k].len()))
                        .map(|slot| {
                            mode.targets[card_model::TargetGroup::filter_slot(&mode.groups, slot)]
                                .clone()
                        })
                        .collect()
                } else {
                    mode.targets.clone()
                }
            })
            .collect();
        // CR 608.2b: if it has targets and all of them are now illegal, it doesn't resolve.
        let any = top.targets.iter().any(|targets| !targets.is_empty());
        let mut any_legal = false;
        for (k, ts) in self.targets.iter().enumerate() {
            for (i, &t) in ts.iter().enumerate() {
                any_legal |= is_legal(
                    st,
                    &self.filters[k][self.target_gaps.slot(k, i)],
                    t,
                    self.controller,
                    Some(top.id),
                    self.ability_source(st),
                );
            }
        }
        // CR 101.1. This instruction explicitly resolves even with an
        // illegal target. Keep that target unavailable to the exchange.
        let still_resolves =
            matches!(&body, Body::Effect(m) if m.effect == Effect::ExchangeOrSacrifice);
        if any && !any_legal && !still_resolves {
            st.emit(Event::Fizzled { object: top.id });
            return Some(self.leave_stack(st, MoveCause::Fizzled));
        }
        // CR 702.131a. On an instant or sorcery, ascend is its
        // first instruction. No blessing if the spell fizzled.
        if matches!(top.kind, StackKind::Spell)
            && st.zones.battlefield.len() >= 10
            && chars(st, top.id).has(card_model::Keyword::Ascend)
        {
            crate::ascend::spell(st, self.controller);
        }
        // It resolves: one more time this turn for this ability of its source (a spell is
        // not an ability, and counts for nothing).
        if let StackKind::Ability {
            source, ability, ..
        } = &top.kind
            && *source != ObjectId::NO_SOURCE
        {
            self.ability = Some(*ability);
            execute(
                st,
                GameAction::NoteResolved {
                    source: *source,
                    ability: *ability,
                },
            );
        }
        // What each legal target is now: "its controller", "its power" (CR 608.2h).
        let mut ability_targets = Vec::new();
        self.target_info = (0..self.targets.len())
            .map(|k| {
                // Keep LKI indexed by the printed slots used by
                // instructions, including gaps before a later group.
                (0..self.target_gaps.slot(k, self.targets[k].len()))
                    .map(|i| match self.target_at(st, k, i) {
                        Some(Target::Object(o))
                            if st.stack_object(o).is_some_and(|s| s.is_ability()) =>
                        {
                            ability_targets.push((k, i, o));
                            None
                        }
                        Some(Target::Object(o)) => TargetInfo::now(st, o),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        self.ability_targets = ability_targets;
        // CR 608.2b, 612.10, 702.47. Only after the target
        // check succeeds. Main instructions execute first.
        // CR 702.99a. Only a spell represented by a card can encode.
        // Resolve the printed instructions before choosing a creature.
        if top.kind == StackKind::Spell
            && !st.object(top.id).spell_copy
            && !st.object(top.id).is_token
            && let Some(index) = st
                .catalog
                .get(self.card)
                .abilities
                .iter()
                .find_map(|a| match a {
                    AbilityDef::Cipher { trigger } => Some(*trigger),
                    _ => None,
                })
        {
            self.work.push(Work::Encode(index));
        }
        for &(id, _) in top.spliced.iter().rev() {
            let (_, effect) = st.catalog.get(id).arcane_splice().expect("announced");
            self.queue_effect(0, effect.clone());
        }
        if let Body::Simultaneous(pair) = body {
            debug_assert_eq!(top.modes, [0, 1]);
            self.work
                .push(Work::EvalTogether(Box::new(pair.map(|m| m.effect))));
            return None;
        }
        // CR 700.2: chosen modes are performed in printed order (modes are stored sorted).
        for (k, &m) in top.modes.iter().enumerate().rev() {
            self.queue_effect(k, body.modes()[m as usize].effect.clone());
            if k > 0 {
                self.work.push(Work::ForgetNoted);
            }
        }
        None
    }

    /// CR 608.2b, 611.2e. Each chosen card or surviving target enters
    /// in one batch, with any added creature types or entry counters.
    pub(super) fn return_targets(
        &mut self,
        cards: Vec<ObjectId>,
        controller: Option<PlayerId>,
        entering: &[ContinuousEffect],
        counters: Option<(card_model::CounterKind, u32)>,
        tapped: bool,
    ) {
        if cards.is_empty() {
            return;
        }
        let effect = (!entering.is_empty()).then(|| {
            Box::new(crate::effects::EnteringEffect {
                copiable: Vec::new(),
                temporary: Vec::new(),
                emblems: Vec::new(),
                player_links: Vec::new(),
                text_change: None,
                controller: self.controller,
                source: self.source,
                card: self.card,
                effects: entering.to_vec(),
            })
        });
        let to = counters.map_or(CardDest::Battlefield { tapped }, |(kind, number)| {
            CardDest::BattlefieldWithCounters {
                tapped,
                kind,
                number,
            }
        });
        let moves = cards
            .into_iter()
            .map(|id| {
                let mut mv = move_to(id, to);
                if let Proposed::Move {
                    controller: c,
                    entering: e,
                    ..
                } = &mut mv
                {
                    *c = controller;
                    *e = effect.clone();
                }
                mv
            })
            .collect();
        self.queue_moves(moves);
    }

    /// CR 608.2n: as the final part of resolution, the spell goes to its owner's graveyard;
    /// an ability ceases to exist. CR 608.2m: if it already left the stack, nothing to do.
    pub(super) fn finish(mut self, st: &mut GameState) -> Flow {
        let id = self.object.expect("started");
        let Some(top) = st.stack_object(id) else {
            return Flow::done();
        };
        if matches!(top.kind, StackKind::Spell)
            && let Some(trigger) =
                st.catalog
                    .get(self.card)
                    .abilities
                    .iter()
                    .find_map(|a| match a {
                        AbilityDef::Paradigm { trigger } => Some(*trigger),
                        _ => None,
                    })
        {
            // CR 702.192a. Each supported spell of this name has
            // the same printed ability. Its permanent delayed entry
            // records the first resolution, even for a spell copy.
            self.spell_to = Some((card_model::CardDest::Exile, false));
            let recorded = st.delayed.iter().any(|delay| {
                delay.controller == self.controller
                    && st.catalog.get(delay.source_card).name == st.catalog.get(self.card).name
                    && st.catalog.ability(delay.ability) == &card_model::paradigm_trigger()
            });
            if !recorded {
                let delayed = crate::effects::Delayed {
                    subject_lki: None,
                    until_your_turn: false,
                    through_next_turn_of: None,
                    until_end_of_combat: false,
                    id: 0,
                    ability: card_model::AbilityId::granted(self.card, trigger),
                    every_time: true,
                    source: id,
                    source_card: self.card,
                    source_lki: self.source_chars(st),
                    controller: self.controller,
                    facts: crate::triggers::EventFacts::default(),
                    from_turn: st.turn.turn_number,
                    until_turn: None,
                    objects: Vec::new(),
                };
                execute(st, GameAction::AddDelayed { delayed });
            }
        }
        st.emit(Event::Resolved { spell: id });
        self.leave_stack(st, MoveCause::Resolve)
    }

    /// Take the object off the stack (CR 608.2n, or 608.2b when it fizzles). A spell card
    /// moving to the graveyard is a replaceable event.
    fn leave_stack(&self, st: &mut GameState, cause: MoveCause) -> Flow {
        let id = self.object.expect("started");
        match st.stack_object(id).map(|s| s.kind.clone()) {
            Some(StackKind::Spell) => {
                let mut mv = Proposed::moving(id, Zone::Graveyard, cause);
                if self.spell_to.is_none() {
                    mv = crate::replacement::resolving_destination(st, mv);
                }
                // CR 608.2n: a spell that resolved goes to its owner's graveyard, unless
                // its own effect says where it goes.
                if cause == MoveCause::Resolve
                    && let Some((dest, then_shuffle)) = self.spell_to
                    && let Proposed::Move {
                        to,
                        position,
                        shuffle,
                        ..
                    } = &mut mv
                {
                    let (zone, at, _) = card_dest(dest);
                    (*to, *position, *shuffle) = (zone, at, then_shuffle);
                }
                Flow::then(Frame::Apply(ApplyFrame::new(st, vec![mv])))
            }
            Some(StackKind::Ability { .. }) => {
                let reason = if cause == MoveCause::Fizzled {
                    crate::events::StackExit::NoLegalTargets
                } else {
                    crate::events::StackExit::Resolved
                };
                execute(
                    st,
                    GameAction::RemoveAbility {
                        ability: id,
                        reason,
                    },
                );
                Flow::done()
            }
            None => Flow::done(),
        }
    }
}

fn mutating(st: &GameState, so: &crate::stack::StackObject) -> bool {
    so.alt.is_some_and(|a| {
        matches!(
            super::super::altcost::alt_cost(st, a).kind,
            card_model::AltKind::Mutate
        )
    })
}

fn aura_target(st: &GameState, so: &crate::stack::StackObject) -> Option<card_model::TargetFilter> {
    if super::super::altcost::bestow(st, so.alt).is_some() {
        Some(card_model::TargetFilter::Creature)
    } else {
        st.card_def(so.id).enchant()
    }
}

/// The target rules of a spell or ability on the stack, per chosen mode: each slot's filter,
/// and the groups of slots that are one instance of "target" (CR 115.3). An Aura spell has
/// one: what it may enchant (CR 303.4a).
pub(super) fn stack_target_rules(
    st: &GameState,
    so: &crate::stack::StackObject,
) -> Option<TargetRules> {
    let body = match &so.kind {
        StackKind::Spell => match super::super::altcost::spell_body(st, so.id) {
            Some(b) => b,
            None => {
                let filter = if mutating(st, so) {
                    TargetFilter::Mutate
                } else {
                    aura_target(st, so)?
                };
                return Some(TargetRules {
                    filters: vec![vec![filter]],
                    groups: vec![Vec::new()],
                    distinct_players: false,
                });
            }
        },
        StackKind::Ability { ability, .. } => match st.catalog.ability(*ability) {
            AbilityDef::Activated { body, .. } | AbilityDef::Triggered { body, .. } => body.clone(),
            _ => return None,
        },
    };
    let modes: Vec<&card_model::Mode> = so
        .modes
        .iter()
        .filter_map(|&m| body.modes().get(m as usize))
        .collect();
    Some(TargetRules {
        filters: modes.iter().map(|m| m.targets.clone()).collect(),
        groups: modes.iter().map(|m| m.groups.clone()).collect(),
        distinct_players: matches!(
            body,
            Body::OptionalPlayerPair(_) | Body::DistinctOpponentModes(_)
        ),
    })
}

/// CR 101.2, 614.15, 701.6. Counter the actual object on the
/// stack. A self-replacement fixes the destination before any
/// further replacements (including flashback) see the move.
pub(super) fn counter_on_stack(
    st: &mut GameState,
    id: ObjectId,
    to: CardDest,
    by: PlayerId,
    cause: Option<ObjectId>,
) -> Vec<Proposed> {
    let Some(item) = st.stack_object(id) else {
        return Vec::new();
    };
    if crate::replacement::cant_be_countered(st, id)
        || (item.kind == StackKind::Spell
            && crate::replacement::spell_color_restricted(st, item.controller, cause, None))
    {
        return Vec::new();
    }
    match item.kind {
        StackKind::Spell => {
            st.emit(Event::Countered { object: id });
            crate::triggers::detect_spell_countered(st, id, by);
            let mut proposal = move_with_cause(id, to, MoveCause::Countered);
            if let Proposed::Move {
                to: Zone::Battlefield,
                controller,
                ..
            } = &mut proposal
            {
                *controller = Some(by);
            }
            vec![proposal]
        }
        StackKind::Ability { .. } => {
            st.emit(Event::Countered { object: id });
            execute(
                st,
                GameAction::RemoveAbility {
                    ability: id,
                    reason: crate::events::StackExit::Countered,
                },
            );
            Vec::new()
        }
    }
}
