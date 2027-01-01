//! CR 608.2d. Choose and update permanent status, pairs and combinations.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum MeldMode {
    Ordinary(card_model::CardType),
    Attacking,
}

impl MeldMode {
    fn work(self, pair: card_model::MeldPair, other: Option<ObjectId>) -> Work {
        match (self, other) {
            (Self::Attacking, _) => Work::MeldAttacking { pair, other },
            (Self::Ordinary(kind), None) => Work::Meld {
                primary: pair.primary,
                partner: pair.partner,
                result: pair.result,
                kind,
            },
            (Self::Ordinary(_), Some(other)) => Work::JoinMeld {
                primary: pair.primary,
                partner: pair.partner,
                result: pair.result,
                other,
            },
        }
    }
}

impl ResolveFrame {
    pub(super) fn resume_transform(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        options: Vec<ObjectId>,
        any_number: bool,
    ) -> Progress {
        let Some(answer) = input.take() else {
            let cards = options
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            let kind = ChoiceKind::TransformChoice;
            if any_number {
                let max = options.len();
                self.work.push(Work::TransformAny { options });
                return Break(Pause::Ask(
                    self.controller,
                    kind,
                    Primitive::PickN { min: 0, max },
                    cards,
                ));
            }
            self.work.push(Work::TransformChoice { options });
            return Break(Pause::AskOne(self.controller, kind, cards));
        };
        let crate::Response::Pick(mut indices) = answer.response else {
            unreachable!("validated transform choice")
        };
        // CR 701.27a. A Pick is a set. Keep the order offered, so
        // response order cannot affect timestamps or trigger order.
        if !indices.is_empty() {
            indices.sort_unstable();
            let chosen = indices.into_iter().map(|i| options[i]).collect();
            execute(st, GameAction::TransformTogether(chosen));
            if st.transforming.is_some() {
                return Break(Pause::PushAll(Vec::new()));
            }
        }
        Continue(())
    }

