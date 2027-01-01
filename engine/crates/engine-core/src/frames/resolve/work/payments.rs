//! CR 118, 608.2g. Offer and accept payments, then schedule their consequences.

use super::*;

pub(super) struct PayStep {
    pub(super) k: usize,
    pub(super) player: PlayerId,
    pub(super) cost: Box<card_model::Cost>,
    pub(super) paid: Box<Effect>,
    pub(super) unpaid: Box<Effect>,
}

impl ResolveFrame {
    /// CR 119.4, 608.2c–d, 701.20a. Reveal and finish one card,
    /// including replacement decisions, before inspecting the next.
    pub(super) fn resume_exile_by_life(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut players: Vec<PlayerId>,
        revealed: Option<ObjectId>,
    ) -> Progress {
        players.retain(|&p| st.in_game(p));
        let Some(&player) = players.first() else {
            return Continue(());
        };
        let Some(card) = crate::players::library_top(st, self.controller) else {
            return Continue(());
        };
        let price = chars(st, card).mana_value();
        let paid = if let Some(shown) = revealed {
            debug_assert_eq!(shown, card);
            input.take().is_some_and(|inp| {
                matches!(
                    inp.picked_one(),
                    Some(OptionDesc::Accept | OptionDesc::PayCost { .. })
                )
            })
        } else {
            st.emit(Event::Revealed {
                player: self.controller,
                cards: vec![card],
            });
            if crate::players::can_pay_life(st, player, price) {
                self.work.push(Work::OfferExileByLife {
                    players,
                    revealed: Some(card),
                });
                return Break(Pause::AskOne(
                    player,
                    ChoiceKind::PayUnlessCost,
                    vec![
                        // CR 119.4b. A zero payment is a real choice,
                        // though the empty Cost has no printed components.
                        if price == 0 {
                            OptionDesc::Accept
                        } else {
                            OptionDesc::PayCost {
                                cost: Box::new(card_model::Cost {
                                    life: price,
                                    ..Default::default()
                                }),
                            }
                        },
                        OptionDesc::Decline,
                    ],
                ));
            }
            false
        };
        st.emit(Event::UnlessPaid {
            player,
            object: self.object.expect("started"),
            paid,
        });
        players.remove(0);
        if !players.is_empty() {
            self.work.push(Work::OfferExileByLife {
                players,
                revealed: None,
            });
        }
        self.work.push(Work::RevealedForEntry(vec![card]));
        self.queue_moves(vec![move_to(
            card,
            if paid {
                CardDest::Exile
            } else {
                CardDest::Hand
            },
        )]);
        if paid && price > 0 {
            let frame = self.apply(st, vec![Proposed::pay_life(player, price)]);
            return Break(Pause::push(frame));
        }
        Continue(())
    }

