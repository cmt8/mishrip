//! CR 121. Identify drawn cards, payment conditions and the players to draw.

use super::*;

/// Shared resolution for distinct serialized redraw instructions.
pub(super) enum Redraw {
    Fixed {
        draws: u32,
        life: Option<u32>,
        exclude: Option<PlayerId>,
        restriction: Option<u16>,
        damage: Option<u32>,
    },
    Commander,
}

impl ResolveFrame {
    /// CR 121.6c. Only an actual, unreplaced draw reaches this
    /// continuation. Both users have one unambiguous printed mode.
    pub(super) fn finish_revealed_draw(&mut self, st: &mut GameState, amount: u32) -> Progress {
        if amount == 0 {
            return Continue(());
        }
        if let Some(AbilityDef::Activated {
            body:
                Body::Effect(card_model::Mode {
                    effect: Effect::RevealDrawRemoveCounters(kind),
                    ..
                }),
            ..
        }) = self.ability.map(|id| st.catalog.ability(id))
        {
            self.queue_effect(
                0,
                Effect::RemoveCounters {
                    from: card_model::CounterSubject::Object(ObjRef::This),
                    kind: Some(*kind),
                    count: Some(Amount::Fixed(amount)),
                    up_to: false,
                },
            );
            return Continue(());
        }
        // The original attacker can be gone. That does not prevent
        // life loss by the triggered ability's controller.
        let affected = self.obj(st, 0, ObjRef::Triggering).into_iter().collect();
        let bonus = i32::try_from(amount).unwrap_or(i32::MAX);
        self.add_continuous(
            st,
            0,
            affected,
            vec![ContinuousEffect::ModifyPT(bonus, bonus)],
            true,
            None,
        );
        let loss = self.apply(
            st,
            vec![Proposed::LoseLife {
                player: self.controller,
                amount,
            }],
        );
        Break(Pause::push(loss))
    }

    /// CR 701.9. Gather the entire batch before moving any hand.
    /// The caller controls the draw count after replacements apply.
    pub(super) fn discard_participating_hands(
        st: &GameState,
        players: &[PlayerId],
    ) -> Vec<Proposed> {
        players
            .iter()
            .copied()
            .filter(|&p| st.in_game(p))
            .flat_map(|p| st.zones.hands[p.index()].iter().copied())
            .map(|card| {
                Proposed::moving(
                    card,
                    Zone::Graveyard,
                    MoveCause::EffectDiscard { revealed: false },
                )
            })
            .collect()
    }

    /// CR 121.2c. All amounts are known before any draw can be replaced.
    pub(super) fn draw_for_participants(
        &mut self,
        st: &mut GameState,
        players: Vec<PlayerId>,
        amount: &Amount,
    ) -> Progress {
        let events: Vec<_> = players
            .into_iter()
            .filter(|&p| st.in_game(p))
            .filter_map(|player| {
                let count = crate::layers::count_amount(st, amount, self.source, player);
                Proposed::draws(player, count)
            })
            .collect();
        if events.is_empty() {
            Continue(())
        } else {
            Break(Pause::push(self.apply(st, events)))
        }
    }

