//! CR 101.4. Collect choices in turn order before applying group results.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_take_from_neighbor(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let who = self.controller;
        let order = st.turn_order_from(who);
        let n = order.len();
        if n < 2 || !st.in_game(who) {
            return Continue(());
        }
        let Some(inp) = input.take() else {
            self.work.push(Work::TakeFromNeighbor);
            return Break(Pause::AskOne(
                who,
                ChoiceKind::TakeFromNeighbor,
                vec![
                    OptionDesc::Direction {
                        right: false,
                        from: order[1],
                    },
                    OptionDesc::Direction {
                        right: true,
                        from: order[n - 1],
                    },
                ],
            ));
        };
        let Some(&OptionDesc::Direction { right, .. }) = inp.picked_one() else {
            unreachable!("direction")
        };
        // Every recipient takes from the chosen side. Read
        // layer 2 and the land type before any transfer.
        let view = crate::layers::view(st);
        let mut groups: Vec<_> = order.iter().copied().map(|p| (p, Vec::new())).collect();
        for &id in &st.zones.battlefield {
            if id == self.source {
                continue;
            }
            let Some(c) = view.get(&id) else {
                continue;
            };
            if c.is(CardType::Land) {
                continue;
            }
            if let Some(i) = order.iter().position(|p| *p == c.controller) {
                let recipient = if right { (i + 1) % n } else { (i + n - 1) % n };
                groups[recipient].1.push(id);
            }
        }
        execute(
            st,
            GameAction::ControlGroups {
                source: self.source,
                card: self.card,
                groups,
                haste: false,
                until_end_of_turn: false,
            },
        );
        Continue(())
    }

    pub(super) fn resume_opponents_choose(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        choices: card_model::OpponentChoices,
        mut answers: Vec<(PlayerId, u8)>,
    ) -> Progress {
        use card_model::OpponentChoices;
        let players = self.players_apnap(st, k, PlayerRef::EachOpponent);
        let object = self.object.expect("resolving");
        let words = choices.words();
        let announce = |player, index: u8| Event::InstructionChosen {
            player,
            object,
            index,
            text: words[usize::from(index)].into(),
        };
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Instruction { index, .. }) = inp.picked_one() else {
                unreachable!()
            };
            let player = players[answers.len()];
            answers.push((player, *index));
            if matches!(choices, OpponentChoices::Public(_)) {
                st.emit(announce(player, *index));
            }
        }
        if let Some(&player) = players.get(answers.len()) {
            let options = words
                .into_iter()
                .enumerate()
                .map(|(i, text)| OptionDesc::Instruction {
                    index: i as u8,
                    text: text.into(),
                })
                .collect();
            self.work.push(Work::OpponentsChoose {
                k,
                choices,
                answers,
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ChooseOne { object },
                options,
            ));
        }
        match choices {
            OpponentChoices::Public(groups) => {
                // CR 608.2e. Resolve entire groups in printed order.
                for (i, (_, reward)) in groups.into_iter().enumerate().rev() {
                    let players: Vec<_> = answers
                        .iter()
                        .filter_map(|&(p, index)| (usize::from(index) == i).then_some(p))
                        .collect();
                    if !players.is_empty() {
                        self.work.push(Work::GroupReward { k, reward, players });
                    }
                }
            }
            OpponentChoices::SecretDamage {
                unanimous, split, ..
            } => {
                for &(player, index) in &answers {
                    st.emit(announce(player, index));
                }
                let all = unanimous.iter().enumerate().find_map(|(i, &amount)| {
                    answers
                        .iter()
                        .all(|&(_, n)| usize::from(n) == i)
                        .then_some(amount)
                });
                let damage: Vec<_> = answers
                    .into_iter()
                    .filter(|&(_, index)| all.is_some() || index == 0)
                    .map(|(player, _)| {
                        self.damage(st, DamageTarget::Player(player), all.unwrap_or(split))
                    })
                    .collect();
                if !damage.is_empty() {
                    let apply = self.apply(st, damage);
                    return Break(Pause::push(apply));
                }
            }
        }
        Continue(())
    }

    pub(super) fn resume_group_reward(
        &mut self,
        st: &mut GameState,
        k: usize,
        reward: card_model::GroupReward,
        players: Vec<PlayerId>,
    ) -> Progress {
        use card_model::GroupReward;
        let n = players.len() as u32;
        match reward {
            GroupReward::BorrowCreatures => self.work.push(Work::BorrowCreatures {
                k,
                players,
                selected: Vec::new(),
            }),
            GroupReward::DrawAndToken(token) => {
                for effect in [
                    Effect::CreateToken {
                        token,
                        who: PlayerRef::You,
                        count: Amount::Fixed(n),
                    },
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(n),
                    },
                ] {
                    self.queue_effect(k, effect);
                }
            }
            GroupReward::SharedToken(_) | GroupReward::SharedDraw => {
                let token = if let GroupReward::SharedToken(name) = reward {
                    Some(st.catalog.find(&name).expect("validated by card-db"))
                } else {
                    None
                };
                let mut events = Vec::new();
                for player in st.apnap_order() {
                    let count = if player == self.controller {
                        n
                    } else if players.contains(&player) {
                        1
                    } else {
                        continue;
                    };
                    if let Some(token) = token {
                        events.push(Self::tokens(token, player, count, false, false));
                    } else {
                        events.extend(Proposed::draws(player, count));
                    }
                }
                if !events.is_empty() {
                    let apply = self.apply(st, events);
                    return Break(Pause::push(apply));
                }
            }
        }
        Continue(())
    }

    pub(super) fn resume_borrow_creatures(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        mut players: Vec<PlayerId>,
        mut selected: Vec<ObjectId>,
    ) -> Progress {
        // CR 101.4c. The controller chooses the order of
        // the creatures. Commit the full group together.
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                unreachable!()
            };
            let controller = crate::layers::controller_of(st, *card);
            players.retain(|p| *p != controller);
            selected.push(*card);
        }
        let options: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter_map(|card| {
                let c = chars(st, card);
                (players.contains(&c.controller) && c.is(CardType::Creature))
                    .then_some(OptionDesc::Card { card })
            })
            .collect();
        if !options.is_empty() {
            let chooser = self.controller;
            self.work.push(Work::BorrowCreatures {
                k,
                players,
                selected,
            });
            return Break(Pause::AskOne(chooser, ChoiceKind::ChooseCards, options));
        }
        self.add_continuous(
            st,
            k,
            selected.clone(),
            vec![ContinuousEffect::GainControl],
            true,
            None,
        );
        Self::untap_set(st, selected.clone());
        self.add_continuous(
            st,
            k,
            selected,
            vec![ContinuousEffect::AddKeywords(vec![Keyword::Haste])],
            true,
            None,
        );
        Continue(())
    }

    pub(super) fn resume_choose_sweep_number(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        min: u8,
        max: u8,
        action: card_model::NumberedSweep,
    ) -> Progress {
        let player = self.controller;
        let Some(inp) = input.take() else {
            self.work.push(Work::ChooseSweepNumber {
                k,
                min,
                max,
                action,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseSweepNumber(action),
                Primitive::PickNumber {
                    min: u32::from(min),
                    max: u32::from(max),
                },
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
        let creatures = Selector {
            types: vec![CardType::Creature],
            ..Selector::default()
        };
        let effect = match action {
            card_model::NumberedSweep::DestroyByPower => Effect::DestroyAll(Selector {
                power_min: Some(n as i32),
                ..creatures
            }),
            card_model::NumberedSweep::Sacrifice => Effect::Sacrifice {
                who: PlayerRef::Each,
                what: creatures,
                amount: Amount::Fixed(n),
            },
        };
        self.queue_effect(k, effect);
        Continue(())
    }

    pub(super) fn resume_secret_numbers(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut choices: Vec<(PlayerId, u32)>,
        draws: u32,
    ) -> Progress {
        let players = st.apnap_order();
        if let Some(inp) = input.take() {
            let crate::decision::Response::Number(n) = inp.response else {
                unreachable!()
            };
            choices.push((players[choices.len()], n));
        }
        if let Some(&player) = players.get(choices.len()) {
            self.work.push(Work::SecretNumbers { choices, draws });
            return Break(Pause::Ask(
                player,
                ChoiceKind::SecretNumber,
                Primitive::PickNumber {
                    min: 0,
                    max: u32::MAX,
                },
                Vec::new(),
            ));
        }
        let Some(low) = choices.iter().map(|&(_, n)| n).min() else {
            return Continue(());
        };
        let high = choices.iter().map(|&(_, n)| n).max().unwrap();
        let players: Vec<_> = choices
            .iter()
            .filter_map(|&(p, n)| (n > low).then_some(p))
            .collect();
        let damage = choices
            .iter()
            .filter(|&&(_, n)| n == high)
            .map(|&(player, n)| self.damage(st, DamageTarget::Player(player), n))
            .collect();
        st.emit(Event::NumbersRevealed {
            object: self.source,
            choices,
        });
        if !players.is_empty() {
            self.work
                .push(Work::DiscardParticipatingHands { players, draws });
        }
        if high > 0 {
            let apply = self.apply(st, damage);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_keep_by_type(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        spec: card_model::KeepByType,
        vow: Option<u16>,
        mut pending: Vec<(PlayerId, CardType)>,
        mut chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    ) -> Progress {
        while let Some(&(controller, kind)) = pending.first() {
            let chooser = if spec.choose_for_all {
                self.controller
            } else {
                controller
            };
            // CR 205.2. A choice for an earlier type never
            // consumes the object for a different type.
            let options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.controller == controller
                        && c.is(kind)
                        && (!spec.nonland_choices || !c.is(CardType::Land))
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            let keep = if let Some(inp) = input.take() {
                match inp.picked_one() {
                    Some(OptionDesc::Card { card }) => *card,
                    _ => unreachable!("keep one permanent"),
                }
            } else {
                match options.as_slice() {
                    [] => {
                        pending.remove(0);
                        continue;
                    }
                    [OptionDesc::Card { card }] => *card,
                    _ => {
                        self.work.push(Work::KeepByType {
                            spec,
                            vow,
                            pending,
                            chosen,
                        });
                        return Break(Pause::AskOne(
                            chooser,
                            ChoiceKind::KeepPermanent { controller, kind },
                            options,
                        ));
                    }
                }
            };
            pending.remove(0);
            if let Some((p, ids)) = chosen.last_mut()
                && *p == chooser
            {
                if !ids.contains(&keep) {
                    ids.push(keep);
                }
            } else {
                chosen.push((chooser, vec![keep]));
            }
        }
        if let Some(restriction) = vow {
            let mut placements = Vec::new();
            let mut kept = Vec::new();
            for (player, ids) in chosen {
                for object in ids {
                    kept.push(object);
                    placements.push(Proposed::PutCounters {
                        by: Some(player),
                        from_effect: true,
                        object,
                        kind: card_model::CounterKind::VOW,
                        count: 1,
                    });
                }
            }
            self.work.push(Work::BeginVowRestrictions {
                restriction,
                kept: kept.clone(),
            });
            self.work.push(Work::SacrificeOthers { kept });
            if !placements.is_empty() {
                let apply = self.apply(st, placements);
                return Break(Pause::push(apply));
            }
            return Continue(());
        }
        // D-1873. The chooser can be the same player
        // for the entire group. Compare controllers of
        // the permanents, including control changes.
        let models: Vec<_> = if spec.spare_shared_creatures {
            chosen
                .iter()
                .flat_map(|(_, ids)| ids)
                .map(|&id| chars(st, id))
                .collect()
        } else {
            Vec::new()
        };
        let moves: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let c = chars(st, id);
                (!spec.opponents_only || c.controller != self.controller)
                    && !models
                        .iter()
                        .any(|m| m.controller == c.controller && m.shares_creature_type(&c))
                    && spec.sacrifice_only.is_none_or(|kind| c.is(kind))
                    && (!spec.spare_lands || !c.is(CardType::Land))
                    && !chosen.iter().any(|(_, ids)| ids.contains(&id))
            })
            .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
            .collect();
        if !moves.is_empty() {
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_return_chosen_types(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut pending: Vec<PlayerId>,
        mut types: Vec<card_model::CreatureType>,
    ) -> Progress {
        let object = self.object.expect("resolving");
        if let Some(inp) = input.take() {
            let player = pending.pop().expect("one outstanding choice");
            let Some(OptionDesc::CreatureType { name }) = inp.picked_one() else {
                unreachable!("a creature type must be chosen");
            };
            st.emit(Event::Chose {
                player,
                object,
                chosen: card_model::Chosen::CreatureType(*name),
            });
            if !types.contains(name) {
                types.push(*name);
            }
        }
        while let Some(&player) = pending.last() {
            if !st.in_game(player) {
                pending.pop();
                continue;
            }
            let what = card_model::ChoiceOf::CreatureType;
            let options = crate::chosen::options(st, player, what);
            self.work.push(Work::ReturnChosenTypes { pending, types });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::Choose {
                    what,
                    object,
                    ability: None,
                },
                options,
            ));
        }
        // CR 603.6a. Visit each card once, even if several
        // names match, then apply all entries together.
        let mut moves = Vec::new();
        for p in st.apnap_order() {
            for &id in st.zones.list(Zone::Graveyard, p) {
                let c = chars(st, id);
                if c.is(CardType::Creature) && types.iter().any(|t| c.has_subtype(t.name())) {
                    moves.push(move_to(id, CardDest::Battlefield { tapped: false }));
                }
            }
        }
        self.queue_moves(moves);
        Continue(())
    }

    pub(super) fn resume_exile_except_chosen_colors(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut pending: Vec<PlayerId>,
        mut choices: Vec<(PlayerId, card_model::Color)>,
    ) -> Progress {
        let object = self.object.expect("resolving");
        if let Some(inp) = input.take() {
            let player = pending.pop().expect("one outstanding color");
            let Some(&OptionDesc::Color { color }) = inp.picked_one() else {
                unreachable!("expected a color")
            };
            st.emit(Event::Chose {
                player,
                object,
                chosen: card_model::Chosen::Color(color),
            });
            choices.push((player, color));
        }
        while let Some(&player) = pending.last() {
            if !st.in_game(player) {
                pending.pop();
                continue;
            }
            let what = card_model::ChoiceOf::Color;
            let options = crate::chosen::options(st, player, what);
            self.work
                .push(Work::ExileExceptChosenColors { pending, choices });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::Choose {
                    what,
                    object,
                    ability: None,
                },
                options,
            ));
        }
        // CR 608.2h. Match the current controller and exactly one color.
        let moves = st
            .zones
            .battlefield
            .iter()
            .filter_map(|&id| {
                let c = chars(st, id);
                match c.colors.as_slice() {
                    [] => None,
                    [color] if choices.contains(&(c.controller, *color)) => None,
                    _ => Some(Proposed::moving(id, Zone::Exile, MoveCause::Rule)),
                }
            })
            .collect();
        self.queue_moves(moves);
        Continue(())
    }

    pub(super) fn resume_distribute_benefits(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut chosen: Vec<PlayerId>,
        token: card_model::CardDefId,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let who = if let Some(inp) = input.take() {
            let Some(OptionDesc::Player { player }) = inp.picked_one() else {
                unreachable!()
            };
            *player
        } else {
            let choices: Vec<_> = st
                .turn_order_from(p)
                .into_iter()
                .filter(|q| !chosen.contains(q))
                .collect();
            match choices.as_slice() {
                [] => return Continue(()),
                [one] => *one,
                _ => {
                    let kind = match chosen.len() {
                        0 => ChoiceKind::ChooseCounterPlacer,
                        1 => ChoiceKind::ChooseCardDrawer,
                        _ => ChoiceKind::ChooseTokenCreator,
                    };
                    self.work.push(Work::DistributeBenefits { chosen, token });
                    return Break(Pause::AskOne(
                        p,
                        kind,
                        choices
                            .into_iter()
                            .map(|player| OptionDesc::Player { player })
                            .collect(),
                    ));
                }
            }
        };
        // CR 608.2e. Finish each instruction before identifying
        // the next recipient. Even a player without creatures counts.
        let step = chosen.len();
        if step < 2 {
            chosen.push(who);
            self.work.push(Work::DistributeBenefits { chosen, token });
        }
        let event = match step {
            0 => {
                let pool = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller == who && c.is(CardType::Creature)
                    })
                    .collect();
                self.work.push(Work::CounterRecipient {
                    by: Some(who),
                    pool,
                    kind: card_model::CounterKind::PlusOne,
                    count: 2,
                    optional: false,
                });
                return Continue(());
            }
            1 => Proposed::Draw { player: who },
            _ => Self::tokens(token, who, 2, false, false),
        };
        let apply = self.apply(st, vec![event]);
        Break(Pause::push(apply))
    }
}
