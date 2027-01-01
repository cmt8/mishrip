//! CR 401.4. Order cards for library placement and searches.

use super::*;

pub(super) struct PlaceStep {
    pub(super) player: PlayerId,
    pub(super) by: PlayerId,
    pub(super) cards: Vec<ObjectId>,
    pub(super) to: CardDest,
    pub(super) random: bool,
    pub(super) ordered: bool,
}

impl ResolveFrame {
    pub(super) fn resume_order_found(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let player = self.controller;
        if let Some(inp) = input.take() {
            self.noted = inp.order().iter().map(|&i| self.noted[i].clone()).collect();
        } else {
            self.noted.retain(|n| {
                st.objects.get(&n.object).is_some_and(|o| {
                    o.owner == player && matches!(o.zone, Zone::Library | Zone::Graveyard)
                })
            });
            if self.noted.len() > 1 && st.in_game(player) {
                let options = self
                    .noted
                    .iter()
                    .map(|n| OptionDesc::Card { card: n.object })
                    .collect();
                self.work.push(Work::OrderFound);
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::ScryOrder,
                    Primitive::Order,
                    options,
                ));
            }
        }
        // CR 400.7j. Only the graveyard cards move.
        // Settle follows their new identities so they
        // can be interleaved with the library cards.
        let moves = self
            .noted
            .iter()
            .filter(|n| n.at == Zone::Graveyard)
            .rev()
            .map(|n| move_to(n.object, CardDest::LibraryTop))
            .collect();
        self.work.push(Work::ArrangeFound);
        self.queue_moves(moves);
        Continue(())
    }

    pub(super) fn resume_grant_search(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        found: Vec<(PlayerId, ObjectId)>,
        mut granted: Vec<PlayerId>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Player { player }) = inp.picked_one() else {
                unreachable!()
            };
            granted.push(*player);
        }
        while let Some(&(owner, card)) = found.get(granted.len()) {
            let grants = crate::players::search_grants(st, owner);
            if let [only] = grants.as_slice() {
                granted.push(*only);
                continue;
            }
            self.work.push(Work::GrantSearch { found, granted });
            return Break(Pause::AskOne(
                crate::players::search_controller(st, owner).unwrap_or(owner),
                ChoiceKind::GrantSearch { owner, card },
                grants
                    .into_iter()
                    .map(|player| OptionDesc::Player { player })
                    .collect(),
            ));
        }
        let moves = found
            .into_iter()
            .zip(granted)
            .map(|((_, card), player)| {
                Proposed::moving(card, Zone::Exile, MoveCause::SearchGrant(player))
            })
            .collect();
        // CR 400.7j. A different effect exiles the cards. Keep the
        // ordinary replacement pipeline but do not note these
        // moves as if the resolving search spell had made them.
        Break(Pause::push(Frame::Apply(ApplyFrame::new(st, moves))))
    }

    pub(super) fn resume_shuffle_search(
        &mut self,
        st: &mut GameState,
        players: Vec<PlayerId>,
        found: Vec<ObjectId>,
        below: Option<u32>,
        hand_if: Option<card_model::CreatureType>,
    ) {
        for player in players {
            if !st.in_game(player) {
                continue;
            }
            let kept: Vec<_> = found
                .iter()
                .copied()
                .filter(|id| st.zones.libraries[player.index()].contains(id))
                .collect();
            let conditional = hand_if.zip(kept.first().copied());
            let at_depth = match (below, kept.as_slice()) {
                (Some(n), [id]) => Some((n, *id)),
                _ => None,
            };
            execute(
                st,
                GameAction::ShuffleExcept {
                    player,
                    found: kept,
                },
            );
            if let Some((kind, id)) = conditional {
                if st.zones.battlefield.iter().any(|&object| {
                    let c = chars(st, object);
                    c.controller == self.controller && c.has_subtype(kind.name())
                }) {
                    self.queue_moves(vec![move_to(id, CardDest::Hand)]);
                } else {
                    execute(
                        st,
                        GameAction::ArrangeLibrary {
                            player,
                            top: vec![id],
                            bottom: Vec::new(),
                            random_bottom: false,
                        },
                    );
                }
            }
            if let Some((n, id)) = at_depth {
                // CR 401.7. The top is last. Preserve the
                // shuffled prefix, even when it's short.
                let mut top: Vec<_> = crate::players::library_cards(st, player)
                    .filter(|&other| other != id)
                    .take(n as usize)
                    .collect();
                top.push(id);
                execute(
                    st,
                    GameAction::ArrangeLibrary {
                        player,
                        top,
                        bottom: Vec::new(),
                        random_bottom: false,
                    },
                );
            }
        }
    }

    pub(super) fn resume_choose_library_ends(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        mut chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let (player, objects) = &groups[chosen.len()];
            // Preserve the battlefield order, never the
            // order in which a player clicked the cards.
            let picks = picked_cards(&inp);
            chosen.push((
                *player,
                objects
                    .iter()
                    .copied()
                    .filter(|id| picks.contains(id))
                    .collect(),
            ));
        }
        if let Some((player, objects)) = groups.get(chosen.len()) {
            let player = *player;
            let options = objects
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            let max = objects.len();
            self.work.push(Work::ChooseLibraryEnds { groups, chosen });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseLibraryTops,
                Primitive::PickN { min: 0, max },
                options,
            ));
        }
        let mut moves = Vec::new();
        let mut orders = Vec::new();
        for ((player, objects), (_, top)) in groups.into_iter().zip(chosen) {
            let mut bottom = Vec::new();
            for object in objects {
                let end = if top.contains(&object) {
                    CardDest::LibraryTop
                } else {
                    bottom.push(object);
                    CardDest::LibraryBottom
                };
                moves.push(move_to(object, end));
            }
            for (end, originals) in [
                (CardDest::LibraryTop, top),
                (CardDest::LibraryBottom, bottom),
            ] {
                if originals.len() > 1 {
                    orders.push(Self::library_order(st, player, originals, Some(end)));
                }
            }
        }
        self.work.extend(orders.into_iter().rev());
        self.queue_moves(moves);
        Continue(())
    }

    pub(super) fn resume_order_at_depth(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        originals: Vec<ObjectId>,
        additional: Vec<(ObjectId, CardInstanceId)>,
        end: Option<CardDest>,
    ) -> Progress {
        // CR 401.4. Move events are independent of the
        // subsequent private order. Keep only new objects
        // still in the library after replacements.
        if !st.in_game(player) {
            return Continue(());
        }
        if let Some(inp) = input.take() {
            let ordered: Vec<_> = inp
                .order()
                .iter()
                .map(|&i| match inp.decision.options[i] {
                    OptionDesc::Card { card } => card,
                    _ => unreachable!(),
                })
                .collect();
            // Include the untouched prefix in the existing
            // library arrangement action. Its order is fixed
            // and it never appears among the options.
            let mut top: Vec<_> = crate::players::library_cards(st, player)
                .take_while(|id| !ordered.contains(id))
                .collect();
            top.extend(ordered);
            execute(
                st,
                GameAction::ArrangeLibrary {
                    player,
                    top,
                    bottom: Vec::new(),
                    random_bottom: false,
                },
            );
            return Continue(());
        }
        let mut options = Vec::new();
        let mut groups = 0;
        for &old in &originals {
            let start = options.len();
            if let Some(entry) = st
                .zone_entries
                .iter()
                .rev()
                .find(|entry| entry.old == Some(old) && entry.to == Zone::Library)
                && st
                    .objects
                    .get(&entry.new)
                    .is_some_and(|o| o.zone == Zone::Library && !o.is_token)
            {
                options.push(OptionDesc::Card { card: entry.new });
            }
            for &(source, instance) in &additional {
                if old == source
                    && let Some(&card) = st.zones.libraries[player.index()]
                        .iter()
                        .find(|&&id| st.object(id).card_instance == instance)
                {
                    options.push(OptionDesc::Card { card });
                }
            }
            groups += usize::from(options.len() > start);
        }
        // A lone merged permanent already had its cards ordered
        // by its owner as part of separating them.
        if groups > 1 {
            if let Some(to) = end {
                // The cards are in the library already. Use
                // the private arrange action without new moves.
                let cards = options
                    .into_iter()
                    .map(|o| match o {
                        OptionDesc::Card { card } => card,
                        _ => unreachable!(),
                    })
                    .collect();
                self.work.push(Work::Place {
                    player,
                    by: player,
                    cards,
                    to,
                    random: false,
                    ordered: false,
                });
                return Continue(());
            }
            self.work.push(Work::OrderAtDepth {
                player,
                originals,
                additional,
                end: None,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::OrderAtDepth,
                Primitive::Order,
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_choose_found(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        found: Vec<ObjectId>,
        to: CardDest,
        decline_to_hand: bool,
    ) -> Progress {
        let chosen = if let Some(inp) = input.take() {
            picked_cards(&inp)
        } else {
            let options: Vec<_> = found
                .iter()
                .copied()
                .filter(|&id| {
                    chars(st, id).is_permanent_type() && can_put_onto_battlefield(st, id, None)
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if !options.is_empty() {
                self.work.push(Work::ChooseFound {
                    player,
                    found,
                    to,
                    decline_to_hand,
                });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::ChooseCards,
                    Primitive::PickN {
                        min: 0,
                        max: options.len(),
                    },
                    options,
                ));
            }
            Vec::new()
        };
        let (cards, to) = if chosen.is_empty() && decline_to_hand {
            (found, CardDest::Hand)
        } else {
            (chosen, to)
        };
        if !cards.is_empty() {
            let moves = cards.into_iter().map(|card| move_to(card, to)).collect();
            self.queue_moves(moves);
        }
        Continue(())
    }

    pub(super) fn resume_place(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        PlaceStep {
            player,
            by,
            mut cards,
            to,
            random,
            ordered,
        }: PlaceStep,
    ) -> Progress {
        let top = to == CardDest::LibraryTop;
        let library = top || to == CardDest::LibraryBottom;
        if let Some(inp) = input.take() {
            // The answer orders the options, which were these cards.
            cards = inp
                .order()
                .iter()
                .map(|&i| match &inp.decision.options[i] {
                    OptionDesc::Card { card } => *card,
                    o => unreachable!("not a card: {o:?}"),
                })
                .collect();
        } else if library && cards.len() > 1 && !random && !ordered && st.in_game(by) {
            // CR 401.4: their owner arranges them (or whoever the effect
            // lets put them there in any order).
            let options = cards
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::Place {
                player,
                by,
                cards,
                to,
                random,
                ordered: true,
            });
            let kind = if top {
                ChoiceKind::ScryOrder
            } else {
                ChoiceKind::OrderBottom
            };
            return Break(Pause::Ask(by, kind, Primitive::Order, options));
        }
        cards.retain(|c| st.objects.contains_key(c));
        // Cards already in that library stay in it (and stay the same
        // objects); anything else changes zones.
        let (staying, moving): (Vec<ObjectId>, Vec<ObjectId>) = cards.into_iter().partition(|c| {
            let o = st.object(*c);
            library && o.zone == Zone::Library && o.owner == player
        });
        if !staying.is_empty() {
            let (top, bottom) = if top {
                (staying, Vec::new())
            } else {
                (Vec::new(), staying)
            };
            execute(
                st,
                GameAction::ArrangeLibrary {
                    player,
                    top,
                    bottom,
                    random_bottom: random,
                },
            );
        }
        if !moving.is_empty() {
            // Each card put on a library goes on top of (or under) the ones
            // before it: the first listed must end up on top, the last listed
            // bottom-most.
            let moves: Vec<Proposed> = if top {
                moving.into_iter().rev().map(|o| move_to(o, to)).collect()
            } else {
                moving
                    .into_iter()
                    .map(|o| match to {
                        CardDest::BattlefieldAttacking { fixed_defender } => {
                            move_with_cause(o, to, self.attacking_entry_cause(fixed_defender))
                        }
                        _ => move_to(o, to),
                    })
                    .collect()
            };
            self.queue_moves(moves);
        }
        Continue(())
    }
}
