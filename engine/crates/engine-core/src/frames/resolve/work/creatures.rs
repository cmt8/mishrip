//! CR 608.2d. Choices based on characteristics of permanents or cards.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_dragon_for_color(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        index: u8,
        mut chosen: Vec<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        let kind = card_model::CounterKind::PlusOne;
        if let Some(&color) = card_model::Color::ALL.get(usize::from(index)) {
            let mut pool: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.controller == player
                        && c.colors.contains(&color)
                        && c.has_subtype("Dragon")
                        && crate::layers::can_put_counters(st, id, kind)
                })
                .collect();
            match pool.as_slice() {
                [] => {}
                [id] => chosen.push(*id),
                _ => {
                    let Some(inp) = input.take() else {
                        // Prefer distinct matches without disallowing repeats.
                        pool.sort_by_key(|&id| (chosen.contains(&id), chars(st, id).colors.len()));
                        self.work.push(Work::DragonForColor { index, chosen });
                        return Break(Pause::AskOne(
                            player,
                            ChoiceKind::DragonForColor { color },
                            pool.into_iter()
                                .map(|card| OptionDesc::Card { card })
                                .collect(),
                        ));
                    };
                    let Some(&OptionDesc::Card { card }) = inp.picked_one() else {
                        unreachable!("Dragon")
                    };
                    chosen.push(card);
                }
            }
            self.work.push(Work::DragonForColor {
                index: index + 1,
                chosen,
            });
        } else if !chosen.is_empty() {
            // One simultaneous placement. A single Dragon chosen
            // repeatedly gets one event with the combined count.
            let mut before = Vec::new();
            let mut puts = Vec::new();
            for (i, &object) in chosen.iter().enumerate() {
                if chosen[..i].contains(&object) {
                    continue;
                }
                before.push((object, st.object(object).counters_of(kind)));
                puts.push(Proposed::PutCounters {
                    object,
                    kind,
                    count: chosen.iter().filter(|&&id| id == object).count() as u32,
                    from_effect: true,
                    by: Some(player),
                });
            }
            if before.len() == card_model::Color::ALL.len() {
                self.work.push(Work::CheckDragonCounters(before));
            }
            let apply = self.apply(st, puts);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    /// CR 118.11–12, 400.7, 608.2d. A dealer can change
    /// controllers and still be one of the remembered objects.
    pub(super) fn resume_return_one_dealer(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        paid: Box<Effect>,
    ) -> Progress {
        let Some(inp) = input.take() else {
            let options: Vec<_> = self
                .findable_noted(st)
                .into_iter()
                .filter(|&id| st.object(id).zone == Zone::Battlefield)
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return Continue(());
            }
            self.work.push(Work::ReturnOneDealer { k, paid });
            return Break(Pause::Ask(
                self.controller,
                ChoiceKind::ReturnToHand,
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        };
        if let Some(&OptionDesc::Card { card }) = inp.picked_one() {
            // Even an owner choosing the command zone has paid the cost.
            self.work.push(Work::Eval { k, effect: paid });
            let apply = self.apply(
                st,
                vec![Proposed::moving(card, Zone::Hand, MoveCause::Rule)],
            );
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_sacrifice_dealer_for_kin(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        last: Option<Box<Characteristics>>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        if let Some(last) = last {
            let (mut rest, found) = Self::reveal_until(st, player, 1, |st, id| {
                let c = chars(st, id);
                c.is(CardType::Creature) && c.shares_creature_type(&last)
            });
            rest.retain(|id| !found.contains(id));
            if !rest.is_empty() {
                self.work.push(Work::Place {
                    player,
                    by: player,
                    cards: rest,
                    to: CardDest::LibraryBottom,
                    random: true,
                    ordered: false,
                });
            }
            if !found.is_empty() {
                self.work.push(Work::Place {
                    player,
                    by: player,
                    cards: found,
                    to: CardDest::Battlefield { tapped: false },
                    random: false,
                    ordered: false,
                });
            }
            return Continue(());
        }
        let Some(inp) = input.take() else {
            let options: Vec<_> = self
                .findable_noted(st)
                .into_iter()
                .filter(|&id| {
                    st.object(id).zone == Zone::Battlefield
                        && chars(st, id).controller == player
                        && crate::layers::can_sacrifice(st, id)
                        && !self.prohibited_move(st, id, false)
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return Continue(());
            }
            self.work.push(Work::SacrificeDealerForKin(None));
            return Break(Pause::Ask(
                player,
                ChoiceKind::Sacrifice,
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        };
        if let Some(&OptionDesc::Card { card }) = inp.picked_one() {
            self.work
                .push(Work::SacrificeDealerForKin(Some(Box::new(chars(st, card)))));
            let apply = self.apply(
                st,
                vec![Proposed::moving(
                    card,
                    Zone::Graveyard,
                    MoveCause::Sacrifice,
                )],
            );
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_behold_for_token(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        offer: Work,
        k: usize,
        kind: card_model::CreatureType,
    ) -> Progress {
        let player = self.controller;
        if let Some(inp) = input.take() {
            if let Some(&OptionDesc::Card { card }) = inp.picked_one() {
                if st.object(card).zone == Zone::Hand {
                    st.emit(Event::Revealed {
                        player,
                        cards: vec![card],
                    });
                }
                let paid = match offer {
                    Work::BeholdForToken { token, .. } => Effect::CreateToken {
                        token,
                        count: Amount::Fixed(1),
                        who: PlayerRef::You,
                    },
                    Work::BeholdUntapFound { .. } => Effect::Untap {
                        what: ObjRef::Noted,
                    },
                    _ => unreachable!(),
                };
                self.queue_effect(k, paid);
            }
        } else {
            // Hand contents never determine whether the controller
            // receives a private prompt. Prefer a public choice.
            let mut cards =
                crate::frames::cast::behold_candidates(st, player, ObjectId::NO_SOURCE, kind);
            cards.sort_by_key(|&id| st.object(id).zone == Zone::Hand);
            let mut options: Vec<_> = cards
                .into_iter()
                .map(|card| OptionDesc::Card { card })
                .collect();
            options.push(OptionDesc::Decline);
            self.work.push(offer);
            return Break(Pause::AskOne(player, ChoiceKind::Behold(kind), options));
        }
        Continue(())
    }

    pub(super) fn resume_choose_excluded_creature(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        power: i32,
        toughness: i32,
    ) -> Progress {
        use crate::objects::{LinkedChoice, LinkedValue};
        let chosen = if let Some(answer) = input.take() {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!("validated choice")
            };
            Some(*card)
        } else {
            let controller = self.controller;
            let options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.is(CardType::Creature) && c.controller != controller
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if !options.is_empty() {
                self.work.push(Work::ChooseExcludedCreature {
                    k,
                    power,
                    toughness,
                });
                return Break(Pause::AskOne(
                    controller,
                    ChoiceKind::ChooseExcludedCreature,
                    options,
                ));
            }
            None
        };
        if let (Some(object), Some(ability)) = (chosen, self.ability) {
            execute(
                st,
                GameAction::ChooseLinked {
                    source: self.source,
                    player: self.controller,
                    choice: LinkedChoice {
                        ability,
                        value: LinkedValue::Permanent(object),
                    },
                },
            );
        }
        // CR 101.3, 611.2c. Even when no choice was
        // possible, the remaining creatures are affected.
        let affected = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                id != self.source && Some(id) != chosen && chars(st, id).is(CardType::Creature)
            })
            .collect();
        self.add_continuous(
            st,
            k,
            affected,
            vec![ContinuousEffect::ModifyPT(power, toughness)],
            true,
            None,
        );
        Continue(())
    }

    pub(super) fn resume_may_return_sharing_permanent_type(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            if let Some(id) = picked_cards(&inp).first().copied() {
                self.queue_moves(vec![move_to(id, CardDest::Hand)]);
            }
            return Continue(());
        }
        let Some(entrant) = self.subject_chars(st) else {
            return Continue(());
        };
        let player = self.controller;
        let options: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                if self.subject == Some(id) {
                    return false;
                }
                let c = chars(st, id);
                c.controller == player
                    && card_model::KeepByType::PERMANENT_TYPES
                        .into_iter()
                        .any(|ty| entrant.is(ty) && c.is(ty))
            })
            .map(|card| OptionDesc::Card { card })
            .collect();
        if !options.is_empty() {
            self.work.push(Work::MayReturnSharingPermanentType);
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCards,
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_choose_highest_life(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        rule: u16,
    ) -> Progress {
        let Some(Target::Object(card)) = self.target_at(st, k, 0) else {
            return Continue(());
        };
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let chosen = if let Some(inp) = input.take() {
            let Some(OptionDesc::Player { player }) = inp.picked_one() else {
                unreachable!()
            };
            *player
        } else {
            let live = st.players.iter().filter(|p| !p.has_lost);
            let Some(top) = live.clone().map(|p| p.life).max() else {
                return Continue(());
            };
            let tied: Vec<_> = live.filter(|p| p.life == top).map(|p| p.id).collect();
            match tied.as_slice() {
                [one] => *one,
                _ => {
                    self.work.push(Work::ChooseHighestLife { k, rule });
                    return Break(Pause::AskOne(
                        p,
                        ChoiceKind::ChoosePlayer,
                        tied.into_iter()
                            .map(|player| OptionDesc::Player { player })
                            .collect(),
                    ));
                }
            }
        };
        execute(
            st,
            GameAction::AddLasting {
                fixed_count: None,
                source: self.source,
                controller: p,
                affected_player: Some(chosen),
                spell_name: None,
                abilities: alloc::vec![card_model::AbilityId::granted(self.card, rule)],
                about: Some(card),
                objects: Vec::new(),
                while_source: false,
                while_counter: None,
                until_end_of_turn: true,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
                until_end_of_combat: false,
                while_controlled: false,
            },
        );
        Continue(())
    }

    pub(super) fn resume_choose_ring_bearer(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let bearer = if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                unreachable!()
            };
            Some(*card)
        } else {
            let choices: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|id| {
                    let c = chars(st, *id);
                    c.controller == player && c.is(CardType::Creature)
                })
                .collect();
            match choices.as_slice() {
                [] => None,
                [id] => Some(*id),
                _ => {
                    self.work.push(Work::ChooseRingBearer);
                    return Break(Pause::AskOne(
                        player,
                        ChoiceKind::ChooseRingBearer,
                        choices
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    ));
                }
            }
        };
        execute(st, GameAction::Tempt { player, bearer });
        Continue(())
    }
}