    /// CR 101.4a–b. Later players know who opted in. The cards
    /// themselves stay hidden in the original hands until all choose.
    pub(super) fn offer_discard_for_draw(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        mut next: usize,
        mut chosen: Vec<ObjectId>,
        effect: Box<Effect>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let picked = inp.picked_one();
            if let Some(OptionDesc::Card { card }) = picked {
                chosen.push(*card);
            }
            st.emit(Event::MayChosen {
                player: inp.decision.player,
                object: self.object.expect("resolving"),
                yes: picked.is_some(),
            });
        }
        let order = st.apnap_order();
        while let Some(&player) = order.get(next) {
            next += 1;
            let hand = &st.zones.hands[player.index()];
            if hand.is_empty() {
                continue;
            }
            let options = hand.iter().map(|&card| OptionDesc::Card { card }).collect();
            self.work.push(Work::OfferDiscardForDraw {
                k,
                next,
                chosen,
                effect,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::Discard,
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        }
        if chosen.is_empty() {
            return Continue(());
        }
        let moves = chosen
            .into_iter()
            .map(|card| {
                Proposed::moving(
                    card,
                    Zone::Graveyard,
                    MoveCause::EffectDiscard { revealed: false },
                )
            })
            .collect();
        self.work.push(Work::DrawForDiscarders {
            k,
            effect,
            discarded: Vec::new(),
        });
        Break(Pause::push(self.apply(st, moves)))
    }

    pub(super) fn draw_for_discarders(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Effect,
        discarded: Vec<(PlayerId, ObjectId, bool)>,
    ) -> Progress {
        let Effect::EachMayDiscardToDraw {
            kind,
            on_match,
            on_other,
        } = effect
        else {
            unreachable!()
        };
        // CR 701.9c. Classify each card before the draws can move it
        // again. An undefined card satisfies neither branch.
        let mut matched = false;
        let mut other = false;
        for &(_, card, revealed) in &discarded {
            let Some(o) = st.objects.get(&card) else {
                continue;
            };
            if !revealed && matches!(o.zone, Zone::Hand | Zone::Library) {
                continue;
            }
            if crate::layers::chars(st, card).is(kind) {
                matched = true;
            } else {
                other = true;
            }
        }
        // LIFO. Evaluate each instruction only when it is reached,
        // including any permanents created by the preceding one.
        if other {
            self.queue_effect(k, *on_other);
        }
        if matched {
            self.queue_effect(k, *on_match);
        }
        let players = st
            .apnap_order()
            .into_iter()
            .filter(|p| discarded.iter().any(|(player, _, _)| player == p))
            .collect();
        self.draw_for_participants(st, players, &Amount::Fixed(1))
    }

    pub(super) fn resume_offer_redraw(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut players: Vec<PlayerId>,
        mut next: usize,
        offer: Redraw,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let player = inp.decision.player;
            let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            st.emit(Event::MayChosen {
                player,
                object: self.object.expect("resolving"),
                yes,
            });
            if yes {
                players.push(player);
            }
        }
        // CR 101.4, 121.2b. No hand changes until all
        // eligible players have made their public choice.
        let order = st.apnap_order();
        while let Some(&player) = order.get(next) {
            next += 1;
            let count = match offer {
                Redraw::Fixed {
                    exclude: Some(p), ..
                } if p == player => continue,
                Redraw::Fixed { draws, .. } => draws,
                Redraw::Commander => crate::layers::count_amount(
                    st,
                    &Amount::GreatestCommanderInPlayOrCommand,
                    self.source,
                    player,
                ),
            };
            if count > crate::players::draw_allowance(st, player) {
                continue;
            }
            self.work.push(match offer {
                Redraw::Fixed {
                    draws,
                    life,
                    exclude,
                    restriction,
                    damage,
                } => Work::OfferRedraw {
                    players,
                    next,
                    draws,
                    life,
                    exclude,
                    restriction,
                    damage,
                },
                Redraw::Commander => Work::OfferCommanderRedraw { players, next },
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::MayAbility,
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        if !players.is_empty() {
            let Redraw::Fixed {
                draws,
                life,
                exclude,
                restriction,
                damage,
            } = offer
            else {
                // CR 608.2h. Recompute the commander's value at the draw
                // instruction, including any changes during the discard.
                let moves = Self::discard_participating_hands(st, &players);
                self.work.push(Work::DrawByCommanderValue { players });
                if !moves.is_empty() {
                    return Break(Pause::push(self.apply(st, moves)));
                }
                return Continue(());
            };
            if let Some(amount) = life {
                let before = order
                    .into_iter()
                    .map(|p| (p, st.player(p).drawn_this_turn))
                    .collect();
                self.work.push(Work::RewardDrawers { before, amount });
            }
            // CR 118.12. "Who does" refers to the
            // decision, independent of draw replacements.
            if let Some(rule) = restriction {
                let opponents = players
                    .iter()
                    .copied()
                    .filter(|p| *p != self.controller)
                    .collect();
                self.work.push(Work::PerPlayerRule {
                    players: opponents,
                    rule,
                    during_their_next_turn: true,
                });
            }
            if let Some(amount) = damage {
                // An empty or replaced discard still counts.
                self.work.push(Work::DamageParticipants {
                    players: players.clone(),
                    amount,
                });
            }
            if life.is_some() || exclude.is_some() || restriction.is_some() {
                self.work.push(Work::DrawForParticipants { players, draws });
            } else {
                self.work
                    .push(Work::DiscardParticipatingHands { players, draws });
            }
        }
        Continue(())
    }

    pub(super) fn resume_choose_drawn(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        count: u8,
        life: u32,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let cards: Vec<_> = if let Some(inp) = input.take() {
            inp.picked()
                .into_iter()
                .map(|o| match o {
                    OptionDesc::Card { card } => *card,
                    _ => unreachable!(),
                })
                .collect()
        } else {
            let eligible: Vec<_> = st.zones.hands[p.index()]
                .iter()
                .copied()
                .filter(|&id| {
                    let arrival = &st.object(id).arrived;
                    arrival.drawn && arrival.turn == st.turn.turn_number
                })
                .collect();
            let n = usize::from(count);
            if eligible.len() > n {
                let options = eligible
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                self.work.push(Work::ChooseDrawn { count, life });
                return Break(Pause::Ask(
                    p,
                    ChoiceKind::ChooseCards,
                    Primitive::PickN { min: n, max: n },
                    options,
                ));
            }
            eligible
        };
        if cards.len() > 1 {
            let options = cards
                .into_iter()
                .map(|card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::OrderDrawn { life });
            return Break(Pause::Ask(
                p,
                ChoiceKind::OrderDrawn,
                Primitive::Order,
                options,
            ));
        }
        if let [card] = cards.as_slice() {
            self.work.push(Work::PayForDrawn { card: *card, life });
        }
        Continue(())
    }

    pub(super) fn resume_pay_for_drawn(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        card: ObjectId,
        life: u32,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) || !st.zones.hands[player.index()].contains(&card) {
            return Continue(());
        }
        let cost = card_model::Cost {
            life,
            ..Default::default()
        };
        if input.is_none() && crate::players::can_pay_life(st, player, life) {
            self.work.push(Work::PayForDrawn { card, life });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::PayForDrawn,
                vec![
                    OptionDesc::Card { card },
                    OptionDesc::PayCost {
                        cost: Box::new(cost),
                    },
                ],
            ));
        }
        let paid = input
            .take()
            .is_some_and(|inp| matches!(inp.picked_one(), Some(OptionDesc::PayCost { .. })));
        // The payment is public. The private card id is never part of it.
        st.emit(Event::UnlessPaid {
            player,
            object: self.object.expect("started"),
            paid,
        });
        if paid {
            let source = self.payment_source(st, &cost);
            let payment =
                crate::frames::cast::CastFrame::payment(player, source, cost, self.object);
            return Break(Pause::push(Frame::cast(payment)));
        }
        self.work.push(Work::Place {
            player,
            by: player,
            cards: vec![card],
            to: CardDest::LibraryTop,
            random: false,
            ordered: true,
        });
        Continue(())
    }

