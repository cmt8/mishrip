//! CR 401. Execute looks in order, retaining earlier choices when another
//! decision or a replacement suspends the instruction.

use super::*;

pub(super) struct DigStep {
    pub(super) player: PlayerId,
    pub(super) chooser: PlayerId,
    pub(super) n: u32,
    pub(super) spec: Box<DigSpec>,
    pub(super) looking: Vec<ObjectId>,
}

impl ResolveFrame {
    pub(super) fn resume_repeat_look(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        count: u32,
        life: u32,
        mut looking: Vec<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let cost = card_model::Cost {
            life,
            ..Default::default()
        };
        if input.is_none() {
            looking = top_cards(st, player, count);
            if !looking.is_empty() {
                st.emit(Event::LookedAtLibrary {
                    player,
                    count: looking.len() as u32,
                });
            }
            if crate::players::can_pay_life(st, player, life) {
                self.work.push(Work::RepeatLook {
                    count,
                    life,
                    looking,
                });
                return Break(Pause::AskOne(
                    player,
                    ChoiceKind::PayToLookAgain,
                    vec![
                        OptionDesc::PayCost {
                            cost: Box::new(cost),
                        },
                        OptionDesc::Decline,
                    ],
                ));
            }
        }
        let paid = input
            .take()
            .is_some_and(|inp| matches!(inp.picked_one(), Some(OptionDesc::PayCost { .. })));
        if paid {
            self.work.push(Work::RepeatLook {
                count,
                life,
                looking: Vec::new(),
            });
        } else {
            // The last group stays on top while the rest is shuffled.
            execute(
                st,
                GameAction::ShuffleBelow {
                    player,
                    keep: looking.len(),
                },
            );
        }
        self.work.push(Work::Place {
            player,
            by: player,
            cards: looking,
            to: if paid {
                CardDest::LibraryBottom
            } else {
                CardDest::LibraryTop
            },
            random: false,
            ordered: false,
        });
        if paid {
            let source = self.payment_source(st, &cost);
            let payment =
                crate::frames::cast::CastFrame::payment(player, source, cost, self.object);
            return Break(Pause::push(Frame::cast(payment)));
        }
        Continue(())
    }

    pub(super) fn resume_scry_plan(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut piles: Vec<LibraryGroup>,
        mut player: usize,
        mut step: ScryStep,
        surveil: bool,
    ) -> Progress {
        while let Some(pile) = piles.get_mut(player) {
            let min_cards = if step == ScryStep::Split { 1 } else { 2 };
            let cards = if step == ScryStep::Bottom {
                &mut pile.taken
            } else {
                &mut pile.looking
            };
            if let Some(inp) = input.take() {
                if step == ScryStep::Split {
                    pile.taken = picked_cards(&inp);
                    pile.looking.retain(|id| !pile.taken.contains(id));
                } else {
                    *cards = inp.order().iter().map(|&i| cards[i]).collect();
                }
            } else if cards.len() >= min_cards {
                let (kind, prim) = match step {
                    ScryStep::Split => (
                        if surveil {
                            ChoiceKind::SurveilGraveyard
                        } else {
                            ChoiceKind::ScryBottom
                        },
                        Primitive::PickN {
                            min: 0,
                            max: cards.len(),
                        },
                    ),
                    ScryStep::Bottom => (ChoiceKind::OrderBottom, Primitive::Order),
                    ScryStep::Top => (ChoiceKind::ScryOrder, Primitive::Order),
                };
                let options = cards
                    .iter()
                    .map(|&card| OptionDesc::Card { card })
                    .collect();
                let by = pile.player;
                self.work.push(Work::ScryPlan {
                    piles,
                    player,
                    step,
                    surveil,
                });
                return Break(Pause::Ask(by, kind, prim, options));
            }
            step = match step {
                ScryStep::Split if !surveil => ScryStep::Bottom,
                ScryStep::Split | ScryStep::Bottom => ScryStep::Top,
                ScryStep::Top => {
                    player += 1;
                    ScryStep::Split
                }
            };
        }
        // No interruptions between library arrangements. All
        // surveilled cards leaving the libraries move together.
        let mut moves = Vec::new();
        let mut counts = Vec::new();
        for LibraryGroup {
            player,
            looking,
            taken,
        } in piles
        {
            let count = (looking.len() + taken.len()) as u32;
            let away = taken.len() as u32;
            counts.push((player, count));
            let bottom = if surveil {
                // CR 701.25. A short library or additional cards change the
                // group size. Redirected graveyard moves do not.
                if player == self.controller
                    && let Some(Work::SurveilKept { kept, .. }) = self.work.last_mut()
                {
                    *kept = looking.len() as u32;
                }
                st.emit(Event::Surveilled {
                    player,
                    count,
                    graveyard: away,
                });
                moves.extend(taken.into_iter().map(|id| move_to(id, CardDest::Graveyard)));
                Vec::new()
            } else {
                st.emit(Event::Scried {
                    player,
                    count,
                    bottom: away,
                });
                taken
            };
            if looking.len() > 1 || !bottom.is_empty() {
                execute(
                    st,
                    GameAction::ArrangeLibrary {
                        player,
                        top: looking,
                        bottom,
                        random_bottom: false,
                    },
                );
            }
        }
        self.work.push(Work::ScryDone { counts, surveil });
        if !moves.is_empty() {
            self.work.push(Work::Move { moves, checked: 0 });
        }
        Continue(())
    }