    /// CR 118.11, 119.4. Finish each payment before deciding whether
    /// the next player can pay. No state-based actions mid-resolution.
    pub(super) fn resume_life_rounds(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        token: card_model::CardDefId,
        mut totals: Vec<(PlayerId, u32)>,
        mut next: usize,
        mut any_paid: bool,
    ) -> Progress {
        loop {
            if next == totals.len() {
                if !any_paid {
                    break;
                }
                next = 0;
                any_paid = false;
            }
            let (player, paid) = totals[next];
            if let Some(inp) = input.take() {
                let crate::decision::Response::Number(price) = inp.response else {
                    unreachable!()
                };
                if price != 0 {
                    totals[next].1 = paid.saturating_add(price);
                    self.work.push(Work::LifeRoundsForTokens {
                        token,
                        totals,
                        next: next + 1,
                        any_paid: true,
                    });
                    let frame = self.apply(st, vec![Proposed::pay_life(player, price)]);
                    return Break(Pause::push(frame));
                }
            } else if st.in_game(player) && crate::players::can_pay_life(st, player, 1) {
                let max = st.player(player).life as u32;
                self.work.push(Work::LifeRoundsForTokens {
                    token,
                    totals,
                    next,
                    any_paid,
                });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::PayLifeForTokens { paid },
                    Primitive::PickNumber { min: 0, max },
                    Vec::new(),
                ));
            }
            next += 1;
        }

        // CR 701.6. One batch, one replacement pipeline and one
        // trigger snapshot for all players' tokens.
        let events: Vec<_> = totals
            .into_iter()
            .filter(|&(player, n)| n > 0 && st.in_game(player))
            .map(|(player, n)| Self::tokens(token, player, n, false, false))
            .collect();
        if events.is_empty() {
            return Continue(());
        }
        Break(Pause::push(self.apply(st, events)))
    }

    /// CR 608.2d. These are choices made after payment, not targets.
    pub(super) fn resume_stun_tapped(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        mut tapped: Vec<ObjectId>,
        paid: u32,
    ) -> Progress {
        let kind = card_model::CounterKind::STUN;
        if let Some(inp) = input.take() {
            let events: Vec<_> = inp
                .picked()
                .into_iter()
                .map(|o| {
                    let OptionDesc::Card { card } = o else {
                        unreachable!("chosen creature")
                    };
                    Proposed::PutCounters {
                        by: Some(self.controller),
                        from_effect: true,
                        object: *card,
                        kind,
                        count: 1,
                    }
                })
                .collect();
            if events.is_empty() {
                return Continue(());
            }
            return Break(Pause::push(self.apply(st, events)));
        }
        tapped.retain(|&id| st.still_there(id) && crate::layers::can_put_counters(st, id, kind));
        if tapped.is_empty() {
            return Continue(());
        }
        let options = tapped
            .iter()
            .map(|&card| OptionDesc::Card { card })
            .collect();
        let max = paid.min(tapped.len() as u32) as usize;
        self.work.push(Work::EnergyForStun {
            k,
            tapped,
            paid: Some(paid),
        });
        Break(Pause::Ask(
            self.controller,
            ChoiceKind::ChooseForCounters { kind, count: 1 },
            Primitive::PickN { min: 0, max },
            options,
        ))
    }

    pub(super) fn resume_spend_energy(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
        k: usize,
    ) -> Progress {
        let player = self.controller;
        // CR 107.14, 118.3. Only energy actually available
        // after replacement effects can be spent.
        let max = st
            .player(player)
            .counters_of(card_model::CounterKind::ENERGY);
        let n = if let Some(inp) = input.take() {
            let crate::decision::Response::Number(n) = inp.response else {
                unreachable!()
            };
            n
        } else if max == 0 {
            0
        } else {
            let kind = if matches!(item, Work::SpendEnergy { .. } | Work::EnergyForStun { .. }) {
                ChoiceKind::SpendEnergy
            } else {
                ChoiceKind::ChooseX
            };
            self.work.push(item);
            return Break(Pause::Ask(
                player,
                kind,
                Primitive::PickNumber { min: 0, max },
                Vec::new(),
            ));
        };
        // D-1482. A zero payment can still determine the
        // threshold for a subsequent unconditional action.
        if let Work::EnergyForStun { tapped, .. } = item {
            if n > 0 {
                self.work.push(Work::EnergyForStun {
                    k,
                    tapped,
                    paid: Some(n),
                });
            }
        } else if let Some(effect) = energy::after_payment(item, n) {
            self.queue_effect(k, effect);
        }
        if n > 0 {
            self.work.push(Work::PayAvailable {
                cost: Box::new(card_model::Cost {
                    energy: n,
                    ..Default::default()
                }),
                x: None,
            });
        }
        Continue(())
    }

    pub(super) fn resume_pay_to_look(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
        k: usize,
    ) -> Progress {
        let player = self.controller;
        let Some(inp) = input.take() else {
            let max = crate::frames::cast::CastFrame::contribution_limit(st, player, self.source);
            self.work.push(item);
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseX,
                Primitive::PickNumber { min: 0, max },
                Vec::new(),
            ));
        };
        let crate::decision::Response::Number(n) = inp.response else {
            unreachable!()
        };
        st.emit(Event::NumbersRevealed {
            object: self.source,
            choices: vec![(player, n)],
        });
        if n > 0 {
            // CR 608.2g. Pay before looking. The payment is
            // generic and carries no X symbol or spell type.
            self.queue_effect(
                k,
                Effect::Dig {
                    who: PlayerRef::You,
                    count: Amount::Fixed(n),
                    reveal: false,
                    take: Take::Exactly(1),
                    cards: Vec::new(),
                    to: CardDest::Hand,
                    note_revealed: false,
                    attach_equipment: false,
                    entry_counters: None,
                    reveal_taken: false,
                    rest: CardDest::LibraryBottom,
                    rest_random: true,
                },
            );
            let payment =
                crate::frames::cast::CastFrame::contribution(player, self.source, self.object, n);
            return Break(Pause::push(Frame::cast(payment)));
        }
        Continue(())
    }

    pub(super) fn resume_join_forces(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut players: Vec<PlayerId>,
        paid: u32,
    ) -> Progress {
        let Some(&player) = players.last() else {
            self.x = paid;
            return Continue(());
        };
        let Some(inp) = input.take() else {
            let max = crate::frames::cast::CastFrame::contribution_limit(st, player, self.source);
            self.work.push(Work::JoinForces { players, paid });
            return Break(Pause::Ask(
                player,
                ChoiceKind::JoinForces { paid },
                Primitive::PickNumber { min: 0, max },
                Vec::new(),
            ));
        };
        let crate::decision::Response::Number(n) = inp.response else {
            unreachable!()
        };
        st.emit(Event::NumbersRevealed {
            object: self.source,
            choices: vec![(player, n)],
        });
        players.pop();
        self.work.push(Work::JoinForces {
            players,
            paid: paid.saturating_add(n),
        });
        if n > 0 {
            let payment =
                crate::frames::cast::CastFrame::contribution(player, self.source, self.object, n);
            return Break(Pause::push(Frame::cast(payment)));
        }
        Continue(())
    }

    /// CR 603.12. The payment is performed above the queued
    /// reflexive instruction, which remembers X even when it is zero.
    fn queue_paid_x(&mut self, st: &mut GameState, k: usize, ability: u16, x: u32) {
        self.queue_effect(
            k,
            Effect::DelayedTrigger {
                ability,
                window: card_model::DelayWindow::Reflexive,
                player: None,
                amount: Some(Amount::Fixed(x)),
                objects: None,
                one: false,
                every_time: false,
            },
        );
        st.emit(Event::UnlessPaid {
            player: self.controller,
            object: self.object.expect("started"),
            paid: true,
        });
    }

    pub(super) fn resume_evidence(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        ability: u16,
        x: Option<u32>,
        mut selected: Vec<ObjectId>,
    ) -> Progress {
        use crate::frames::cast::{GraveyardGroup, graveyard_cost_cards};
        let player = self.controller;
        let cards = graveyard_cost_cards(st, player, None);
        let x = if let Some(x) = x {
            x
        } else if let Some(answer) = input.take() {
            let crate::decision::Response::Number(n) = answer.response else {
                unreachable!("evidence X")
            };
            n
        } else {
            // CR 107.3f, 701.59b. Only offer values that can be
            // covered by the cards currently in this graveyard.
            let max = cards.iter().fold(0u32, |total, &id| {
                total.saturating_add(chars(st, id).mana_value())
            });
            self.work.push(Work::CollectEvidence {
                k,
                ability,
                x: None,
                selected,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseX,
                Primitive::PickNumber { min: 0, max },
                Vec::new(),
            ));
        };
        if let Some((kind, primitive, options)) =
            GraveyardGroup::evidence(x).pick(st, input.take(), cards, &mut selected)
        {
            self.work.push(Work::CollectEvidence {
                k,
                ability,
                x: Some(x),
                selected,
            });
            return Break(Pause::Ask(player, kind, primitive, options));
        }
        self.queue_paid_x(st, k, ability, x);
        if !selected.is_empty() {
            self.queue_moves(
                selected
                    .into_iter()
                    .map(|id| move_to(id, CardDest::Exile))
                    .collect(),
            );
        }
        Continue(())
    }

    pub(super) fn resume_reflexive_x(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        ability: u16,
        color: Option<card_model::Color>,
    ) -> Progress {
        // CR 603.12a. Zero repetitions decline this instruction;
        // a different instruction paying X=0 can still trigger.
        let cap = match st
            .catalog
            .ability(card_model::AbilityId::granted(self.card, ability))
        {
            AbilityDef::Triggered {
                when: card_model::Trigger::PaidModes,
                body: Body::Modal { max, .. },
                ..
            } => Some(u32::from(*max)),
            _ => None,
        };
        let player = self.controller;
        let x = match input.take() {
            Some(inp) => match inp.response {
                crate::decision::Response::Number(n) => n,
                ref r => unreachable!("not a number: {r:?}"),
            },
            None => {
                let max = crate::frames::cast::CastFrame::x_limit(st, player, self.source, color);
                let max = cap.map_or(max, |limit| max.min(limit));
                if cap.is_some() && max == 0 {
                    return Continue(());
                }
                self.work.push(Work::ReflexiveX { k, ability, color });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::ChooseX,
                    Primitive::PickNumber { min: 0, max },
                    Vec::new(),
                ));
            }
        };
        if cap.is_some() && x == 0 {
            return Continue(());
        }
        self.queue_paid_x(st, k, ability, x);
        let payment =
            crate::frames::cast::CastFrame::pay_x(player, self.source, self.object, color, x);
        Break(Pause::push(Frame::cast(payment)))
    }

    pub(super) fn resume_pay_to_draw(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
        k: usize,
    ) -> Progress {
        let player = self.controller;
        let life = matches!(item, Work::PayLifeForDraw { .. });
        let cost = |n| {
            if let Work::PayManaForDraw { mana, .. } = &item {
                card_model::Cost {
                    mana: Some(mana.clone()),
                    ..Default::default()
                }
            } else if life {
                card_model::Cost {
                    life: n,
                    ..Default::default()
                }
            } else {
                card_model::Cost {
                    mana: Some(card_model::ManaCost {
                        symbols: vec![card_model::ManaSymbol::X],
                    }),
                    ..card_model::Cost::default()
                }
            }
        };
        let n = match input.take() {
            Some(inp) => match inp.response {
                crate::decision::Response::Number(n) => n,
                ref r => unreachable!("not a number: {r:?}"),
            },
            None => {
                // CR 107.3f, 118.3, 119.4, 605.3a. An unrestricted X
                // uses the planner's upper bound. A smaller payment
                // of the same kind is always payable.
                let max = if matches!(item, Work::PayManaForDraw { .. }) {
                    use crate::frames::cast::CastFrame;
                    let payment = CastFrame::payment(player, self.source, cost(0), self.object);
                    CastFrame::payment_limit(st, player, payment, None)
                } else {
                    let mut max = 0;
                    let mut upper = if life {
                        st.player(player).life.max(0) as u32
                    } else {
                        self.facts.amount
                    };
                    while max < upper {
                        let mid = max + (upper - max).div_ceil(2);
                        if crate::frames::cast::can_pay_x(st, player, self.source, &cost(mid), mid)
                        {
                            max = mid;
                        } else {
                            upper = mid - 1;
                        }
                    }
                    max
                };
                self.work.push(item);
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::ChooseX,
                    Primitive::PickNumber { min: 0, max },
                    Vec::new(),
                ));
            }
        };
        self.queue_effect(
            k,
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(n),
            },
        );
        self.work.push(Work::PayAvailable {
            cost: Box::new(cost(n)),
            x: (!life).then_some(n),
        });
        Continue(())
    }

    pub(super) fn resume_draw_unless_payment(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        price: Work,
    ) -> Progress {
        let (k, player, first, what, count, draw_if_paid) = match price {
            Work::DrawUnlessPayment { k, player, life } => (
                k,
                player,
                card_model::Cost {
                    life,
                    ..Default::default()
                },
                CardType::Creature,
                1,
                false,
            ),
            Work::DiscardOrSacrificeToDraw { k, what, count } => (
                k,
                self.controller,
                card_model::Cost {
                    discard: Some(card_model::CostChoice {
                        count: 1,
                        what: vec![Selector::default()],
                    }),
                    ..Default::default()
                },
                what,
                count,
                true,
            ),
            _ => unreachable!(),
        };
        let chosen = if let Some(inp) = input.take() {
            match inp.picked_one() {
                Some(OptionDesc::PayCost { cost }) => Some(cost.clone()),
                _ => None,
            }
        } else {
            let prices = [
                first,
                card_model::Cost {
                    sacrifice: Some(card_model::CostChoice {
                        count: 1,
                        what: vec![Selector {
                            types: vec![what],
                            ..Default::default()
                        }],
                    }),
                    ..Default::default()
                },
            ];
            let mut options: Vec<_> = prices
                .into_iter()
                .filter(|cost| crate::frames::cast::can_pay(st, player, self.source, cost))
                .map(|cost| OptionDesc::PayCost {
                    cost: Box::new(cost),
                })
                .collect();
            if !options.is_empty() {
                options.push(OptionDesc::Decline);
                self.work.push(price);
                return Break(Pause::AskOne(player, ChoiceKind::PayUnlessCost, options));
            }
            None
        };
        st.emit(Event::UnlessPaid {
            player,
            object: self.object.expect("started"),
            paid: chosen.is_some(),
        });
        if chosen.is_some() == draw_if_paid {
            self.queue_effect(
                k,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(count),
                },
            );
        }
        if let Some(cost) = chosen {
            let payment =
                crate::frames::cast::CastFrame::payment(player, self.source, *cost, self.object);
            return Break(Pause::push(Frame::cast(payment)));
        }
        Continue(())
    }

    pub(super) fn resume_pay(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        PayStep {
            k,
            player,
            cost,
            paid,
            unpaid,
        }: PayStep,
    ) -> Progress {
        match input.take() {
            // CR 118.3: a player can't pay a cost they can't pay in full; then
            // there is nothing to ask.
            None if st.in_game(player)
                && crate::frames::cast::can_pay_x(
                    st,
                    player,
                    self.payment_source(st, &cost),
                    &cost,
                    self.x,
                ) =>
            {
                // Show the resolved number, but preserve {X}
                // in the actual payment for CR 106.6.
                let display_cost = || {
                    let mut shown = cost.clone();
                    if let Some(m) = &mut shown.mana {
                        for symbol in &mut m.symbols {
                            if *symbol == card_model::ManaSymbol::X {
                                *symbol = card_model::ManaSymbol::Generic(self.x);
                            }
                        }
                    }
                    shown
                };
                // Ward (CR 702.21a): the decision says what is paid and what is
                // countered otherwise.
                let at_stake = match &*unpaid {
                    Effect::CounterIt {
                        what: card_model::ObjRef::Triggering,
                    } => self.subject.filter(|id| st.stack_object(*id).is_some()),
                    _ => None,
                };
                let (kind, options) = match at_stake {
                    Some(at_stake) => (
                        ChoiceKind::PayToSave { at_stake },
                        vec![
                            OptionDesc::PayCost {
                                cost: display_cost(),
                            },
                            OptionDesc::Decline,
                        ],
                    ),
                    None if self.ability.is_some_and(|id| {
                        matches!(
                            st.catalog.ability(id),
                            AbilityDef::Triggered {
                                when: card_model::Trigger::Echo,
                                ..
                            }
                        )
                    }) =>
                    {
                        (
                            ChoiceKind::PayEcho {
                                source: self.source,
                            },
                            vec![
                                OptionDesc::PayCost {
                                    cost: display_cost(),
                                },
                                OptionDesc::Decline,
                            ],
                        )
                    }
                    None if self.ability.is_some_and(|id| {
                        matches!(
                            st.catalog.ability(id),
                            AbilityDef::Triggered {
                                when: card_model::Trigger::EnchantedUpkeep,
                                ..
                            } | AbilityDef::Triggered {
                                body: Body::Effect(card_model::Mode {
                                    effect: Effect::Extort,
                                    ..
                                }),
                                ..
                            }
                        )
                    }) =>
                    {
                        (
                            ChoiceKind::PayUnlessCost,
                            vec![
                                OptionDesc::PayCost {
                                    cost: display_cost(),
                                },
                                OptionDesc::Decline,
                            ],
                        )
                    }
                    // D-536. Show the computed price before
                    // a decision to pay that much life to draw.
                    None if cost.exile_self
                        || matches!(&*paid, Effect::CounterIt { .. })
                            && (cost.life > 0 || cost.discard.is_some())
                        || cost.waterbend
                        || (cost.mana.as_ref().is_some_and(|m| m.has_x())
                            && matches!(
                                &*paid,
                                Effect::ReturnToBattlefield {
                                    what: ObjRef::Target(_)
                                }
                            ))
                        || (cost.mana.as_ref().is_some_and(|m| m.has_x())
                            && matches!(
                                &*unpaid,
                                Effect::PutInto {
                                    what: ObjRef::Noted,
                                    to: CardDest::Graveyard,
                                    ..
                                } | Effect::CombatLasting { .. }
                            ))
                        || cost.blight.is_some()
                        || cost.discard_hand
                        || cost.sacrifice.is_some()
                            && matches!(&*unpaid, Effect::Draw { .. } | Effect::SacrificeThis)
                        || cost.energy > 0
                            && (matches!(&*unpaid, Effect::SacrificeIt { .. })
                                || paid.takes_target_control()
                                || matches!(
                                    &*paid,
                                    Effect::ReturnToBattlefield { .. }
                                        | Effect::DelayedTrigger {
                                            window: card_model::DelayWindow::Reflexive,
                                            objects: Some(ObjRef::Target(0)),
                                            ..
                                        }
                                ))
                        || cost.life > 0
                            && self
                                .ability
                                .is_some_and(|a| st.catalog.ability(a).once_life_token())
                        || cost.life == self.x
                            && matches!(
                                &*paid,
                                Effect::Draw {
                                    who: card_model::PlayerRef::You,
                                    amount: card_model::Amount::X
                                }
                            )
                            && *cost
                                == (card_model::Cost {
                                    life: self.x,
                                    ..Default::default()
                                }) =>
                    {
                        (
                            ChoiceKind::PayUnlessCost,
                            vec![
                                OptionDesc::PayCost {
                                    cost: display_cost(),
                                },
                                OptionDesc::Decline,
                            ],
                        )
                    }
                    None => (
                        ChoiceKind::PayUnlessCost,
                        vec![OptionDesc::Accept, OptionDesc::Decline],
                    ),
                };
                self.work.push(Work::Pay {
                    k,
                    player,
                    cost,
                    paid,
                    unpaid,
                });
                return Break(Pause::AskOne(player, kind, options));
            }
            None => {
                // Couldn't pay (or has left the game): not paid.
                st.emit(Event::UnlessPaid {
                    player,
                    object: self.object.expect("started"),
                    paid: false,
                });
                self.work.push(Work::Eval { k, effect: unpaid })
            }
            Some(inp) => {
                let accepted = matches!(
                    inp.picked_one(),
                    Some(OptionDesc::Accept | OptionDesc::PayCost { .. })
                );
                if let ChoiceKind::PayToSave { at_stake } = inp.decision.kind {
                    st.emit(Event::PaidToSave {
                        player,
                        at_stake,
                        paid: accepted,
                    });
                } else {
                    st.emit(Event::UnlessPaid {
                        player,
                        object: self.object.expect("started"),
                        paid: accepted,
                    });
                }
                if accepted {
                    if let Some(ability) = self.ability
                        && st.catalog.ability(ability).once_life_token()
                    {
                        execute(
                            st,
                            GameAction::NoteActionTaken {
                                source: self.source,
                                ability,
                                player: self.controller,
                            },
                        );
                    }
                    // The payment runs first (mana abilities, choices); this
                    // resolution carries on with `paid` after it.
                    let source = self.payment_source(st, &cost);
                    let x = if cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x) {
                        self.x
                    } else {
                        0
                    };
                    let mut payment =
                        crate::frames::cast::CastFrame::payment(player, source, *cost, self.object);
                    payment.x = x;
                    // CR 701.9. Paying with an empty hand has
                    // no event batch. Otherwise Apply fills this
                    // scoped result after all replacements.
                    if matches!(
                        *paid,
                        Effect::Draw {
                            amount: Amount::Outcome(card_model::Outcome::HandDiscards),
                            ..
                        }
                    ) {
                        self.work.push(Work::Outcome(0));
                    }
                    // D-2115. “If that player does, they may copy”
                    // keeps the payer, not the target's potentially
                    // different controller after activating mana abilities.
                    match *paid {
                        Effect::PlayerMay {
                            who: who @ PlayerRef::TargetOrController(_),
                            effect,
                        } if matches!(effect.as_ref(),Effect::CopySpell{copier:Some(r),what:ObjRef::This,..} if *r == who)
                            && self.player(st, k, who) == Some(player) =>
                        {
                            self.work.push(Work::PlayerMay { k, player, effect })
                        }
                        _ => self.work.push(Work::Eval { k, effect: paid }),
                    }
                    return Break(Pause::push(Frame::cast(payment)));
                }
                self.work.push(Work::Eval { k, effect: unpaid });
            }
        }
        Continue(())
    }

    pub(super) fn resume_tap_for_x(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        what: Vec<Selector>,
        paid: Box<Effect>,
    ) -> Progress {
        // CR 107.3f, 118.12, 302.6. Choose the set on
        // resolution. Zero is legal. This is not a {T}
        // activation, so control duration doesn't matter.
        let objects = if let Some(inp) = input.take() {
            inp.picked()
                .into_iter()
                .map(|o| match o {
                    OptionDesc::Card { card } => *card,
                    _ => unreachable!(),
                })
                .collect::<Vec<_>>()
        } else {
            let choice = card_model::CostChoice { count: 1, what };
            let p = self.controller;
            let candidates = crate::frames::cast::tap_candidates(st, p, &choice, self.source, None);
            if !candidates.is_empty() {
                self.work.push(Work::TapForX {
                    k,
                    what: choice.what,
                    paid,
                });
                return Break(Pause::Ask(
                    p,
                    ChoiceKind::TapForCost,
                    Primitive::PickN {
                        min: 0,
                        max: candidates.len(),
                    },
                    candidates
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .collect(),
                ));
            }
            Vec::new()
        };
        self.x = objects.len() as u32;
        if !objects.is_empty() {
            execute(
                st,
                GameAction::TapTogether {
                    objects,
                    cause: crate::events::TapCause::Cost,
                },
            );
        }
        self.work.push(Work::Eval { k, effect: paid });
        Continue(())
    }
}
