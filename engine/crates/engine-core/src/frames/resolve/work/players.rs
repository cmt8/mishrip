//! CR 101.4, 608.2d. Choose which player or option an instruction refers to.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_choose_voted_owner(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        voter: PlayerId,
    ) -> Progress {
        if let Some(answer) = input.take() {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!("validated permanent")
            };
            self.add_continuous(
                st,
                k,
                vec![*card],
                vec![ContinuousEffect::GainControl],
                false,
                None,
            );
        } else {
            let options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| st.object(id).owner == voter)
                .map(|card| OptionDesc::Card { card })
                .collect();
            if !options.is_empty() {
                let player = self.controller;
                self.work.push(Work::ChooseVotedOwner { k, voter });
                return Break(Pause::AskOne(
                    player,
                    ChoiceKind::ChooseVotedOwner { voter },
                    options,
                ));
            }
        }
        Continue(())
    }

    pub(super) fn resume_choose_opponent(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        choice: Work,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let opponent = if let Some(inp) = input.take() {
            let Some(OptionDesc::Player { player }) = inp.picked_one() else {
                unreachable!()
            };
            *player
        } else {
            let opponents = st.opponents(p);
            match opponents.as_slice() {
                [] => return Continue(()),
                [one] => *one,
                _ => {
                    self.work.push(choice);
                    return Break(Pause::AskOne(
                        p,
                        ChoiceKind::ChoosePlayer,
                        opponents
                            .into_iter()
                            .map(|player| OptionDesc::Player { player })
                            .collect(),
                    ));
                }
            }
        };
        let (k, action) = match choice {
            Work::ChooseOpponent { k, action } => (k, action),
            Work::ChooseClasher { k, won, otherwise } => {
                self.begin_clash(st, k, opponent, won, otherwise);
                return Continue(());
            }
            Work::ChooseDelayedOpponent(mut delayed) => {
                delayed.facts.player = Some(opponent);
                execute(st, GameAction::AddDelayed { delayed: *delayed });
                return Continue(());
            }
            _ => unreachable!(),
        };
        match action {
            card_model::OpponentAction::ShareDraw(n) => {
                // CR 121.2c. Finish the pair’s draws and replacements
                // before any later opponent choice is made.
                let events = st
                    .apnap_order()
                    .into_iter()
                    .filter(|&player| player == p || player == opponent)
                    .filter_map(|player| Proposed::draws(player, n))
                    .collect();
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            card_model::OpponentAction::ShareUntapNonlands => {
                let objects = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        (c.controller == p || c.controller == opponent) && !c.is(CardType::Land)
                    })
                    .collect();
                Self::untap_set(st, objects);
            }
            card_model::OpponentAction::ShareCreatureLife(n) => {
                // CR 608.2h, 704.4 (2026-11-06). Token
                // creation is complete, but state-based
                // actions wait until the spell finishes.
                let creatures = Selector {
                    types: vec![CardType::Creature],
                    controller: card_model::Who::You,
                    ..Selector::default()
                };
                let events = st
                    .apnap_order()
                    .into_iter()
                    .filter(|&player| player == p || player == opponent)
                    .filter_map(|player| {
                        let amount = crate::layers::count_matching(
                            st,
                            &creatures,
                            self.source,
                            player,
                            None,
                        )
                        .saturating_mul(n);
                        (amount > 0).then_some(Proposed::GainLife { player, amount })
                    })
                    .collect();
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            card_model::OpponentAction::ShareTokens(make) => {
                // CR 101.4, 111.2. Select this pair before any
                // replacements. Both creations share one batch.
                let mut events = self.eval(st, k, *make);
                events.retain(|event| matches!(event,
                                Proposed::CreateTokens{controller,..} if *controller == p || *controller == opponent));
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            // CR 702.144a. This is another copy of the
            // spell itself, independent of the controller's
            // new targets and their copy replacement effects.
            card_model::OpponentAction::CopyThisSpell => {
                self.work.push(Work::CopySpell {
                    fixed_targets: Vec::new(),
                    haste_and_sacrifice: None,
                    copier: Some(opponent),
                    original: self.source,
                    remaining: 1,
                    extra: crate::replacement::extra_spell_copies(st, opponent, self.source, 1),
                    new_targets: true,
                    except: Vec::new(),
                });
            }
            card_model::OpponentAction::SacrificeCreature => {
                let order = vec![opponent];
                self.begin_player_choices(
                    PlayerChoice::Sacrifice(Box::new(card_model::Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    })),
                    1,
                    order,
                );
            }
            card_model::OpponentAction::Draw(n) => {
                let events = Proposed::draws(opponent, n).into_iter().collect();
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            card_model::OpponentAction::DrawHandDifference => {
                // CR 608.2h, 121.2. Determine the difference once,
                // even when an individual draw will be replaced.
                let count = st.zones.hands[opponent.index()]
                    .len()
                    .saturating_sub(st.zones.hands[p.index()].len());
                if count == 0 {
                    return Continue(());
                }
                let events = Proposed::draws(p, count as u32).into_iter().collect();
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            card_model::OpponentAction::GainControlOfTarget => {
                self.give_control(st, k, ObjRef::Target(0), opponent, false);
            }
            card_model::OpponentAction::GainControl => {
                self.give_control(st, k, ObjRef::This, opponent, false);
            }
            card_model::OpponentAction::ShuffleNotedExile => {
                // The opponent picks a public card. The resolving
                // controller owns the search and shuffles their library.
                self.begin_card_choices(
                    vec![p],
                    ChooseSpec {
                        counts: Vec::new(),
                        exile_face_down: false,
                        from: CardZone::Exile,
                        cards: vec![Selector {
                            noted: Some(true),
                            ..Selector::default()
                        }],
                        count: 1,
                        must: true,
                        to: CardDest::LibraryTop,
                        reveal: false,
                        shuffle: true,
                        optional: false,
                        share_land_type: false,
                        selection: None,
                        by: Chooser::Player(opponent),
                        shown: card_model::HandShown::No,
                        discard: false,
                        search_also: Vec::new(),
                        from_all: false,
                        gain_control: false,
                    },
                );
            }
            card_model::OpponentAction::ReturnCard => {
                let spec = ChooseSpec {
                    counts: Vec::new(),
                    exile_face_down: false,
                    from: CardZone::Graveyard,
                    cards: Vec::new(),
                    count: 1,
                    must: true,
                    to: CardDest::Hand,
                    reveal: false,
                    shuffle: false,
                    optional: false,
                    share_land_type: false,
                    selection: None,
                    by: Chooser::Owner,
                    shown: card_model::HandShown::No,
                    discard: false,
                    search_also: Vec::new(),
                    from_all: false,
                    gain_control: false,
                };
                self.begin_card_choices(vec![opponent], spec);
            }
        }
        Continue(())
    }

    pub(super) fn resume_choose_door(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        object: ObjectId,
        allow_lock: bool,
    ) -> Progress {
        use crate::rooms::Door;
        let o = st.object(object);
        let Some(card) = o.room(&st.catalog) else {
            return Continue(());
        };
        let player = self.controller;
        let doors = [Door::Left, Door::Right];
        let door = if let Some(inp) = input.take() {
            let Some(OptionDesc::Instruction { index, .. }) = inp.picked_one() else {
                unreachable!("a door is picked")
            };
            doors[*index as usize]
        } else {
            let options = doors
                .into_iter()
                .enumerate()
                .filter(|(_, d)| allow_lock || !o.doors.unlocked(*d))
                .map(|(i, d)| {
                    let action = if o.doors.unlocked(d) {
                        "Lock"
                    } else {
                        "Unlock"
                    };
                    let face = st.catalog.get(st.catalog.face(card, d.face()));
                    OptionDesc::Instruction {
                        index: i as u8,
                        text: alloc::format!("{action} the {} door ({})", d.label(), face.name),
                    }
                })
                .collect::<Vec<_>>();
            match options.as_slice() {
                [] => return Continue(()),
                [OptionDesc::Instruction { index, .. }] => doors[*index as usize],
                _ => {
                    self.work.push(Work::ChooseDoor { object, allow_lock });
                    return Break(Pause::AskOne(
                        player,
                        ChoiceKind::ChooseOne { object },
                        options,
                    ));
                }
            }
        };
        let action = if o.doors.unlocked(door) {
            GameAction::LockDoor {
                player,
                object,
                door,
            }
        } else {
            GameAction::UnlockDoor {
                player,
                object,
                door,
            }
        };
        execute(st, action);
        Continue(())
    }

    pub(super) fn resume_choose_one(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        chooser: PlayerId,
        options: Vec<Effect>,
    ) -> Progress {
        match input.take() {
            // CR 800.4a: a player who has left the game chooses nothing.
            None if !st.in_game(chooser) => {}
            None => {
                let object = self.object.expect("resolving");
                let texts = self.instruction_texts(st, k, &options);
                let offered: Vec<_> = texts
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| self.instruction_allowed(st, k, &options[*i]))
                    .map(|(i, text)| OptionDesc::Instruction {
                        index: i as u8,
                        text,
                    })
                    .collect();
                if offered.is_empty() {
                    return Continue(());
                }
                self.work.push(Work::ChooseOne {
                    k,
                    chooser,
                    options,
                });
                return Break(Pause::AskOne(
                    chooser,
                    ChoiceKind::ChooseOne { object },
                    offered,
                ));
            }
            Some(inp) => {
                let Some(OptionDesc::Instruction { index, text }) = inp.picked_one() else {
                    unreachable!("an instruction is picked")
                };
                let (index, text) = (*index, text.clone());
                st.emit(Event::InstructionChosen {
                    player: chooser,
                    object: self.object.expect("resolving"),
                    index,
                    text,
                });
                let effect = options
                    .into_iter()
                    .nth(index as usize)
                    .expect("an offered instruction");
                self.queue_effect(k, effect);
            }
        }
        Continue(())
    }
}
