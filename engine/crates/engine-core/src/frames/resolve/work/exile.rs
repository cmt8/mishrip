//! CR 406.3, 607. Hidden and linked exiled cards and information about them.

use super::*;

impl ResolveFrame {
    /// CR 113.7a, 400.7. Use the saved relationships even if
    /// the Equipment moved. A returning creature has a new identity.
    pub(super) fn resume_exile_combat_partner(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                return Continue(());
            };
            let cause = MoveCause::LinkedExile {
                source: self.source,
                ability: self.ability.expect("printed combat trigger"),
            };
            return Break(Pause::push(
                self.apply(st, vec![Proposed::moving(*card, Zone::Exile, cause)]),
            ));
        }
        let Some(trigger) = self.object.and_then(|id| st.stack_object(id)) else {
            return Continue(());
        };
        let options: Vec<_> = trigger
            .remembered
            .iter()
            .copied()
            .filter(|&id| {
                st.objects
                    .get(&id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            })
            .map(|card| OptionDesc::Card { card })
            .collect();
        if options.is_empty() {
            return Continue(());
        }
        self.work.push(Work::MayExileCombatPartner);
        Break(Pause::Ask(
            self.controller,
            ChoiceKind::ChooseToExile,
            Primitive::PickN { min: 0, max: 1 },
            options,
        ))
    }
    /// CR 608.2d,f. The next decision is made only after both the
    /// previous exile and its damage, including replacement effects.
    pub(super) fn resume_exile_top_for_targets(
        &mut self,
        st: &GameState,
        input: &mut Option<Input>,
        mut group: Vec<Target>,
    ) -> Progress {
        let Some(card) = crate::players::library_top(st, self.controller) else {
            return Continue(());
        };
        let index = if group.len() == 1 {
            0
        } else if let Some(inp) = input.take() {
            let Some(OptionDesc::Target { target }) = inp.picked_one() else {
                unreachable!()
            };
            group
                .iter()
                .position(|t| t == target)
                .expect("offered target")
        } else {
            let options = group
                .iter()
                .map(|&target| OptionDesc::Target { target })
                .collect();
            self.work.push(Work::ExileTopForTargets(group));
            return Break(Pause::AskOne(
                self.controller,
                ChoiceKind::NextDamageTarget,
                options,
            ));
        };
        let target = group.remove(index);
        if !group.is_empty() {
            self.work.push(Work::ExileTopForTargets(group));
        }
        self.work.push(Work::DamageFromExiledTop {
            target,
            before: self.noted.len(),
        });
        self.queue_moves(vec![move_to(card, CardDest::Exile)]);
        Continue(())
    }

    pub(super) fn damage_from_exiled_top(
        &mut self,
        st: &mut GameState,
        target: Target,
        before: usize,
    ) -> Progress {
        // CR 400.7j, 120.8. The active Note only retains actual exiles.
        let Some(card) = self.noted.get(before) else {
            return Continue(());
        };
        let amount = chars(st, card.object).mana_value();
        if amount != 0 {
            let to = match target {
                Target::Object(id) => DamageTarget::Object(id),
                Target::Player(p) => DamageTarget::Player(p),
            };
            let hit = self.damage(st, to, amount);
            return Break(Pause::push(self.apply(st, vec![hit])));
        }
        Continue(())
    }

    pub(super) fn resume_encode(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        trigger: u16,
    ) -> Progress {
        let id = self.object.expect("resolving");
        if st.stack_object(id).is_none() {
            return Continue(());
        }
        if let Some(inp) = input.take() {
            if let Some(OptionDesc::Card { card }) = inp.picked_one() {
                let mv = Proposed::moving(
                    id,
                    Zone::Exile,
                    MoveCause::Encode {
                        bearer: *card,
                        trigger,
                    },
                );
                st.emit(Event::Resolved { spell: id });
                return Break(Pause::Finish(Flow::then(Frame::Apply(ApplyFrame::new(
                    st,
                    vec![mv],
                )))));
            }
        } else {
            let p = self.controller;
            let options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&object| {
                    let c = chars(st, object);
                    c.controller == p && c.is(CardType::Creature)
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if !options.is_empty() {
                self.work.push(Work::Encode(trigger));
                return Break(Pause::Ask(
                    p,
                    ChoiceKind::Encode,
                    Primitive::PickN { min: 0, max: 1 },
                    options,
                ));
            }
        }
        Continue(())
    }

    /// CR 400.7j, 406.2, 608.2c. Follow each physical card only
    /// to its intended destination. An unchanged top cannot loop.
    pub(super) fn resume_exile_to_hand_damage(
        &mut self,
        st: &mut GameState,
        repeat_at: u32,
        mut received: u32,
        step: ExileToHandStep,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let again = match step {
            ExileToHandStep::Next => true,
            ExileToHandStep::Exiling { old, instance } => {
                if let Some(&card) = st
                    .zones
                    .list(Zone::Exile, player)
                    .iter()
                    .find(|id| st.object(**id).card_instance == instance)
                {
                    let c = chars(st, card);
                    if !c.is(CardType::Land) {
                        self.work.push(Work::ExileToHandDamage {
                            repeat_at,
                            received,
                            step: ExileToHandStep::Taking {
                                instance,
                                again: c.mana_value() >= repeat_at,
                            },
                        });
                        self.queue_moves(vec![move_to(card, CardDest::Hand)]);
                        return Continue(());
                    }
                }
                crate::players::library_top(st, player) != Some(old)
            }
            ExileToHandStep::Taking { instance, again } => {
                if st
                    .zones
                    .list(Zone::Hand, player)
                    .iter()
                    .any(|id| st.object(*id).card_instance == instance)
                {
                    received = received.saturating_add(1);
                }
                again
            }
        };
        if again && let Some(old) = crate::players::library_top(st, player) {
            self.work.push(Work::ExileToHandDamage {
                repeat_at,
                received,
                step: ExileToHandStep::Exiling {
                    old,
                    instance: st.object(old).card_instance,
                },
            });
            self.queue_moves(vec![move_to(old, CardDest::Exile)]);
        } else if received != 0 {
            // CR 120.8. This is a single, source-attributed hit.
            let hit = self.damage(st, DamageTarget::Player(player), received);
            let frame = self.apply(st, vec![hit]);
            return Break(Pause::push(frame));
        }
        Continue(())
    }

    pub(super) fn resume_unique_exile(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut seen: Vec<card_model::CardDefId>,
        step: UniqueStep,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let choose = match step {
            UniqueStep::Next => {
                let Some(top) = crate::players::library_top(st, player) else {
                    return Continue(());
                };
                self.work.push(Work::UniqueExile {
                    seen,
                    step: UniqueStep::Exiled {
                        old: top,
                        instance: st.object(top).card_instance,
                    },
                });
                let apply = self.apply(
                    st,
                    vec![Proposed::moving(top, Zone::Exile, MoveCause::Rule)],
                );
                return Break(Pause::push(apply));
            }
            UniqueStep::Exiled { old, instance } => {
                let Some(&id) = st
                    .zones
                    .list(Zone::Exile, player)
                    .iter()
                    .find(|id| st.object(**id).card_instance == instance)
                else {
                    // A replacement can leave the top unchanged.
                    if crate::players::library_top(st, player) != Some(old) {
                        self.work.push(Work::UniqueExile {
                            seen,
                            step: UniqueStep::Next,
                        });
                    }
                    return Continue(());
                };
                let def = st.card_def(id);
                if seen.iter().any(|prev| {
                    printed_names(st.catalog.get(*prev))
                        .any(|name| printed_names(def).any(|other| name == other))
                }) {
                    return Continue(());
                }
                seen.push(st.face_card(id));
                id
            }
            UniqueStep::Choose(card) => card,
            UniqueStep::Kept(instance) => {
                if !st
                    .zones
                    .list(Zone::Hand, player)
                    .iter()
                    .any(|id| st.object(*id).card_instance == instance)
                {
                    self.work.push(Work::UniqueExile {
                        seen,
                        step: UniqueStep::Next,
                    });
                }
                return Continue(());
            }
        };
        let Some(inp) = input.take() else {
            self.work.push(Work::UniqueExile {
                seen,
                step: UniqueStep::Choose(choose),
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::KeepExiled,
                vec![OptionDesc::Card { card: choose }, OptionDesc::Decline],
            ));
        };
        if matches!(inp.picked_one(), Some(OptionDesc::Card { .. })) {
            self.work.push(Work::UniqueExile {
                seen,
                step: UniqueStep::Kept(st.object(choose).card_instance),
            });
            let apply = self.apply(
                st,
                vec![Proposed::moving(choose, Zone::Hand, MoveCause::Rule)],
            );
            return Break(Pause::push(apply));
        }
        self.work.push(Work::UniqueExile {
            seen,
            step: UniqueStep::Next,
        });
        Continue(())
    }

    pub(super) fn resume_put_exiled_lands(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
    ) -> Progress {
        let player = self.controller;
        let tapped = matches!(item, Work::PutOneExiledLandTapped);
        let (owner, one_noted) = if let Work::PutExiledLands { owner } = item {
            (owner, false)
        } else {
            (player, true)
        };
        if !st.in_game(player) || !st.in_game(owner) {
            return Continue(());
        }
        let Some(answer) = input.take() else {
            let noted = one_noted.then(|| self.findable_noted(st));
            let options: Vec<_> = st
                .zones
                .exile
                .iter()
                .copied()
                .filter(|&id| {
                    let card = st.object(id);
                    card.owner == owner
                        && noted.as_ref().is_none_or(|ids| ids.contains(&id))
                        && card.face_down.is_none()
                        && crate::copy::is_card(card)
                        && chars(st, id).is(CardType::Land)
                        && !crate::layers::entry_prohibited(st, id)
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return Continue(());
            }
            self.work.push(item);
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseFrom {
                    owner,
                    zone: Zone::Exile,
                },
                Primitive::PickN {
                    min: 0,
                    max: if one_noted { 1 } else { options.len() },
                },
                options,
            ));
        };
        let moves: Vec<_> = answer
            .picked()
            .into_iter()
            .map(|option| {
                let OptionDesc::Card { card } = option else {
                    unreachable!()
                };
                let mut proposed = move_to(*card, CardDest::Battlefield { tapped });
                if let Proposed::Move { controller, .. } = &mut proposed {
                    *controller = Some(player);
                }
                proposed
            })
            .collect();
        if !moves.is_empty() {
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_choose_exiled_for_play(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            self.noted.clear();
            return Continue(());
        }
        let selected = if let Some(inp) = input.take() {
            match inp.picked()[0] {
                OptionDesc::Card { card } => Some(*card),
                _ => unreachable!(),
            }
        } else {
            // CR 400.7. Never offer earlier exiles or follow a
            // card that moved somewhere else in the meantime.
            let mut cards = self.findable_noted(st);
            cards.retain(|&id| {
                st.object(id).zone == Zone::Exile && st.object(id).face_down.is_none()
            });
            if cards.len() > 1 {
                self.work.push(Work::ChooseExiledForPlay);
                return Break(Pause::AskOne(
                    player,
                    ChoiceKind::ChooseFrom {
                        owner: player,
                        zone: Zone::Exile,
                    },
                    cards
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .collect(),
                ));
            }
            cards.first().copied()
        };
        self.noted.retain(|n| Some(n.object) == selected);
        Continue(())
    }

    pub(super) fn resume_choose_marked_exile(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
    ) -> Progress {
        let p = self.controller;
        self.noted.clear();
        if !st.in_game(p) {
            return Continue(());
        }
        let object = if let Some(inp) = input.take() {
            match inp.picked()[0] {
                OptionDesc::Card { card } => *card,
                _ => unreachable!(),
            }
        } else {
            let options: Vec<_> = if let Work::ChooseMarkedExile(kind) = item {
                st.zones
                    .exile
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let o = st.object(id);
                        o.owner != p && crate::copy::is_card(o) && o.counters_of(kind) > 0
                    })
                    .map(|card| OptionDesc::Card { card })
                    .collect()
            } else {
                self.linked_cards(st)
                    .into_iter()
                    .filter(|&id| {
                        if !matches!(item, Work::ChooseLinkedCreatureForX) {
                            return true;
                        }
                        let c = chars(st, id);
                        c.is(card_model::CardType::Creature) && c.mana_value() == self.x
                    })
                    .map(|card| OptionDesc::Card { card })
                    .collect()
            };
            match options.as_slice() {
                [] => return Continue(()),
                [OptionDesc::Card { card }] => *card,
                _ => {
                    self.work.push(item);
                    return Break(Pause::Ask(
                        p,
                        ChoiceKind::ChooseCards,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
            }
        };
        self.noted.push(NotedCard {
            object,
            at: Zone::Exile,
            findable: true,
            before: None,
            was_source: false,
        });
        Continue(())
    }

    pub(super) fn resume_exile_nonlands(
        &mut self,
        st: &mut GameState,
        mut players: Vec<PlayerId>,
        pending: Vec<(PlayerId, ObjectId, CardInstanceId)>,
        mut found: Vec<ObjectId>,
        after_exclusion: Option<u32>,
    ) -> Progress {
        // CR 400.7. A land or a move redirected to another
        // zone is not the nonland being sought. An impossible
        // move cannot repeatedly offer the same top card.
        for (p, old, instance) in pending {
            if let Some(o) = st.objects.values().find(|o| o.card_instance == instance) {
                if o.id == old {
                    continue;
                }
                if o.zone == Zone::Exile {
                    let land = chars(st, o.id).is(CardType::Land);
                    if !land || after_exclusion.is_some() {
                        found.push(o.id);
                    }
                    if !land {
                        continue;
                    }
                }
            }
            players.push(p);
        }
        let mut pending = Vec::new();
        let mut events = Vec::new();
        for p in players {
            if st.in_game(p)
                && let Some(top) = crate::players::library_top(st, p)
            {
                pending.push((p, top, st.object(top).card_instance));
                events.push(Proposed::moving(top, Zone::Exile, MoveCause::Rule));
            }
        }
        if !events.is_empty() {
            self.work.push(Work::ExileNonlands {
                players: Vec::new(),
                pending,
                found,
                after_exclusion,
            });
            let apply = self.apply(st, events);
            return Break(Pause::push(apply));
        }
        found.retain(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Exile));
        if !found.is_empty() {
            self.work.push(Work::OfferExiled {
                cards: found,
                after_exclusion,
            });
        }
        Continue(())
    }

    pub(super) fn resume_offer_exiled(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut cards: Vec<ObjectId>,
        after_exclusion: Option<u32>,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        // The two mandatory choices use distinct option types.
        // After an opponent picks a card we only need its ID.
        let answer = input.take();
        let picked = answer.as_ref().and_then(Input::picked_one);
        if let Some(OptionDesc::Card { card }) = picked {
            cards.retain(|id| id != card);
        } else if after_exclusion.is_some() {
            // CR 608.2d. An opponent can exclude any nonland,
            // even if its spell could not legally be cast.
            let nonlands: Vec<_> = cards
                .iter()
                .copied()
                .filter(|&id| !chars(st, id).is(CardType::Land))
                .collect();
            match nonlands.as_slice() {
                [] => {}
                [one] => cards.retain(|id| id != one),
                _ => {
                    let opponents = st.opponents(p);
                    let chooser = match (picked, opponents.as_slice()) {
                        (Some(OptionDesc::Player { player }), _) => *player,
                        (_, []) => return Continue(()),
                        (_, [one]) => *one,
                        _ => {
                            self.work.push(Work::OfferExiled {
                                cards,
                                after_exclusion,
                            });
                            return Break(Pause::AskOne(
                                p,
                                ChoiceKind::ChoosePlayer,
                                opponents
                                    .into_iter()
                                    .map(|player| OptionDesc::Player { player })
                                    .collect(),
                            ));
                        }
                    };
                    self.work.push(Work::OfferExiled {
                        cards,
                        after_exclusion,
                    });
                    return Break(Pause::AskOne(
                        chooser,
                        ChoiceKind::ExcludeFromCast,
                        nonlands
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    ));
                }
            }
        }
        // CR 608.2g, 712.8c. The controller chooses individual
        // spell faces after the whole card has been excluded.
        if !cards.is_empty() {
            self.work.push(Work::PlayNow {
                caster: None,
                any_type: false,
                private_hand: false,
                shared_limit: None,
                cards,
                faces: true,
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                left: after_exclusion,
            });
        }
        Continue(())
    }
}
