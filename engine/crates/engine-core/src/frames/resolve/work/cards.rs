//! CR 400.2, 608.2d, 701.23. Keep card selections, visibility and
//! the per-player search position synchronized across choices.

use super::*;

pub(super) struct ChooseCardsStep {
    pub(super) spec: Box<ChooseSpec>,
    pub(super) order: Vec<PlayerId>,
    pub(super) next: usize,
    pub(super) chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    pub(super) willing: bool,
    pub(super) partial: Vec<ObjectId>,
    pub(super) showing: Vec<ObjectId>,
}

impl ResolveFrame {
    pub(super) fn resume_choose_cards(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        ChooseCardsStep {
            mut spec,
            order,
            mut next,
            mut chosen,
            mut willing,
            mut partial,
            mut showing,
        }: ChooseCardsStep,
    ) -> Progress {
        // D-332. Choose the search zones before looking at any
        // hidden cards. Only one player can have this choice.
        let combined_entry = spec.from == CardZone::Hand && !spec.search_also.is_empty();
        // D-1833, D-2040. Compulsory combined searches
        // and the opponent search have no zone decision.
        if spec.from == CardZone::Library
            && spec.by == Chooser::Owner
            && !spec.search_also.is_empty()
            && !spec.must
            && input.is_none()
        {
            let options: Vec<_> = core::iter::once(CardZone::Library)
                .filter(|_| !crate::players::own_search_prohibited(st, self.controller))
                .chain(spec.search_also.iter().copied())
                .map(|zone| OptionDesc::SearchZone { zone })
                .collect();
            let player = self.controller;
            self.work.push(Work::ChooseCards {
                spec,
                order,
                next,
                chosen,
                willing,
                partial,
                showing,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::SearchZones,
                Primitive::PickN {
                    min: 1,
                    max: options.len(),
                },
                options,
            ));
        }
        if let Some(inp) = input.take() {
            if inp.decision.kind == ChoiceKind::SearchZones {
                // Keep a selected hidden zone first so a miss
                // cannot be inferred from a skipped decision.
                let picks = inp.picked();
                let mut zones = [CardZone::Library, CardZone::Hand, CardZone::Graveyard]
                    .into_iter()
                    .filter(|zone| {
                        picks
                            .iter()
                            .any(|o| matches!(o, OptionDesc::SearchZone { zone: z } if z == zone))
                    });
                spec.from = zones.next().expect("at least one search zone");
                spec.search_also = zones.collect();
                spec.shuffle = spec.from == CardZone::Library;
                // CR 701.23b. A matching card in a searched
                // graveyard makes finding a card mandatory,
                // but it may still come from a hidden zone.
                spec.must = (spec.from == CardZone::Graveyard
                    || spec.search_also.contains(&CardZone::Graveyard))
                    && zone_cards(st, CardZone::Graveyard, self.controller)
                        .into_iter()
                        .any(|id| self.fits(st, id, &spec.cards));
            } else if inp.decision.kind == ChoiceKind::MayAbility {
                // "May search": one who won't, doesn't (nor shuffles).
                willing = matches!(inp.picked_one(), Some(OptionDesc::Accept));
                if !willing {
                    next += 1;
                }
            } else if spec.pick_one_at_a_time() {
                // One at a time: done when they stop or have enough.
                let picks = picked_cards(&inp);
                let stop = picks.is_empty();
                partial.extend(picks);
                if stop || partial.len() >= spec.count_for(order[next]) {
                    chosen.push((order[next], core::mem::take(&mut partial)));
                    next += 1;
                }
                willing = false;
            } else {
                chosen.push((order[next], picked_cards(&inp)));
                next += 1;
                willing = false;
            }
        }
        // CR 101.2, 701.23a. Choosing among cards previously
        // found isn't another search. Control of a player
        // during a search doesn't change the searcher's identity.
        let library = spec.from == CardZone::Library && !among_noted(&spec);
        let barred: Vec<_> = order
            .iter()
            .copied()
            .filter(|&owner| {
                library
                    && spec.by.player_for(owner).is_some_and(|searcher| {
                        crate::players::search_prohibited(st, self.controller, searcher, owner)
                    })
            })
            .collect();
        while let Some(&p) = order.get(next) {
            // CR 609.3. Other zones of a combined search remain
            // available even when this library cannot be searched.
            let blocked = barred.contains(&p);
            if blocked && spec.search_also.is_empty() {
                next += 1;
                continue;
            }
            // `p` is whose zone it is; `decider` who picks in it (D-117).
            let decider = spec.by.player_for(p);
            if !st.in_game(p) || decider.is_some_and(|d| !st.in_game(d)) {
                next += 1;
                continue;
            }
            // Each player decides for themselves, before looking.
            if spec.optional && !willing && partial.is_empty() {
                self.work.push(Work::ChooseCards {
                    spec,
                    order,
                    next,
                    chosen,
                    willing,
                    partial,
                    showing,
                });
                return Break(Pause::AskOne(
                    decider.unwrap_or(p),
                    ChoiceKind::MayAbility,
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                ));
            }
            willing = false;
            // CR 701.20a/e: the whole hand is shown — what may not be chosen
            // too — before anything is chosen or found missing; once (the
            // player's turn to choose comes once).
            if spec.from == CardZone::Hand
                && partial.is_empty()
                && spec.selection != Some(card_model::CardSelectionRule::ExileUntilSourceLeaves)
            {
                let hand = st.zones.hands[p.index()].clone();
                match spec.shown {
                    card_model::HandShown::No => {}
                    _ if hand.is_empty() => {}
                    card_model::HandShown::Revealed => {
                        st.emit(Event::Revealed {
                            player: p,
                            cards: hand.clone(),
                        });
                        showing.extend(hand);
                    }
                    card_model::HandShown::LookedAt => {
                        if let Some(d) = decider.filter(|d| *d != p) {
                            st.emit(Event::LookedAt {
                                player: d,
                                cards: hand.clone(),
                            });
                            showing.extend(hand);
                        }
                    }
                }
            }
            if library && !blocked && partial.is_empty() {
                // CR 701.23a,f: searching a portion still counts as a search.
                match decider {
                    Some(d) if d == p => {
                        execute(st, GameAction::NoteLibrarySearch { player: p });
                        // CR 603.12. Arm only the immediately following
                        // instruction. A prevented search never gets here.
                        if p == self.controller
                            && let Some(Work::Eval { effect, .. }) = self.work.last_mut()
                            && let Effect::DelayedTrigger { window, .. } = effect.as_mut()
                            && *window == card_model::DelayWindow::ReflexiveSearch
                        {
                            *window = card_model::DelayWindow::Reflexive;
                        }
                        // D-742. Looking is the search, even if a
                        // player elects not to find a land.
                        if let Some(searchers) = self.work.iter_mut().rev().find_map(|w| match w {
                            Work::ShuffleSearchers(v) => Some(v),
                            _ => None,
                        }) && !searchers.contains(&p)
                        {
                            searchers.push(p);
                        }
                    }
                    Some(d) => st.emit(Event::SearchedLibraryOf {
                        player: d,
                        owner: p,
                    }),
                    // At random: nobody looks.
                    None => {}
                }
            }
            let available = match spec.from {
                CardZone::Battlefield if spec.from_all => st.zones.battlefield.clone(),
                CardZone::Graveyard if spec.from_all => st
                    .apnap_order()
                    .into_iter()
                    .flat_map(|player| zone_cards(st, CardZone::Graveyard, player))
                    .collect(),
                // D-490. The searching player is fixed before
                // another player takes control of the decision.
                CardZone::Library if blocked => Vec::new(),
                CardZone::Library if library && decider.is_some() => {
                    crate::players::searched_library(st, decider.expect("searcher"), p)
                }
                _ => zone_cards(st, spec.from, p),
            };
            // CR 205.3m, 608.2h. D-164 retained the same
            // characteristics we used to fix the mana value.
            let related = spec.selection
                == Some(card_model::CardSelectionRule::SharesCreatureTypeWithSacrifice);
            let sacrifice = if related {
                self.object
                    .and_then(|id| st.stack_object(id))
                    .and_then(|so| so.sacrifices.first())
            } else {
                None
            };
            // CR 201.2a, 701.23c. A missing choice or a nameless
            // permanent leaves the search with no possible matches.
            let match_name =
                spec.selection == Some(card_model::CardSelectionRule::SharesNameWithChosen);
            let chosen_land = self.noted.first().and_then(|n| n.before.as_ref());
            // D-1091. An empty color set matches no cards,
            // including colorless cards (CR 105.2).
            let shared = (spec.selection
                == Some(card_model::CardSelectionRule::SharesColorWithPermanent))
            .then(|| {
                st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| self.fits(st, id, &spec.cards))
                    .flat_map(|id| chars(st, id).colors)
                    .collect::<Vec<_>>()
            });
            let mut pool: Vec<ObjectId> = available
                .into_iter()
                .chain(spec.search_also.iter().flat_map(|&z| zone_cards(st, z, p)))
                .filter(|&id| match &shared {
                    Some(colors) => chars(st, id)
                        .colors
                        .iter()
                        .any(|color| colors.contains(color)),
                    None => {
                        self.fits(st, id, &spec.cards)
                            && (!match_name
                                || chosen_land.is_some_and(|c| c.shares_name(&chars(st, id))))
                            && (!related
                                || sacrifice
                                    .is_some_and(|c| c.shares_creature_type(&chars(st, id))))
                    }
                })
                .filter(|&id| spec.to != CardDest::Exile || !self.prohibited_move(st, id, true))
                // CR 608.2d, 701.23g. Choose a possible
                // return. A library search can still find
                // a card even if the next action is barred.
                .filter(|&id| {
                    if combined_entry
                        || spec.from == CardZone::Hand
                            && spec.selection == Some(card_model::CardSelectionRule::OnePerFilter)
                        || spec.from == CardZone::Exile
                            && matches!(spec.to, CardDest::Battlefield { .. })
                        || spec.to == CardDest::AttackDefenderOrWalker
                        // CR 303.4f. A Kindred card can be an Aura.
                        || spec.from == CardZone::Hand
                            && matches!(spec.to, CardDest::BattlefieldAttacking { .. })
                    {
                        let host = (spec.selection
                            == Some(card_model::CardSelectionRule::AttachToSource))
                        .then_some(self.source);
                        return can_enter_under(
                            st,
                            id,
                            host,
                            spec.gain_control.then_some(self.controller),
                        );
                    }
                    library
                        || spec.from != CardZone::Graveyard
                        || !matches!(
                            spec.to,
                            CardDest::Battlefield { .. } | CardDest::BattlefieldWithCounters { .. }
                        )
                        || !crate::layers::entry_prohibited(st, id)
                })
                .collect();
            if spec.selection
                == Some(card_model::CardSelectionRule::DistinctAuraWithinEnteringManaValue)
            {
                // D-1127. Names are compared at the search,
                // even if the original Aura has since left.
                let limit = self.subject_chars(st).map(|c| c.mana_value());
                let names = st
                    .zones
                    .battlefield
                    .iter()
                    .map(|&id| chars(st, id))
                    .filter(|c| c.controller == self.controller && c.has_subtype("Aura"))
                    .map(|c| c.name)
                    .collect::<Vec<_>>();
                pool.retain(|&id| {
                    limit.is_some_and(|n| chars(st, id).mana_value() <= n)
                        && printed_names(st.card_def(id)).next().is_some()
                        && !printed_names(st.card_def(id)).any(|name| {
                            names
                                .iter()
                                .any(|other| other.split(" // ").any(|part| part == name))
                        })
                        && can_enter_under(st, id, Some(self.source), None)
                });
            }
            if spec.share_land_type {
                // Forge: each further card shares a land type with each card
                // chosen before it.
                pool.retain(|c| {
                    !partial.contains(c) && partial.iter().all(|q| shares_land_type(st, *c, *q))
                });
            }
            let pair = spec.selection == Some(card_model::CardSelectionRule::DividePair);
            if pair
                || matches!(
                    spec.selection,
                    Some(
                        card_model::CardSelectionRule::DifferentNames
                            | card_model::CardSelectionRule::DivideDistinct(_)
                            | card_model::CardSelectionRule::DivideDistinctLands(_)
                    )
                )
            {
                let names = |id| printed_names(st.card_def(id));
                let distinct = |a, b| !names(a).any(|name| names(b).any(|other| name == other));
                pool.retain(|&candidate| {
                    names(candidate).next().is_some()
                        && partial.iter().all(|&picked| distinct(candidate, picked))
                });
                // D-1118. A first pick commits the player to
                // a full pair. Offer it only with a legal partner.
                if pair && partial.is_empty() {
                    let candidates = pool.clone();
                    pool.retain(|&id| candidates.iter().any(|&other| distinct(id, other)));
                }
            }
            if let Some(card_model::CardSelectionRule::TotalManaValue(limit)) = spec.selection {
                // CR 202.3e, 608.2d (2026-11-06). Include
                // zero-value cards even after exhausting the limit.
                let remaining = remaining_mana_value(st, &partial, limit);
                pool.retain(|&id| {
                    !partial.contains(&id) && chars(st, id).mana_value() <= remaining
                });
            }
            if spec.selection == Some(card_model::CardSelectionRule::OnePerFilter) {
                pool.retain(|&candidate| {
                    if partial.contains(&candidate) {
                        return false;
                    }
                    partial.push(candidate);
                    let fits = self.fits_distinct_slots(st, &spec.cards, &partial, 0);
                    partial.pop();
                    fits
                });
            }
            let left = spec.count_for(p).saturating_sub(partial.len());
            // At random (D-117): among the cards that qualify, in the order of
            // their zone, through the game's random stream.
            let Some(decider) = decider else {
                let picked = crate::actions::pick_at_random(st, pool, left);
                chosen.push((p, picked));
                next += 1;
                continue;
            };
            if library {
                // Offered by name: the order of the library isn't part of
                // what a search is for.
                pool.sort_by(|a, b| (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b)));
            }
            let mut max = left.min(pool.len());
            if spec.pick_one_at_a_time() {
                max = max.min(1);
            }
            // CR 701.23b: cards with a stated quality needn't be found;
            // 701.23d: a plain quantity must be (as many as possible).
            let min = if spec.must || (pair && !partial.is_empty()) {
                max
            } else {
                0
            };
            // D-117: cards hidden from another seat — a library, a hand not
            // revealed — are chosen by a decision even when nothing or exactly
            // what must be taken qualifies: a decision skipped would tell every
            // seat (`PlayerView::waiting`, the decision count) what the hidden
            // zone holds (CR 401.2, 402.3). Nothing found is answered by picking
            // none (CR 701.23b, or with nothing that qualifies).
            // (Choosing among cards found before: how many is public, so a
            // forced pick tells nothing more.)
            let hidden = !among_noted(&spec)
                && match spec.from {
                    CardZone::Library => true,
                    CardZone::Hand => spec.shown != card_model::HandShown::Revealed,
                    CardZone::Graveyard
                    | CardZone::Battlefield
                    | CardZone::Command
                    | CardZone::Exile => false,
                };
            if !hidden && (max == 0 || (min == max && max == pool.len())) {
                pool.truncate(max);
                let done = max == 0 || !spec.pick_one_at_a_time() || left <= 1;
                partial.extend(pool);
                if done {
                    chosen.push((p, core::mem::take(&mut partial)));
                    next += 1;
                }
                continue;
            }
            let kind = match (decider == p, library, spec.discard) {
                (_, true, false)
                    if !spec.search_also.is_empty() && matches!(spec.by, Chooser::Player(_)) =>
                {
                    ChoiceKind::SearchNamedCards { owner: p }
                }
                (true, true, _) => ChoiceKind::SearchLibrary,
                (true, false, true) => ChoiceKind::Discard,
                (true, false, false) => ChoiceKind::ChooseCards,
                // Another player's cards (D-117).
                (false, _, true) => ChoiceKind::DiscardFor { player: p },
                (false, _, false) => ChoiceKind::ChooseFrom {
                    owner: p,
                    zone: card_zone(spec.from),
                },
            };
            let options = pool
                .into_iter()
                .map(|card| OptionDesc::Card { card })
                .collect();
            // CR 724.2. Control starts after the searcher has
            // opted in. It changes who answers, not who searched.
            let (decider, kind) = if library
                && !blocked
                && decider == p
                && let Some(controller) = crate::players::search_controller(st, p)
            {
                (controller, ChoiceKind::ControlledSearch { owner: p })
            } else {
                (decider, kind)
            };
            self.work.push(Work::ChooseCards {
                spec,
                order,
                next,
                chosen,
                willing: false,
                partial,
                showing,
            });
            return Break(Pause::Ask(
                decider,
                kind,
                Primitive::PickN { min, max },
                options,
            ));
        }
        self.finish_card_choices(st, &spec, order, chosen, showing, &barred)
    }

    pub(super) fn resume_give_land(
        &mut self,
        input: &mut Option<Input>,
        owner: PlayerId,
        cards: Vec<ObjectId>,
    ) -> Progress {
        let gift = if let Some(answer) = input.take() {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!()
            };
            *card
        } else if let [card] = cards.as_slice() {
            *card
        } else {
            let options = cards
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::GiveLand { owner, cards });
            return Break(Pause::AskOne(
                owner,
                ChoiceKind::GiveLand {
                    player: self.controller,
                },
                options,
            ));
        };
        let moves = cards
            .into_iter()
            .map(|id| {
                let mut mv =
                    move_with_cause(id, CardDest::Battlefield { tapped: true }, MoveCause::Rule);
                if id == gift
                    && let Proposed::Move { controller, .. } = &mut mv
                {
                    *controller = Some(self.controller);
                }
                mv
            })
            .collect();
        self.queue_moves(moves);
        Continue(())
    }

    /// Apply completed choices in order, respecting the original
    /// search permissions and the order of reveals, moves and shuffles.
    fn finish_card_choices(
        &mut self,
        st: &mut GameState,
        spec: &ChooseSpec,
        order: Vec<PlayerId>,
        mut chosen: Vec<(PlayerId, Vec<ObjectId>)>,
        showing: Vec<ObjectId>,
        barred: &[PlayerId],
    ) -> Progress {
        // D-1596, D-2478. The incoming group scoped the choice.
        // Record only actual arrivals for subsequent instructions,
        // including an empty group when the player declined.
        if among_noted(spec)
            && let Some(noting) = self.noting.as_mut()
            && let Some(zone) = match (spec.from, spec.to) {
                (CardZone::Graveyard, CardDest::Exile) => Some(Zone::Exile),
                (CardZone::Exile, CardDest::Battlefield { .. }) => Some(Zone::Battlefield),
                _ => None,
            }
        {
            noting.only_to = Some(zone);
            self.noted.clear();
        }
        // D-2506. Capture only hand origins before the moves.
        if let Some(Work::DrawForHandExiles { cards, .. }) = self.work.last_mut() {
            cards.extend(
                chosen
                    .iter()
                    .flat_map(|(_, ids)| ids.iter())
                    .filter_map(|&id| {
                        let o = st.object(id);
                        (o.zone == Zone::Hand).then_some(o.card_instance)
                    }),
            );
        }
        // Everyone has chosen. Last of all (work is done last-pushed first),
        // the hand cards shown stop being so (CR 701.20a).
        if !showing.is_empty() {
            self.work.push(Work::EndShown { cards: showing });
        }
        // CR 609.3. An independent shuffle still happens after
        // a mandatory, prohibited search. Never treat this as
        // an actual search or a failed find.
        let players: Vec<PlayerId> = if !barred.is_empty() && spec.shuffle && !spec.optional {
            order.into_iter().filter(|&p| st.in_game(p)).collect()
        } else {
            chosen.iter().map(|(p, _)| *p).collect()
        };
        // CR 701.23a: what each search found (D-090 part 2) — told to the
        // player who searched.
        if spec.from == CardZone::Library && !among_noted(spec) {
            for (owner, cards) in &chosen {
                if !barred.contains(owner)
                    && let Some(player) = spec.by.player_for(*owner)
                {
                    st.emit(Event::SearchFound {
                        player,
                        cards: cards.clone(),
                    });
                }
            }
        }
        if spec.reveal {
            for (player, cards) in &chosen {
                if !cards.is_empty() {
                    st.emit(Event::Revealed {
                        player: *player,
                        cards: cards.clone(),
                    });
                }
            }
        }
        // A single search can span several zones. Replace a
        // find before the ordinary move, order or "stay" step,
        // retaining the player even on a miss for the shuffle.
        let mut found = Vec::new();
        if spec.from == CardZone::Library && !among_noted(spec) {
            for (owner, cards) in &mut chosen {
                if !cards.is_empty()
                    && !barred.contains(owner)
                    && (spec.by == Chooser::Owner || spec.by == Chooser::Player(*owner))
                    && !crate::players::search_grants(st, *owner).is_empty()
                {
                    found.extend(cards.drain(..).map(|id| (*owner, id)));
                }
            }
        }
        let redirect = (!found.is_empty()).then(|| Work::GrantSearch {
            found,
            granted: Vec::new(),
        });
        if spec.selection == Some(card_model::CardSelectionRule::GiveOneLand) {
            // A replacement that exiles the found cards leaves
            // nothing to distribute. The final shuffle still happens.
            if let Some((owner, cards)) = chosen.pop()
                && !cards.is_empty()
            {
                self.work.push(Work::GiveLand { owner, cards });
            }
            self.work.extend(redirect);
            return Continue(());
        }
        // Found and left where they are, for the instructions after this one.
        if spec.to == CardDest::Stay {
            if self.noting.is_some() {
                for &object in chosen.iter().flat_map(|(_, cards)| cards) {
                    self.noted.push(NotedCard {
                        object,
                        at: st.object(object).zone,
                        findable: true,
                        before: Some(chars(st, object)),
                        was_source: false,
                    });
                }
            }
            if spec.shuffle {
                self.work.push(Work::Shuffle { players });
            }
            // D-1118. Only after the private decision and
            // reveal, and only if the find wasn't replaced.
            let split = match spec.selection {
                Some(card_model::CardSelectionRule::DividePair) => Some(PileStep::PairOpponent),
                Some(card_model::CardSelectionRule::DivideDistinctLands(n)) => {
                    Some(PileStep::DivideLands(n))
                }
                Some(card_model::CardSelectionRule::DivideDistinct(n)) => {
                    Some(PileStep::DivideOpponent(n))
                }
                _ => None,
            };
            if let Some(step) = split
                && let Some((_, mut cards)) = chosen.pop()
                && !cards.is_empty()
                && (step != PileStep::PairOpponent || cards.len() == 2)
            {
                cards.sort_by(|a, b| (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b)));
                self.work.push(Work::Piles { cards, step });
            }
            self.work.extend(redirect);
            return Continue(());
        }
        let to_library = matches!(spec.to, CardDest::LibraryTop | CardDest::LibraryBottom);
        let within = to_library && spec.from == CardZone::Library;
        // Work is done last-pushed first. CR 701.24b: "search, shuffle, then
        // put the card on top" shuffles before the found cards are placed;
        // otherwise the shuffle comes after the cards have left.
        if spec.shuffle && !within {
            self.work.push(Work::Shuffle {
                players: players.clone(),
            });
        }
        let hand_if = match spec.selection {
            Some(card_model::CardSelectionRule::HandIfControl(kind)) => Some(kind),
            _ => None,
        };
        let below = match spec.selection {
            Some(card_model::CardSelectionRule::LibraryBelow(n)) => Some(n),
            _ => None,
        };
        let mut kept = Vec::new();
        // A shuffle into the library moves the chosen
        // cards as a batch. Nobody orders them.
        if to_library && (within || !spec.shuffle) {
            for (player, cards) in chosen.into_iter().rev() {
                if !cards.is_empty() {
                    if within && spec.shuffle {
                        kept.extend_from_slice(&cards);
                        if below.is_some() || hand_if.is_some() {
                            continue;
                        }
                    }
                    // "Put them on top of that player's library in any order":
                    // the player who chose them orders them.
                    let by = match spec.by {
                        Chooser::Player(c) => c,
                        _ => player,
                    };
                    self.work.push(Work::Place {
                        player,
                        by,
                        cards,
                        to: spec.to,
                        random: spec.by == Chooser::Random,
                        ordered: false,
                    });
                }
            }
        } else if matches!(
            spec.selection,
            Some(
                card_model::CardSelectionRule::HandOrGraveyard
                    | card_model::CardSelectionRule::HandOrArtifact
            )
        ) {
            // D-1574. A replaced find leaves no choice.
            if let Some(card) = chosen.into_iter().flat_map(|(_, cards)| cards).next() {
                self.work.push(Work::FoundDestination {
                    card,
                    revealed: spec.reveal,
                    artifact: spec.selection == Some(card_model::CardSelectionRule::HandOrArtifact),
                });
            }
        } else if spec.discard {
            // CR 701.9a: discarded, by their owner (all at once, CR 101.4).
            let moves: Vec<Proposed> = chosen
                .into_iter()
                .flat_map(|(_, cards)| cards)
                .map(|o| {
                    Proposed::moving(
                        o,
                        Zone::Graveyard,
                        MoveCause::EffectDiscard {
                            revealed: spec.shown == card_model::HandShown::Revealed,
                        },
                    )
                })
                .collect();
            if !moves.is_empty() {
                let apply = self.apply(st, moves);
                return Break(Pause::push(apply));
            }
        } else {
            // CR 508.4. Remember a specified defender even
            // if that player has already left the game.
            // CR 608.2h. Test the chosen card in hand, before
            // offering entry replacements or choosing a defender.
            let to = match spec.selection {
                Some(card_model::CardSelectionRule::AttackIfType(kind))
                    if chosen
                        .iter()
                        .flat_map(|(_, cards)| cards)
                        .next()
                        .is_some_and(|id| !chars(st, *id).is(kind)) =>
                {
                    CardDest::Battlefield { tapped: false }
                }
                _ => spec.to,
            };
            let cause = match to {
                CardDest::AttackDefenderOrWalker => {
                    chosen.first().map_or(MoveCause::Rule, |(player, _)| {
                        MoveCause::EnterAgainstDefenderOrWalker(*player)
                    })
                }
                CardDest::BattlefieldAttacking { fixed_defender } => {
                    self.attacking_entry_cause(fixed_defender)
                }
                _ if spec.selection
                    == Some(card_model::CardSelectionRule::ExileUntilSourceLeaves) =>
                {
                    MoveCause::ExileUntilSourceLeaves(self.source)
                }
                _ if spec.exile_face_down => MoveCause::ExileFaceDown,
                _ if spec.from == CardZone::Hand && spec.to == CardDest::Exile => {
                    self.restart_link(st).unwrap_or(MoveCause::Rule)
                }
                _ => MoveCause::Rule,
            };
            // D-1397. Only a successful find can supply
            // the new Equipment, after entry and before shuffle.
            if spec.selection == Some(card_model::CardSelectionRule::AttachEquipmentAfterEntry)
                && let Some(card) = chosen.iter().flat_map(|(_, cards)| cards).next()
            {
                self.work
                    .push(Work::RequireEquipmentHost(st.object(*card).card_instance));
            }
            // All at once (CR 101.4).
            self.queue_moves(chosen
                                .into_iter()
                                .flat_map(|(_, cards)| cards)
                                .map(|o| {
                                    let mut mv = move_with_cause(o, to, cause);
                                    if spec.gain_control
                                        && let Proposed::Move { controller, .. } = &mut mv
                                    {
                                        *controller = Some(self.controller);
                                    }
                                    if matches!(spec.selection, Some(card_model::CardSelectionRule::AttachToSource | card_model::CardSelectionRule::DistinctAuraWithinEnteringManaValue))
                                        && st
                                            .objects
                                            .get(&self.source)
                                            .is_some_and(|o| o.zone == Zone::Battlefield)
                                        && let Proposed::Move { attach_to, .. } = &mut mv
                                    {
                                        *attach_to = Some(Target::Object(self.source));
                                    }
                                    mv
                                })
                                .collect());
        }
        if spec.shuffle && within {
            self.work.push(Work::ShuffleSearch {
                players,
                found: kept,
                below,
                hand_if,
            });
        }
        self.work.extend(redirect);
        Continue(())
    }
}
