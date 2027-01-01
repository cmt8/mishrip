//! CR 111, 707.2. Choose token characteristics, models and recipients.

use super::*;

pub(super) struct PopulateStep {
    pub(super) permanent: bool,
    pub(super) options: Vec<ObjectId>,
    pub(super) gains: Vec<card_model::Keyword>,
    pub(super) tapped: bool,
    pub(super) attacking: bool,
}

impl ResolveFrame {
    pub(super) fn resume_tokens_after_exile(
        &mut self,
        st: &GameState,
        k: usize,
        token: alloc::string::String,
    ) {
        // CR 107.1b, 608.2i. Negative powers contribute to the
        // signed sum. Only the finished result has a floor of zero.
        let totals = st
            .apnap_order()
            .into_iter()
            .map(|player| {
                let total = self
                    .noted
                    .iter()
                    .filter_map(|n| n.before.as_ref())
                    .filter(|c| c.controller == player)
                    .map(|c| i64::from(c.power.unwrap_or(0)))
                    .sum::<i64>()
                    .clamp(0, i64::from(u32::MAX)) as u32;
                (player, total)
            })
            .collect();
        self.noted.clear();
        self.work.push(Work::CountersByCreator {
            tokens_from: st.next_card_instance,
            totals,
        });
        self.queue_effect(
            k,
            Effect::CreateToken {
                who: PlayerRef::Each,
                token,
                count: Amount::Fixed(1),
            },
        );
    }

    pub(super) fn resume_counters_by_creator(
        &mut self,
        st: &mut GameState,
        tokens_from: u32,
        totals: Vec<(PlayerId, u32)>,
    ) -> Progress {
        // CR 111.2, 608.2e. A replacement may have multiplied the
        // tokens or changed who controls them as they enter.
        let puts: Vec<_> = Self::created_tokens(st, tokens_from)
            .into_iter()
            .filter_map(|object| {
                let creator = st.object(object).owner;
                let &(_, count) = totals.iter().find(|&&(p, _)| p == creator)?;
                (count > 0).then_some(Proposed::PutCounters {
                    object,
                    kind: card_model::CounterKind::PlusOne,
                    by: Some(creator),
                    from_effect: true,
                    count,
                })
            })
            .collect();
        if puts.is_empty() {
            return Continue(());
        }
        Break(Pause::push(self.apply(st, puts)))
    }