    pub(super) fn resume_explore(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut remaining: Vec<ActingPermanent>,
        times: u32,
        replaced: bool,
    ) -> Progress {
        // CR 701.44d: choose just one now. The next choice
        // can take account of the result of this one.
        for explorer in &mut remaining {
            explorer.update(st);
        }
        let Some(player) = st
            .apnap_order()
            .into_iter()
            .find(|&p| remaining.iter().any(|e| e.last.controller == p))
        else {
            return Continue(());
        };
        let next = if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                unreachable!("validated explorer choice")
            };
            *card
        } else {
            let options: Vec<_> = remaining
                .iter()
                .filter(|e| e.last.controller == player)
                .map(|e| OptionDesc::Card { card: e.object })
                .collect();
            if let [OptionDesc::Card { card }] = options.as_slice() {
                *card
            } else {
                self.work.push(Work::Explore {
                    remaining,
                    times,
                    replaced,
                });
                return Break(Pause::AskOne(player, ChoiceKind::ExploreOrder, options));
            }
        };
        let index = remaining.iter().position(|e| e.object == next).unwrap();
        let explorer = remaining.remove(index);
        if times > 1 {
            self.work.push(Work::Explore {
                remaining: vec![explorer.clone()],
                times: times - 1,
                replaced,
            });
        } else if !remaining.is_empty() {
            self.work.push(Work::Explore {
                remaining,
                times,
                replaced,
            });
        }
        // Resolve the replacement's sequence for this explorer
        // before the next original instruction or group choice.
        if !replaced && explorer.last.is(CardType::Creature) {
            let extra = crate::replacement::extra_explorations(st, player);
            if extra > 0 {
                self.work.push(Work::Explore {
                    remaining: vec![explorer.clone()],
                    times: extra,
                    replaced: true,
                });
            }
        }
        // CR 701.44a. Reveal before moving, even when the
        // permanent has left. No card isn't a land reveal.
        let revealed = top_cards(st, player, 1).first().map(|&card| {
            st.emit(Event::Revealed {
                player,
                cards: vec![card],
            });
            (card, chars(st, card).is(CardType::Land))
        });
        self.work.push(Work::Explored { explorer, revealed });
        if let Some((card, true)) = revealed {
            self.queue_moves(vec![move_to(card, CardDest::Hand)]);
        } else {
            if let Some((card, false)) = revealed {
                self.work.push(Work::ExploreGraveyard { player, card });
            }
            if st.still_there(next) {
                let apply = self.apply(
                    st,
                    vec![Proposed::PutCounters {
                        from_effect: true,
                        by: Some(player),
                        object: next,
                        kind: card_model::CounterKind::PlusOne,
                        count: 1,
                    }],
                );
                return Break(Pause::push(apply));
            }
        }
        Continue(())
    }

    pub(super) fn resume_soulbond(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let player = self.controller;
        let first = self.source;
        if let Some(inp) = input.take() {
            if let Some(OptionDesc::Card { card }) = inp.picked_one() {
                execute(
                    st,
                    GameAction::Pair {
                        player,
                        first,
                        second: *card,
                    },
                );
            }
            return Continue(());
        }
        if !st.can_pair(player, first) {
            return Continue(());
        }
        let Some(entrant) = self.subject else {
            return Continue(());
        };
        let mut options: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                id != first && (entrant == first || id == entrant) && st.can_pair(player, id)
            })
            .map(|card| OptionDesc::Card { card })
            .collect();
        if options.is_empty() {
            return Continue(());
        }
        options.push(OptionDesc::Decline);
        self.work.push(Work::Soulbond);
        Break(Pause::AskOne(
            player,
            ChoiceKind::PairCreature { source: first },
            options,
        ))
    }

    /// CR 702.26. The selected objects phase out together.
    pub(super) fn phase_subset(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        options: Vec<OptionDesc>,
        resume: Work,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let objects = picked_cards(&inp);
            if !objects.is_empty() {
                execute(st, GameAction::PhaseOut { objects });
            }
            return Continue(());
        }
        let player = self.controller;
        if options.is_empty() || !st.in_game(player) {
            return Continue(());
        }
        self.work.push(resume);
        Break(Pause::Ask(
            player,
            ChoiceKind::PhaseOut,
            Primitive::PickN {
                min: 0,
                max: options.len(),
            },
            options,
        ))
    }

    pub(super) fn resume_connive_order(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut remaining: Vec<ActingPermanent>,
    ) -> Progress {
        // CR 701.50c. Choose only the next object in APNAP
        // order. A controller may use information from each draw.
        for actor in &mut remaining {
            actor.update(st);
        }
        let Some(player) = st
            .apnap_order()
            .into_iter()
            .find(|&p| remaining.iter().any(|a| a.last.controller == p))
        else {
            return Continue(());
        };
        let next = if let Some(inp) = input.take() {
            let Some(OptionDesc::Conniver { creature, .. }) = inp.picked_one() else {
                unreachable!("validated conniver choice")
            };
            *creature
        } else {
            let options: Vec<_> = remaining
                .iter()
                .filter(|a| a.last.controller == player)
                .map(|a| OptionDesc::Conniver {
                    creature: a.object,
                    name: a.last.name.clone(),
                })
                .collect();
            if let [OptionDesc::Conniver { creature, .. }] = options.as_slice() {
                *creature
            } else {
                self.work.push(Work::ConniveOrder { remaining });
                return Break(Pause::AskOne(player, ChoiceKind::ConniveOrder, options));
            }
        };
        let index = remaining
            .iter()
            .position(|a| a.object == next)
            .expect("available conniver");
        let actor = remaining.remove(index);
        if !remaining.is_empty() {
            self.work.push(Work::ConniveOrder { remaining });
        }
        let draws = self.connive(st, actor, 1);
        let apply = self.apply(st, draws);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_combine_creatures(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        kind: card_model::CreatureType,
        groups: Vec<Vec<ObjectId>>,
        mut chosen: Vec<ObjectId>,
    ) -> Progress {
        let taking_model = chosen.len() == groups.len();
        let options = groups.get(chosen.len()).unwrap_or(&chosen);
        let pick = if let Some(answer) = input.take() {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!("validated creature choice")
            };
            *card
        } else if let [only] = options.as_slice() {
            *only
        } else {
            let player = self.controller;
            let cards = options
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::CombineCreatures {
                kind,
                groups,
                chosen,
            });
            return Break(Pause::AskOne(
                player,
                if taking_model {
                    ChoiceKind::ChooseCopyModel
                } else {
                    ChoiceKind::ChooseCards
                },
                cards,
            ));
        };
        if !taking_model {
            chosen.push(pick);
            self.work.push(Work::CombineCreatures {
                kind,
                groups,
                chosen,
            });
            return Continue(());
        }
        // CR 107.1b. Include negative power. Only narrow the
        // final totals to the engine's range for base values.
        let (mut power, mut toughness) = (0i64, 0i64);
        for id in chosen {
            let c = chars(st, id);
            power += i64::from(c.power.unwrap_or(0));
            toughness += i64::from(c.toughness.unwrap_or(0));
        }
        let stat = |n: i64| n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let values = crate::copy::token_values(st, pick).with(
            self.card,
            &[
                card_model::CopyExcept::SetPT {
                    power: stat(power),
                    toughness: stat(toughness),
                },
                card_model::CopyExcept::SetColors(Vec::new()),
                card_model::CopyExcept::CreatureOnly(kind),
            ],
        );
        let event = self.copies(values, 1, Vec::new(), (false, false), self.controller, None);
        let apply = self.apply(st, vec![event]);
        Break(Pause::push(apply))
    }

    pub(super) fn join_meld(
        &mut self,
        st: &mut GameState,
        pair: card_model::MeldPair,
        other: ObjectId,
        attacking: bool,
    ) -> Progress {
        let Some(mv) = crate::meld::join(st, self.controller, self.source, other, &pair, attacking)
        else {
            return Continue(());
        };
        let apply = self.apply(st, vec![mv]);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_meld(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        pair: card_model::MeldPair,
        mode: MeldMode,
    ) -> Progress {
        let player = self.controller;
        let kind = match mode {
            MeldMode::Ordinary(kind) => kind,
            MeldMode::Attacking => {
                if !crate::layers::combat_role(st, self.source).0 {
                    return Continue(());
                }
                card_model::CardType::Creature
            }
        };
        let mut cards = crate::meld::candidates(st, self.source, player, kind, &pair.partner);
        if matches!(mode, MeldMode::Attacking) {
            cards.retain(|&id| crate::layers::combat_role(st, id).0);
        }
        if cards.is_empty() {
            return Continue(());
        }
        let other = if cards.len() == 1 {
            cards[0]
        } else if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                unreachable!()
            };
            *card
        } else {
            self.work.push(mode.work(pair, None));
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ChooseCards,
                cards
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect(),
            ));
        };
        self.work.push(mode.work(pair, Some(other)));
        let moves = [self.source, other]
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::Rule))
            .collect();
        let apply = self.apply(st, moves);
        Break(Pause::push(apply))
    }
}
