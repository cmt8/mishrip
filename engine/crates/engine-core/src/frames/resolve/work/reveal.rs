//! CR 401, 608.2h. Reveal cards, use the resulting characteristics and choose
//! destinations for objects that are still present.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_permanent_exile(
        &mut self,
        st: &mut GameState,
        mut remaining: u32,
        previous: Option<ObjectId>,
        mut found: Vec<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        // CR 400.7, 614.6. Only the result of the last move
        // can advance this count. Stop if no progress is possible.
        if previous.is_some() {
            for id in self.findable_noted(st) {
                let o = st.object(id);
                if o.zone == Zone::Exile
                    && crate::copy::is_face_up_card(o)
                    && chars(st, id).is_permanent_type()
                {
                    found.push(id);
                    remaining = remaining.saturating_sub(1);
                }
            }
        }
        self.noted.clear();
        if remaining != 0
            && let Some(card) = crate::players::library_top(st, player)
            && Some(card) != previous
        {
            self.noting = Some(Noting {
                tokens_from: st.next_card_instance,
                only_to: Some(Zone::Exile),
                follow_actual: false,
                count_permanents: false,
            });
            self.work.push(Work::ExileToPermanents {
                remaining,
                previous: Some(card),
                found,
            });
            self.work.push(Work::EndNote);
            return Break(Pause::push(self.apply(
                st,
                vec![Proposed::moving(card, Zone::Exile, MoveCause::Rule)],
            )));
        }
        // CR 303.4f–g. Choose legal Aura hosts before any
        // of these cards enter. Nonhits remain exiled.
        let moves: Vec<_> = found
            .into_iter()
            .filter(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Exile))
            .map(|id| move_to(id, CardDest::Battlefield { tapped: false }))
            .collect();
        if !moves.is_empty() {
            self.queue_moves(moves);
        }
        Continue(())
    }

    pub(super) fn resume_after_look_sacrifice(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut looking: Vec<ObjectId>,
        noted_from: usize,
    ) -> Progress {
        let p = self.controller;
        looking.retain(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library));
        if looking.is_empty() {
            return Continue(());
        }
        let chosen = if let Some(inp) = input.take() {
            picked_cards(&inp).first().copied()
        } else if let Some(before) = self
            .noted
            .get(noted_from)
            .and_then(|note| note.before.as_ref())
        {
            // CR 608.2h. Use the sacrificed permanent's
            // last battlefield characteristics.
            let max = before.mana_value().saturating_add(1);
            let options: Vec<_> = looking
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.is(CardType::Creature) && c.mana_value() <= max
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            let max = usize::from(!options.is_empty());
            self.work.push(Work::AfterLookSacrifice {
                looking,
                noted_from,
            });
            return Break(Pause::Ask(
                p,
                ChoiceKind::ChooseCards,
                Primitive::PickN { min: 0, max },
                options,
            ));
        } else {
            None
        };
        looking.retain(|&id| Some(id) != chosen);
        if !looking.is_empty() {
            self.work.push(Work::Place {
                player: p,
                by: p,
                cards: looking,
                to: CardDest::LibraryBottom,
                random: true,
                ordered: false,
            });
        }
        if let Some(card) = chosen {
            self.queue_moves(vec![move_to(card, CardDest::Battlefield { tapped: false })]);
        }
        Continue(())
    }

    pub(super) fn resume_reveal_types(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        cards: Vec<ObjectId>,
        mut pending: Vec<CardType>,
        mut taken: Vec<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        if let Some(inp) = input.take() {
            taken.extend(picked_cards(&inp));
        }
        while let Some(kind) = pending.pop() {
            let options: Vec<_> = cards
                .iter()
                .copied()
                .filter(|id| !taken.contains(id) && chars(st, *id).is(kind))
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                continue;
            }
            self.work.push(Work::RevealTypes {
                cards,
                pending,
                taken,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::TakeRevealedType(kind),
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        }
        let rest: Vec<_> = cards.into_iter().filter(|id| !taken.contains(id)).collect();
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
        if !taken.is_empty() {
            let moves = taken
                .into_iter()
                .map(|id| move_to(id, CardDest::Hand))
                .collect();
            self.queue_moves(moves);
        }
        Continue(())
    }

    pub(super) fn resume_found_destination(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        card: ObjectId,
        revealed: bool,
        artifact: bool,
    ) -> Progress {
        let Some(inp) = input.take() else {
            let player = self.controller;
            self.work.push(Work::FoundDestination {
                card,
                revealed,
                artifact,
            });
            // D-1454. Even the single hand-only option is a
            // private decision. Its existence reveals no type.
            let mut destinations = vec![CardDest::Hand];
            if !artifact {
                destinations.push(CardDest::Graveyard);
            } else if chars(st, card).is(CardType::Artifact)
                && can_put_onto_battlefield(st, card, None)
            {
                destinations.push(CardDest::Battlefield { tapped: false });
            }
            let options = destinations
                .into_iter()
                .map(|to| OptionDesc::LibraryCard {
                    card,
                    to,
                    reveal: false,
                })
                .collect();
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ChooseTopDestination,
                options,
            ));
        };
        let Some(&OptionDesc::LibraryCard { to, .. }) = inp.picked_one() else {
            unreachable!()
        };
        self.queue_moves(vec![move_to(card, to)]);
        Continue(())
    }

    pub(super) fn resume_peek_destination(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        n: u32,
        reveal_if: Option<Vec<Selector>>,
        mana: Option<(u32, u32)>,
        mut looking: Vec<ObjectId>,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let Some(inp) = input.take() else {
            looking = top_cards(st, p, n);
            if looking.is_empty() {
                return Continue(());
            }
            st.emit(Event::LookedAtLibrary {
                player: p,
                count: looking.len() as u32,
            });
            st.emit(Event::LookedAt {
                player: p,
                cards: looking.clone(),
            });
            let mut options = Vec::new();
            for &card in &looking {
                let mut add =
                    |to, reveal| options.push(OptionDesc::LibraryCard { card, to, reveal });
                if let Some((symbols, _)) = mana {
                    // CR 107.4. A hybrid symbol counts once,
                    // irrespective of how many colors it has.
                    if chars(st, card)
                        .mana_cost
                        .is_some_and(|cost| cost.devotion(&card_model::Color::ALL) >= symbols)
                    {
                        add(CardDest::Hand, true);
                    }
                    add(CardDest::Hand, false);
                } else if let Some(cards) = &reveal_if {
                    if self.fits(st, card, cards) {
                        add(CardDest::Hand, true);
                    }
                    add(CardDest::Graveyard, false);
                    add(CardDest::Stay, false);
                } else {
                    if chars(st, card).is(CardType::Land) {
                        add(CardDest::Battlefield { tapped: true }, false);
                    }
                    add(CardDest::Hand, false);
                }
            }
            // Ask the same private question even if no
            // land, or no matching card, was found.
            self.work.push(Work::PeekDestination {
                n,
                reveal_if,
                mana,
                looking,
            });
            return Break(Pause::AskOne(p, ChoiceKind::ChooseTopDestination, options));
        };
        let Some(&OptionDesc::LibraryCard { card, to, reveal }) = inp.picked_one() else {
            unreachable!()
        };
        if to == CardDest::Stay {
            st.emit(Event::NoLongerRevealed { cards: looking });
            return Continue(());
        }
        if reveal {
            st.emit(Event::Revealed {
                player: p,
                cards: vec![card],
            });
        }
        looking.retain(|&id| id != card);
        if !looking.is_empty() {
            self.work.push(Work::Place {
                player: p,
                by: p,
                cards: looking,
                to: CardDest::LibraryBottom,
                random: true,
                ordered: false,
            });
        }
        if matches!(to, CardDest::Battlefield { .. }) {
            self.work.push(Work::LandFallback { card });
        }
        if reveal && mana.is_some() {
            self.work.push(Work::RevealedForEntry(vec![card]));
        }
        self.queue_moves(vec![move_to(card, to)]);
        if reveal && let Some((_, count)) = mana {
            // CR 202.2, 608.2c. Use the card's colors before
            // moving it. No colors still allow the hand move.
            let colors = chars(st, card).colors;
            let of: Vec<_> = card_model::Color::ALL
                .into_iter()
                .filter(|c| colors.contains(c))
                .map(card_model::ManaType::from_color)
                .collect();
            if !of.is_empty() {
                let player = p;
                self.work.push(if of.len() == 1 || count == 1 {
                    Work::AddManaOf {
                        player,
                        of,
                        count,
                        chooser: None,
                    }
                } else {
                    Work::AddManaCombination { player, of, count }
                });
            }
        }
        Continue(())
    }

    pub(super) fn resume_exchange_hand(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let chosen = if let Some(inp) = input.take() {
            picked_cards(&inp)
        } else {
            let hand = &st.zones.hands[p.index()];
            if hand.is_empty() {
                return Continue(());
            }
            let options = hand.iter().map(|&card| OptionDesc::Card { card }).collect();
            self.work.push(Work::ExchangeHand);
            return Break(Pause::Ask(
                p,
                ChoiceKind::ChooseCards,
                Primitive::PickN {
                    min: 0,
                    max: hand.len(),
                },
                options,
            ));
        };
        if chosen.is_empty() {
            return Continue(());
        }
        let moves = chosen
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
            .collect();
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::TakeForExchange);
        self.work.push(Work::EndNote);
        let apply = self.apply(st, moves);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_reveal_hand_or_top(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let top = crate::players::library_top(st, player);
        let card = if let Some(inp) = input.take() {
            match inp.picked_one() {
                Some(OptionDesc::Card { card }) => *card,
                Some(OptionDesc::RevealLibraryTop) => top.expect("library had a top card"),
                _ => unreachable!(),
            }
        } else {
            let mut options: Vec<_> = st.zones.hands[player.index()]
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            if top.is_some() {
                options.push(OptionDesc::RevealLibraryTop);
            }
            if options.is_empty() {
                return Continue(());
            }
            self.work.push(Work::RevealHandOrTop);
            return Break(Pause::Ask(
                player,
                ChoiceKind::RevealHandOrTop,
                Primitive::PickN { min: 1, max: 1 },
                options,
            ));
        };
        st.emit(Event::Revealed {
            player,
            cards: vec![card],
        });
        if chars(st, card).is(CardType::Creature) {
            let event = Proposed::moving(card, Zone::Battlefield, MoveCause::Rule);
            let apply = self.apply(st, vec![event]);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_search_after_artifact(&mut self, st: &mut GameState, k: usize) {
        let Some(before) = self.noted.first().and_then(|n| n.before.as_ref()) else {
            return;
        };
        let credit = before.mana_value();
        self.noted.clear();
        if !st.in_game(self.controller) {
            return;
        }
        // CR 701.23b. The library may fail to yield a card,
        // and the independent shuffle always follows the move.
        self.work.push(Work::Shuffle {
            players: vec![self.controller],
        });
        self.work.push(Work::CompareArtifact { k, credit });
        self.queue_effect(
            k,
            Effect::Note(Box::new(Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Library,
                cards: vec![Selector {
                    types: vec![CardType::Artifact],
                    ..Default::default()
                }],
                count: Amount::Fixed(1),
                must: false,
                to: CardDest::Stay,
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            })),
        );
    }

    pub(super) fn resume_compare_artifact(&mut self, st: &mut GameState, k: usize, credit: u32) {
        let [found] = self.noted.as_slice() else {
            return;
        };
        if found.at != Zone::Library || !found.findable || !st.still_there(found.object) {
            return;
        }
        let value = chars(st, found.object).mana_value();
        let put = |to| {
            Box::new(Effect::PutInto {
                what: ObjRef::Noted,
                to,
                controller: None,
                counters: Vec::new(),
                shuffle: false,
                transformed: false,
                below: 0,
                entering: Vec::new(),
            })
        };
        let enter = put(CardDest::Battlefield { tapped: false });
        if value <= credit {
            self.work.push(Work::Eval { k, effect: enter });
        } else {
            // CR 107.3. X is the difference, not a player choice.
            // Preserve the symbol for mana spending restrictions.
            self.x = value - credit;
            self.work.push(Work::Pay {
                k,
                player: self.controller,
                cost: Box::new(card_model::Cost {
                    mana: Some(card_model::ManaCost {
                        symbols: vec![card_model::ManaSymbol::X],
                    }),
                    ..Default::default()
                }),
                paid: enter,
                unpaid: put(CardDest::Graveyard),
            });
        }
    }

    pub(super) fn resume_choose_card_name(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        count: u32,
        k: usize,
        search: Option<PlayerId>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let names = st.catalog.card_name_choices();
        let Some(inp) = input.take() else {
            let options = names
                .keys()
                .map(|name| OptionDesc::CardName {
                    name: (*name).into(),
                })
                .collect();
            self.work.push(Work::ChooseCardName { count, k, search });
            return Break(Pause::AskOne(player, ChoiceKind::ChooseCardName, options));
        };
        let Some(OptionDesc::CardName { name }) = inp.picked_one() else {
            unreachable!("offered card name")
        };
        let printed = names[name.as_str()].into();
        st.emit(Event::CardNameChosen {
            player,
            object: self.object.expect("resolving"),
            name: name.clone(),
        });
        if let Some(owner) = search {
            self.search_names(owner, vec![printed], count);
            return Continue(());
        }
        self.work.push(Work::RevealNamed(printed));
        let moves = self.exile_top(st, k, PlayerRef::You, &Amount::Fixed(count));
        if !moves.is_empty() {
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_reveal_named(&mut self, st: &mut GameState, name: alloc::string::String) {
        let player = self.controller;
        if !st.in_game(player) {
            return;
        }
        let mut revealed = Vec::new();
        let mut hit = None;
        for id in crate::players::library_cards(st, player) {
            revealed.push(id);
            if printed_names(st.card_def(id)).any(|n| n == name) {
                hit = Some(id);
                break;
            }
        }
        if revealed.is_empty() {
            return;
        }
        st.emit(Event::Revealed {
            player,
            cards: revealed.clone(),
        });
        // D-089. Put the match in hand first, then exile
        // the others. The earlier exiles are not revealed.
        if hit.is_some() {
            revealed.pop();
        }
        if !revealed.is_empty() {
            self.work.push(Work::Place {
                player,
                by: player,
                cards: revealed,
                to: CardDest::Exile,
                random: false,
                ordered: false,
            });
        }
        if let Some(id) = hit {
            self.work.push(Work::Place {
                player,
                by: player,
                cards: vec![id],
                to: CardDest::Hand,
                random: false,
                ordered: false,
            });
        }
    }
}