    /// CR 607.1d, 707.9a. Check the copy exceptions themselves,
    /// so unrelated tokens created by a replacement effect cannot
    /// inherit this link. Losing abilities does not erase the link.
    pub(super) fn link_death_copies(
        &self,
        st: &mut GameState,
        tokens_from: u32,
        cards: Vec<ObjectId>,
        ability: card_model::AbilityId,
    ) {
        let tokens: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let o = st.object(id);
                o.is_token
                    && o.card_instance.0 >= tokens_from
                    && o.copy
                        .as_ref()
                        .is_some_and(|v| v.added_abilities().any(|a| a == ability))
            })
            .collect();
        for card in cards {
            for &token in &tokens {
                execute(
                    st,
                    GameAction::LinkDeathCopy {
                        card,
                        token,
                        ability,
                    },
                );
            }
        }
    }

    pub(super) fn resume_offer_host_copy(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        host: ObjectId,
        cost: Box<card_model::Cost>,
        token: card_model::CardDefId,
    ) -> Progress {
        let p = self.controller;
        let Some(answer) = input.take() else {
            let options = vec![
                OptionDesc::PayCost { cost: cost.clone() },
                OptionDesc::Decline,
            ];
            self.work.push(Work::OfferHostCopy { host, cost, token });
            return Break(Pause::AskOne(p, ChoiceKind::PayUnlessCost, options));
        };
        let paid = matches!(answer.picked_one(), Some(OptionDesc::PayCost { .. }));
        st.emit(Event::UnlessPaid {
            player: p,
            object: self.object.expect("started"),
            paid,
        });
        if paid {
            let source = self.payment_source(st, &cost);
            let payment = crate::frames::cast::CastFrame::payment(p, source, *cost, self.object);
            self.work.push(Work::PaidHostCopy {
                host,
                original: Box::new(crate::copy::token_values(st, host)),
                token,
            });
            return Break(Pause::push(Frame::cast(payment)));
        }
        self.work.push(Work::FallbackToken {
            token,
            tokens_from: st.next_card_instance,
        });
        Continue(())
    }

    pub(super) fn resume_copy_one_entrant(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let mut entrants = self.entering_values(st);
        let values = if let Some(answer) = input.take() {
            let Some(OptionDesc::CopyCandidate { object, .. }) = answer.picked_one() else {
                unreachable!("validated entrant")
            };
            entrants
                .into_iter()
                .find(|(id, _)| id == object)
                .expect("chosen entrant")
                .1
        } else if entrants.len() == 1 {
            entrants.pop().expect("one entrant").1
        } else if entrants.is_empty() {
            return Continue(());
        } else {
            let player = self.controller;
            let choices = entrants
                .into_iter()
                .map(|(object, values)| {
                    let mut name = crate::copy::characteristics(&st.catalog, &values, player).name;
                    if name.is_empty() {
                        name = "Nameless permanent".into();
                    }
                    OptionDesc::CopyCandidate { object, name }
                })
                .collect();
            self.work.push(Work::CopyOneEntrant);
            return Break(Pause::AskOne(player, ChoiceKind::ChooseCopyModel, choices));
        };
        let event = self.copies(values, 1, Vec::new(), (false, false), self.controller, None);
        let apply = self.apply(st, vec![event]);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_choose_copy_model(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut options: Vec<ObjectId>,
        optional: bool,
        until_end_of_turn: bool,
    ) -> Progress {
        let model = if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                return Continue(());
            };
            *card
        } else if options.len() == 1 && !optional {
            options[0]
        } else {
            let player = self.controller;
            let cards = options
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::ChooseCopyModel {
                options,
                optional,
                until_end_of_turn,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCopyModel,
                Primitive::PickN {
                    min: usize::from(!optional),
                    max: 1,
                },
                cards,
            ));
        };
        options.retain(|id| *id != model);
        self.copy_group(
            st,
            crate::copy::values(st, model),
            options,
            until_end_of_turn,
        );
        Continue(())
    }

    /// CR 201.2a–b. Offer the objects themselves. Same-name tokens
    /// may have different copiable values. Only a choice rules out
    /// all remaining models sharing any current name with it.
    pub(super) fn resume_copy_different_names(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut options: Vec<ObjectId>,
        mut chosen: Vec<ObjectId>,
    ) -> Progress {
        if let Some(answer) = input.take() {
            if let Some(OptionDesc::Card { card }) = answer.picked_one() {
                let view = crate::layers::view(st);
                let model = &view[card];
                options.retain(|id| !view[id].shares_name(model));
                chosen.push(*card);
            } else {
                options.clear();
            }
        }
        if !options.is_empty() {
            let choices = options
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::CopyDifferentNames { options, chosen });
            return Break(Pause::Ask(
                self.controller,
                ChoiceKind::ChooseCards,
                Primitive::PickN { min: 0, max: 1 },
                choices,
            ));
        }
        if chosen.is_empty() {
            return Continue(());
        }
        // CR 707.2. Snapshot every model before any token enters.
        let events = chosen
            .into_iter()
            .map(|id| {
                self.copies(
                    crate::copy::token_values(st, id),
                    1,
                    Vec::new(),
                    (false, false),
                    self.controller,
                    None,
                )
            })
            .collect();
        Break(Pause::push(self.apply(st, events)))
    }

    pub(super) fn resume_populate(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        PopulateStep {
            permanent,
            options,
            gains,
            tapped,
            attacking,
        }: PopulateStep,
    ) -> Progress {
        let Some(answer) = input.take() else {
            let controller = self.controller;
            let choices = options
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::Populate {
                permanent,
                options,
                gains,
                tapped,
                attacking,
            });
            return Break(Pause::AskOne(
                controller,
                if permanent {
                    ChoiceKind::ChooseCards
                } else {
                    ChoiceKind::Populate
                },
                choices,
            ));
        };
        let Some(OptionDesc::Card { card }) = answer.picked_one() else {
            unreachable!("validated populate choice")
        };
        if !chars(st, *card).is_permanent_type() {
            return Continue(());
        }
        let values = crate::copy::token_values(st, *card);
        let event = self.copies(values, 1, gains, (tapped, attacking), self.controller, None);
        let apply = self.apply(st, vec![event]);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_endure(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        object: ObjectId,
        player: PlayerId,
        count: u32,
    ) -> Progress {
        let kind = card_model::CounterKind::PlusOne;
        let counters = if let Some(inp) = input.take() {
            let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            st.emit(Event::MayChosen {
                player,
                object: self.object.expect("started"),
                yes,
            });
            yes
        } else if st.still_there(object) && crate::layers::can_put_counters(st, object, kind) {
            self.work.push(Work::Endure {
                object,
                player,
                count,
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::Endure { object, count },
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        } else {
            false
        };
        let event = if counters {
            Proposed::PutCounters {
                from_effect: true,
                by: Some(player),
                object,
                kind,
                count,
            }
        } else {
            // CR 701.63a. Create one Spirit with the
            // specified size, even if the permanent left.
            let token = st
                .catalog
                .find(card_model::ENDURE_TOKEN)
                .expect("validated Spirit");
            let size = count.min(i32::MAX as u32) as i32;
            let mut event = Self::tokens(token, player, 1, false, false);
            if let Proposed::CreateTokens { token_pt, .. } = &mut event {
                *token_pt = Some((size, size));
            }
            event
        };
        let apply = self.apply(st, vec![event]);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_fabricate(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        count: u32,
    ) -> Progress {
        let controller = self.controller;
        if !st.in_game(controller) {
            return Continue(());
        }
        // CR 608.2d. A missing or phased-out source
        // can't receive counters. Changing controllers
        // leaves both choices available.
        let counters = if let Some(inp) = input.take() {
            let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            st.emit(Event::MayChosen {
                player: controller,
                object: self.object.expect("started"),
                yes,
            });
            yes
        } else if let Some(source) = self.obj(st, k, ObjRef::This)
            && crate::layers::can_put_counters(st, source, card_model::CounterKind::PlusOne)
        {
            self.work.push(Work::Fabricate { k, count });
            return Break(Pause::AskOne(
                controller,
                ChoiceKind::Fabricate { source, count },
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        } else {
            false
        };
        let count = Amount::Fixed(count);
        let effect = if counters {
            Effect::PutCounters {
                what: ObjRef::This,
                kind: card_model::CounterKind::PlusOne,
                count,
            }
        } else {
            Effect::CreateToken {
                who: PlayerRef::You,
                token: card_model::SERVO_TOKEN.into(),
                count,
            }
        };
        self.queue_effect(k, effect);
        Continue(())
    }

    pub(super) fn resume_myriad(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        if let Some(answer) = input.take() {
            let opponents: Vec<_> = answer
                .picked()
                .into_iter()
                .filter_map(|o| match *o {
                    OptionDesc::Player { player } if st.in_game(player) => Some(player),
                    _ => None,
                })
                .collect();
            if !opponents.is_empty()
                && let Some(values) = self.source_copy(st)
            {
                let count = opponents.len() as u32;
                let batch = self.copies(
                    values,
                    count,
                    Vec::new(),
                    (true, true),
                    self.controller,
                    Some(crate::replacement::PerOpponent {
                        opponents,
                        players_only: false,
                        assigned: vec![1],
                    }),
                );
                let apply = self.apply(st, vec![batch]);
                return Break(Pause::push(apply));
            }
            return Continue(());
        }
        let controller = self.controller;
        // CR 508.5. When the creature is no longer attacking,
        // use its last defending player from the attack event.
        let defender = st
            .combat
            .as_ref()
            .and_then(|c| c.defending_player(self.source))
            .or(self.facts.player);
        let options: Vec<_> = st
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != controller && Some(p.id) != defender)
            .map(|p| OptionDesc::Player { player: p.id })
            .collect();
        if defender.is_some() && !options.is_empty() && st.in_game(controller) {
            let max = options.len();
            self.work.push(Work::Myriad);
            return Break(Pause::Ask(
                controller,
                ChoiceKind::Myriad,
                Primitive::PickN { min: 0, max },
                options,
            ));
        }
        Continue(())
    }

    /// CR 701.47a, 701.71a. Check the actual battlefield after
    /// all entry replacements. This choice never targets.
    fn choose_counter_recipient(
        &mut self,
        input: &mut Option<Input>,
        available: Vec<ObjectId>,
        kind: ChoiceKind,
        again: Work,
    ) -> core::ops::ControlFlow<Pause, Option<ObjectId>> {
        let chosen = match input.take() {
            Some(inp) => match inp.picked_one() {
                Some(OptionDesc::Card { card }) => Some(*card),
                _ => unreachable!("validated permanent choice"),
            },
            None => match available.as_slice() {
                [] => None,
                [id] => Some(*id),
                _ => {
                    self.work.push(again);
                    let options = available
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .collect();
                    return Break(Pause::AskOne(self.controller, kind, options));
                }
            },
        };
        Continue(chosen)
    }

    fn put_chosen_counters(
        &mut self,
        st: &GameState,
        object: ObjectId,
        kind: card_model::CounterKind,
        count: u32,
    ) -> Progress {
        if count == 0 {
            return Continue(());
        }
        let apply = self.apply(
            st,
            vec![Proposed::PutCounters {
                from_effect: true,
                by: Some(self.controller),
                object,
                kind,
                count,
            }],
        );
        Break(Pause::push(apply))
    }

    pub(super) fn resume_empower_jace(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        count: u32,
    ) -> Progress {
        if !st.in_game(self.controller) {
            return Continue(());
        }
        let recipient = self.choose_counter_recipient(
            input,
            self.jace_tokens(st),
            ChoiceKind::EmpowerJace { count },
            Work::EmpowerJace { count },
        )?;
        match recipient {
            Some(id) => self.put_chosen_counters(st, id, card_model::CounterKind::LOYALTY, count),
            None => Continue(()),
        }
    }

    pub(super) fn resume_amass(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        subtype: card_model::CreatureType,
        count: u32,
        remember: bool,
    ) -> Progress {
        if !st.in_game(self.controller) {
            return Continue(());
        }
        // CR 701.47a, 704.4: the token, if one was made, is
        // available even at 0 toughness. There may now be two
        // (or none) because of a replacement effect.
        let army = self.choose_counter_recipient(
            input,
            self.armies(st),
            ChoiceKind::Amass { subtype, count },
            Work::Amass {
                k,
                subtype,
                count,
                remember,
            },
        )?;
        self.work.push(Work::AmassType {
            k,
            subtype,
            count,
            army,
        });
        let Some(object) = army else {
            return Continue(());
        };
        if remember {
            self.noted.push(NotedCard {
                object,
                at: Zone::Battlefield,
                findable: true,
                before: None,
                was_source: false,
            });
        }
        self.put_chosen_counters(st, object, card_model::CounterKind::PlusOne, count)
    }

    pub(super) fn resume_amass_type(
        &mut self,
        st: &mut GameState,
        k: usize,
        subtype: card_model::CreatureType,
        count: u32,
        army: Option<ObjectId>,
    ) {
        // The additional subtype lasts indefinitely. There is
        // no new effect if the creature already has that type.
        if let Some(object) = army
            && st
                .objects
                .get(&object)
                .is_some_and(|o| o.zone == Zone::Battlefield)
            && !chars(st, object).has_subtype(subtype.name())
        {
            self.add_continuous(
                st,
                k,
                vec![object],
                vec![ContinuousEffect::AddTypes {
                    card_types: Vec::new(),
                    subtypes: vec![subtype.name().into()],
                    land_types: Vec::new(),
                }],
                false,
                None,
            );
        }
        // CR 701.47b: even if all the actions proved impossible.
        st.emit(Event::Amassed {
            player: self.controller,
            subtype,
            count,
            army,
        });
    }
}