    pub(super) fn resume_repeat_land_draw(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        tapped: bool,
        draws: u8,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        if let Some(inp) = input.take() {
            // CR 118.12. The player committed to the cost
            // even when the move or draw is replaced.
            let Some(&card) = picked_cards(&inp).first() else {
                return Continue(());
            };
            self.work.push(Work::RepeatLandDraw { k, tapped, draws });
            self.queue_effect(
                k,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(u32::from(draws)),
                },
            );
            self.queue_moves(vec![move_to(card, CardDest::Battlefield { tapped })]);
            return Continue(());
        }
        // CR 402.3, 608.2d. Inspect the hand anew. Ask
        // even if this private choice has no candidates.
        let options: Vec<_> = st.zones.hands[player.index()]
            .iter()
            .copied()
            .filter(|&id| chars(st, id).is(CardType::Land))
            .map(|card| OptionDesc::Card { card })
            .collect();
        let max = usize::from(!options.is_empty());
        self.work.push(Work::RepeatLandDraw { k, tapped, draws });
        Break(Pause::Ask(
            player,
            ChoiceKind::ChooseCards,
            Primitive::PickN { min: 0, max },
            options,
        ))
    }

    pub(super) fn resume_count_drawing_opponents(
        &mut self,
        st: &mut GameState,
        before: Vec<(PlayerId, u32)>,
        per_card: bool,
        counters: Option<(usize, card_model::CounterKind)>,
    ) -> Progress {
        // CR 121.2, 614.6. A draw replaced by several draws
        // counts its player once, but every card drawn.
        let n = before
            .into_iter()
            .map(|(p, old)| {
                let n = st.player(p).drawn_this_turn.saturating_sub(old);
                if per_card { n } else { n.min(1) }
            })
            .fold(0u32, u32::saturating_add);
        if let Some((k, kind)) = counters {
            // CR 608.2c. Two separate counter placement events.
            for count in [n, 1] {
                if count > 0 {
                    self.queue_effect(
                        k,
                        Effect::PutCounters {
                            what: ObjRef::This,
                            kind,
                            count: Amount::Fixed(count),
                        },
                    );
                }
            }
            return Continue(());
        }
        let player = self.controller;
        if n > 0 && st.in_game(player) {
            let events = Proposed::draws(player, n).into_iter().collect();
            let apply = self.apply(st, events);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_draw_for_room(
        &mut self,
        st: &mut GameState,
        left: u8,
        mut cards: Vec<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        if left > 0 {
            self.work.push(Work::DrawForRoom {
                left: left - 1,
                cards,
            });
            let mut draw = ApplyFrame::new(st, vec![Proposed::Draw { player }]);
            draw.draw_for_room = true;
            return Break(Pause::push(Frame::Apply(draw)));
        }
        cards.retain(|id| {
            st.objects
                .get(id)
                .is_some_and(|o| o.owner == player && o.zone == Zone::Hand)
        });
        if !cards.is_empty() {
            st.emit(Event::Revealed {
                player,
                cards: cards.clone(),
            });
            self.work.push(Work::PlayNow {
                caster: None,
                any_type: false,
                private_hand: false,
                shared_limit: None,
                cards,
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                left: Some(1),
                faces: true,
            });
        }
        Continue(())
    }
}