    pub(super) fn resume_manifest(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        how: ManifestMode,
        remaining: u32,
        mut looking: Vec<ObjectId>,
    ) -> Progress {
        if !st.in_game(player) || remaining == 0 {
            return Continue(());
        }
        let chosen = if let Some(inp) = input.take() {
            picked_cards(&inp).first().copied()
        } else {
            let cards = match how {
                ManifestMode::Library { .. } => top_cards(st, player, 1),
                // CR 701.40a. Change the library supplying
                // the card, keeping the manifesting player.
                ManifestMode::TriggeringPlayerLibrary => {
                    let Some(owner) = self.facts.player.filter(|p| st.in_game(*p)) else {
                        return Continue(());
                    };
                    top_cards(st, owner, 1)
                }
                ManifestMode::Hand { .. } => st.zones.hands[player.index()].clone(),
                ManifestMode::Dread => {
                    looking = top_cards(st, player, 2);
                    if !looking.is_empty() {
                        st.emit(Event::LookedAtLibrary {
                            player,
                            count: looking.len() as u32,
                        });
                        st.emit(Event::LookedAt {
                            player,
                            cards: looking.clone(),
                        });
                    }
                    looking.clone()
                }
            };
            if cards.len() > 1 {
                let options = cards
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                self.work.push(Work::Manifest {
                    player,
                    how,
                    remaining,
                    looking,
                });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::ChooseCards,
                    Primitive::PickN { min: 1, max: 1 },
                    options,
                ));
            }
            cards.first().copied()
        };
        if remaining > 1 && (chosen.is_some() || how == ManifestMode::Dread) {
            self.work.push(Work::Manifest {
                player,
                how,
                remaining: remaining - 1,
                looking: Vec::new(),
            });
        }
        if how == ManifestMode::Dread {
            // CR 701.62b. Complete before looking again,
            // even if there weren't any cards to look at.
            self.work.push(Work::ManifestedDread { player });
        }
        let Some(card) = chosen else {
            return Continue(());
        };
        self.work.push(Work::AfterManifest {
            player,
            card,
            looking,
        });
        // CR 701.40a, 701.58a. Even a printed Aura enters
        // as a creature. Its printed entry text is absent.
        execute(
            st,
            GameAction::FaceDown {
                object: card,
                how: how.status(),
            },
        );
        let mut mv = move_to(card, CardDest::Battlefield { tapped: false });
        if let Proposed::Move { controller, .. } = &mut mv {
            *controller = Some(player);
        }
        let apply = self.apply(st, vec![mv]);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_divide_three(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        places: card_model::ThreeDestinations,
        mut looking: Vec<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        if let Some(inp) = input.take() {
            looking = inp.order().iter().map(|&i| looking[i]).collect();
        } else {
            looking = top_cards(st, player, 3);
            if !st.in_game(player) || looking.is_empty() {
                return Continue(());
            }
            st.emit(Event::LookedAtLibrary {
                player,
                count: looking.len() as u32,
            });
            st.emit(Event::LookedAt {
                player,
                cards: looking.clone(),
            });
            if looking.len() > 1 {
                let options = looking
                    .iter()
                    .map(|&card| OptionDesc::Card { card })
                    .collect();
                self.work.push(Work::DivideThree { places, looking });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::DivideThree(places),
                    Primitive::Order,
                    options,
                ));
            }
        }
        // CR 609.3. Keep the original identities. A card
        // moved to the bottom cannot also go to exile.
        for (card, to) in looking.into_iter().zip(places.places()).rev() {
            self.work.push(Work::Place {
                player,
                by: player,
                cards: vec![card],
                to,
                random: false,
                ordered: true,
            });
        }
        Continue(())
    }

    pub(super) fn resume_dig_groups(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut piles: Vec<LibraryGroup>,
        mut player: usize,
        mut category: usize,
        mut spec: Box<DigSpec>,
    ) -> Progress {
        let total = match spec.take {
            Take::TotalManaValue(limit) => Some(limit),
            _ => None,
        };
        if let Some(inp) = input.take() {
            if let Some(&OptionDesc::MoveTo { zone }) = inp.picked_one() {
                // D-1880. The decision names one zone for
                // every card. Resume at the shared move.
                if zone == Zone::Battlefield {
                    spec.to = CardDest::Battlefield { tapped: false };
                }
                spec.take = Take::OnePerKind;
            } else {
                let picks = picked_cards(&inp);
                if picks.is_empty() && total.is_some() {
                    player += 1;
                } else {
                    piles[player].taken.extend(picks);
                }
            }
        }
        while let Some(pile) = piles.get(player) {
            let chooser = pile.player;
            if let Some(filter) = spec.cards.get(category) {
                // D-802. This choice can take any number from the
                // same group. A private miss still asks the chooser.
                let remaining = total.map(|limit| remaining_mana_value(st, &pile.taken, limit));
                let filters = if total.is_some() {
                    spec.cards.as_slice()
                } else {
                    core::slice::from_ref(filter)
                };
                let options: Vec<_> = pile
                    .looking
                    .iter()
                    .copied()
                    .filter(|&id| {
                        !pile.taken.contains(&id)
                            && self.fits(st, id, filters)
                            && remaining.is_none_or(|n| chars(st, id).mana_value() <= n)
                    })
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                if total.is_none() || options.is_empty() && spec.reveal {
                    category += 1;
                }
                if options.is_empty() && spec.reveal {
                    continue;
                }
                let max = usize::from(!options.is_empty());
                let kind = match filter.types.as_slice() {
                    [t] if total.is_none() => ChoiceKind::TakeRevealedType(*t),
                    _ => ChoiceKind::ChooseCards,
                };
                // D-1880. "And/or" requires at least one
                // matching card if any were revealed. A
                // skipped first category can still supply
                // a card that matches the second.
                let min = usize::from(
                    matches!(spec.take, Take::OneOrBothAtX(_))
                        && pile.taken.is_empty()
                        && !spec.cards[category..].iter().any(|next| {
                            pile.looking
                                .iter()
                                .any(|&id| self.fits(st, id, core::slice::from_ref(next)))
                        }),
                );
                self.work.push(Work::DigGroups {
                    piles,
                    player,
                    category,
                    spec,
                });
                return Break(Pause::Ask(
                    chooser,
                    kind,
                    Primitive::PickN { min, max },
                    options,
                ));
            }
            player += 1;
            category = 0;
        }
        if let Take::OneOrBothAtX(threshold) = spec.take
            && self.x >= threshold
            && let [pile] = piles.as_slice()
            && !pile.taken.is_empty()
            && pile
                .taken
                .iter()
                .all(|&id| can_put_onto_battlefield(st, id, None))
        {
            let chooser = pile.player;
            self.work.push(Work::DigGroups {
                piles,
                player: 0,
                category: spec.cards.len(),
                spec,
            });
            return Break(Pause::AskOne(
                chooser,
                ChoiceKind::ChooseGroupDestination,
                vec![
                    OptionDesc::MoveTo { zone: Zone::Hand },
                    OptionDesc::MoveTo {
                        zone: Zone::Battlefield,
                    },
                ],
            ));
        }
        let mut selected = Vec::new();
        for pile in &piles {
            if spec.reveal_taken && !pile.taken.is_empty() {
                st.emit(Event::Revealed {
                    player: pile.player,
                    cards: pile.taken.clone(),
                });
            }
            selected.extend(pile.taken.iter().map(|&card| move_to(card, spec.to)));
        }
        for pile in piles.into_iter().rev() {
            let rest: Vec<_> = pile
                .looking
                .into_iter()
                .filter(|id| !pile.taken.contains(id))
                .collect();
            if rest.is_empty() {
                continue;
            }
            self.work.push(Work::Place {
                player: pile.player,
                by: pile.player,
                cards: rest,
                to: spec.rest,
                random: spec.rest_random,
                ordered: false,
            });
        }
        if !selected.is_empty() {
            self.work.push(Work::Move {
                moves: selected,
                checked: 0,
            });
        }
        Continue(())
    }

    pub(super) fn resume_dig(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        DigStep {
            player,
            mut chooser,
            n,
            spec,
            mut looking,
        }: DigStep,
    ) -> Progress {
        // CR 608.2d. Only after the public reveal does the
        // controller select an opponent. Keep the same cards
        // revealed throughout both decisions.
        let assign = chooser == player && matches!(spec.take, Take::OpponentPicksOne(_));
        let taken: Vec<ObjectId> = if !assign && let Some(inp) = input.take() {
            // A matching card never prompts, even if a
            // prohibition prevents entry (CR 101.2).
            if matches!(spec.take, Take::MatchOrBottom | Take::MatchOrOptionalRest) {
                let chosen = picked_cards(&inp);
                if chosen.is_empty() {
                    st.emit(Event::NoLongerRevealed { cards: looking });
                    return Continue(());
                }
                if spec.take == Take::MatchOrBottom {
                    execute(
                        st,
                        GameAction::ArrangeLibrary {
                            player,
                            top: Vec::new(),
                            bottom: chosen,
                            random_bottom: false,
                        },
                    );
                    return Continue(());
                }
                // CR 608.2d. The player accepted the second
                // destination. No card goes to the first.
                Vec::new()
            } else {
                picked_cards(&inp)
            }
        } else {
            if looking.is_empty() {
                looking = top_cards(st, player, n);
                if !st.in_game(player) || !st.in_game(chooser) || looking.is_empty() {
                    return Continue(());
                }
                st.emit(Event::LookedAtLibrary {
                    player,
                    count: looking.len() as u32,
                });
                if spec.reveal {
                    st.emit(Event::Revealed {
                        player,
                        cards: looking.clone(),
                    });
                } else {
                    // CR 701.20e: only the player looking sees them.
                    st.emit(Event::LookedAt {
                        player: chooser,
                        cards: looking.clone(),
                    });
                }
            }
            if assign {
                chooser = if let Some(inp) = input.take() {
                    let Some(OptionDesc::Player { player }) = inp.picked_one() else {
                        unreachable!()
                    };
                    *player
                } else {
                    let opponents = st.opponents(player);
                    match opponents.as_slice() {
                        [] => {
                            st.emit(Event::NoLongerRevealed { cards: looking });
                            return Continue(());
                        }
                        [one] => *one,
                        _ => {
                            self.work.push(Work::Dig {
                                player,
                                chooser,
                                n,
                                spec,
                                looking,
                            });
                            return Break(Pause::AskOne(
                                player,
                                ChoiceKind::ChoosePlayer,
                                opponents
                                    .into_iter()
                                    .map(|player| OptionDesc::Player { player })
                                    .collect(),
                            ));
                        }
                    }
                };
            }
            let attacking = matches!(spec.to, CardDest::BattlefieldAttacking { .. });
            // CR 205.3m, 608.2h. Use the current creature types on
            // both sides of this comparison, including changeling.
            let compare_types =
                (spec.take == Take::OneWithoutSharedCreatureType).then(|| crate::layers::view(st));
            let mut fit: Vec<ObjectId> = looking
                .iter()
                .copied()
                .filter(|&id| {
                    self.fits(st, id, &spec.cards)
                        && compare_types.as_ref().is_none_or(|view| {
                            let candidate = chars(st, id);
                            !st.zones
                                .battlefield
                                .iter()
                                .filter_map(|id| view.get(id))
                                .any(|c| {
                                    c.controller == chooser
                                        && c.is(CardType::Creature)
                                        && candidate.shares_creature_type(c)
                                })
                        })
                        && (!(spec.attach_equipment || attacking || spec.take == Take::AnyThenRest)
                            || can_put_onto_battlefield(st, id, None))
                        && (spec.take != Take::OneUnderYourControl
                            || can_enter_under(st, id, None, Some(chooser)))
                })
                .collect();
            let (min, max) = match spec.take {
                Take::MatchOrBottom | Take::MatchOrOptionalRest if fit.is_empty() => {
                    fit.clone_from(&looking);
                    (0, 1)
                }
                Take::MatchOrBottom | Take::MatchOrOptionalRest | Take::All => {
                    (fit.len(), fit.len())
                }
                Take::Exactly(k) => {
                    let m = (k as usize).min(fit.len());
                    (m, m)
                }
                Take::UpTo(k) => (0, (k as usize).min(fit.len())),
                Take::OpponentPicksOne(_) => (1, 1),
                Take::OneThenLands => (0, fit.len().min(1)),
                Take::OneUnderYourControl | Take::OneWithoutSharedCreatureType => {
                    (0, fit.len().min(1))
                }
                Take::Any | Take::AnyThenRest => (0, fit.len()),
                Take::OnePerKind
                | Take::OneOrBothAtX(_)
                | Take::TotalManaValue(_)
                | Take::AllIfCastOutsideHand { .. }
                | Take::Variable { .. } => {
                    unreachable!("grouped or unresolved look")
                }
            };
            // D-331. Observers see the same decision whether or
            // not a private look found a matching card.
            let private_choice = !spec.reveal
                && (attacking
                    || matches!(spec.to, CardDest::Battlefield { .. } | CardDest::Exile)
                    || spec.to == CardDest::Hand && spec.reveal_taken)
                && matches!(
                    spec.take,
                    Take::UpTo(_)
                        | Take::Any
                        | Take::AnyThenRest
                        | Take::OneWithoutSharedCreatureType
                );
            if spec.hideaway
                || private_choice
                || !spec.reveal && spec.rest == CardDest::Stay
                || max > 0 && !(min == max && max == fit.len())
            {
                let kind = if spec.hideaway {
                    ChoiceKind::Hideaway
                } else {
                    ChoiceKind::ChooseCards
                };
                let options = fit
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                self.work.push(Work::Dig {
                    player,
                    chooser,
                    n,
                    spec,
                    looking,
                });
                return Break(Pause::Ask(
                    chooser,
                    kind,
                    Primitive::PickN { min, max },
                    options,
                ));
            }
            // Nothing to decide: none can be taken, or all of them must be.
            if max == 0 { Vec::new() } else { fit }
        };
        let rest: Vec<ObjectId> = looking
            .iter()
            .copied()
            .filter(|c| !taken.contains(c))
            .collect();
        if spec.reveal_taken && !spec.reveal && !taken.is_empty() {
            st.emit(Event::Revealed {
                player,
                cards: taken.clone(),
            });
        }
        let in_library = |d: CardDest| matches!(d, CardDest::LibraryTop | CardDest::LibraryBottom);
        // Keep the permission and note for a private exile ahead of
        // every part of placing the rest, including graveyard ordering.
        let before_rest = self.work.len();
        // CR 404.3. The owner orders actual arrivals after replacements.
        // For the two-choice look the remaining group is known only on
        // the second pass. None of these moves is a mill.
        if !st.config.decision_version.orders_all_arrivals()
            && spec.take != Take::OneThenLands
            && spec.rest == CardDest::Graveyard
            && rest.len() > 1
        {
            self.work.push(Work::OrderMilled {
                player,
                cards: rest.iter().map(|&id| st.object(id).card_instance).collect(),
            });
        }
        if spec.take == Take::OneThenLands {
            // D-1875. Two decisions about the same look.
            // Do not inspect the new top of the library when
            // the first decision moves a card to the hand.
            if !rest.is_empty() {
                let mut lands = spec;
                lands.take = Take::Any;
                lands.cards = vec![Selector {
                    types: vec![CardType::Land],
                    ..Default::default()
                }];
                lands.to = CardDest::Battlefield { tapped: true };
                self.work.push(Work::Dig {
                    player,
                    chooser,
                    n: 0,
                    looking: rest,
                    spec: lands,
                });
            }
            if !taken.is_empty() {
                let moves = taken
                    .into_iter()
                    .map(|id| move_to(id, CardDest::Hand))
                    .collect();
                self.work.push(Work::Move { moves, checked: 0 });
            }
        } else if spec.rest == CardDest::Stay {
            if spec.reveal {
                self.work.push(Work::RevealedForEntry(looking));
            } else if !rest.is_empty() {
                st.emit(Event::NoLongerRevealed { cards: rest });
            }
            if !taken.is_empty() && matches!(spec.to, CardDest::BattlefieldAttacking { .. }) {
                // CR 508.4. Use the same independent defender choice
                // as a private look, keeping this reveal public.
                self.work.push(Work::Place {
                    player,
                    by: chooser,
                    cards: taken,
                    to: spec.to,
                    random: false,
                    ordered: false,
                });
            } else if !taken.is_empty() {
                let moves = taken.into_iter().map(|id| move_to(id, spec.to)).collect();
                self.work.push(Work::Move { moves, checked: 0 });
            }
        } else if !spec.private_exile
            && spec.take != Take::AnyThenRest
            && !in_library(spec.to)
            && !in_library(spec.rest)
        {
            // Both piles leave together. Separate instructions use the
            // work list below so entry completes first (D-974, D-2515).
            let moves: Vec<Proposed> = taken
                .into_iter()
                .map(|o| move_to(o, spec.to))
                .chain(rest.into_iter().map(|o| {
                    let mut movement = move_to(o, spec.rest);
                    if let Take::OpponentPicksOne(kind) = spec.take
                        && let Proposed::Move { counters, .. } = &mut movement
                    {
                        counters.push((kind, 1));
                    }
                    movement
                }))
                .collect();
            self.work.push(Work::Move { moves, checked: 0 });
        } else {
            // Last pushed is done first: the taken cards, then the rest.
            // D-1048. Place drops objects that left the library.
            // A card that failed to enter stays among the rest.
            let attacking = matches!(spec.to, CardDest::BattlefieldAttacking { .. });
            let rest =
                if spec.attach_equipment || attacking || spec.take == Take::OneUnderYourControl {
                    looking
                } else {
                    rest
                };
            if !rest.is_empty() {
                self.work.push(Work::Place {
                    player,
                    by: chooser,
                    cards: rest,
                    to: spec.rest,
                    random: spec.rest_random,
                    ordered: false,
                });
            }
            if spec.hideaway {
                let [card] = taken.as_slice() else {
                    unreachable!("one card for hideaway")
                };
                let cause = MoveCause::Hideaway {
                    source: self.source,
                    ability: self.ability.expect("hideaway entry"),
                    viewer: chooser,
                };
                self.work.push(Work::Move {
                    moves: vec![Proposed::moving(*card, Zone::Exile, cause)],
                    checked: 0,
                });
            } else if spec.private_exile {
                // CR 406.3. The player who saw the chosen card may
                // still look at it while the remainder is ordered.
                // Close the note and grant on the chosen object
                // before moving any other cards (D-974, D-1215).
                if let [prefix @ .., Work::GrantPrivatePlay { .. }, Work::EndNote] =
                    &self.work[..before_rest]
                {
                    let grant = prefix.len();
                    self.work[grant..].rotate_left(2);
                }
                let moves = taken
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
                    .collect();
                self.work.push(Work::Move { moves, checked: 0 });
            } else if spec.take == Take::OneUnderYourControl {
                // D-1746. Move under the chooser's control.
                // Place handles every card still in this library.
                if let [card] = taken.as_slice() {
                    let mut mv = move_to(*card, spec.to);
                    if let Proposed::Move { controller, .. } = &mut mv {
                        *controller = Some(chooser);
                    }
                    self.work.push(Work::Move {
                        moves: vec![mv],
                        checked: 0,
                    });
                }
            } else if !taken.is_empty() {
                // D-1250. CR 608.2c. Finish the local note and
                // grant the keywords on the successful entrant
                // before putting the remainder on the bottom.
                if attacking
                    && let [prefix @ .., Work::Eval { effect, .. }, Work::EndNote] =
                        &self.work[..before_rest]
                    && matches!(
                        effect.as_ref(),
                        Effect::Apply {
                            what: ObjRef::Noted,
                            ..
                        }
                    )
                {
                    let grant = prefix.len();
                    self.work[grant..].rotate_left(2);
                }
                if spec.attach_equipment {
                    self.work
                        .push(Work::OfferEquipmentHost(st.object(taken[0]).card_instance));
                }
                // D-1061. Check the selected card while still
                // in the library. CR 122.6: include counters in
                // the proposed move before entry replacements.
                let mut to = spec.to;
                if let (Some(bonus), [card], CardDest::Battlefield { tapped }) =
                    (spec.entry_counters, taken.as_slice(), to)
                    && chars(st, *card).mana_value() <= bonus.max_mana_value
                {
                    to = CardDest::BattlefieldWithCounters {
                        tapped,
                        kind: card_model::CounterKind::PlusOne,
                        number: bonus.number,
                    };
                }
                self.work.push(Work::Place {
                    player,
                    by: chooser,
                    cards: taken,
                    to,
                    random: false,
                    ordered: false,
                });
            }
        }
        Continue(())
    }
}
