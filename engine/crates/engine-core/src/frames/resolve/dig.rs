//! CR 401, 608.2h. Fix counts and destinations for looks and reveals
//! before choices are offered.

use super::*;

pub(super) struct DigUntilPlan {
    pub(super) who: PlayerRef,
    pub(super) until: Vec<Selector>,
    pub(super) share_target_type: bool,
    pub(super) share_dying_creature_type: bool,
    pub(super) gain_control: bool,
    pub(super) count: Amount,
    pub(super) on_decline: Option<CardDest>,
    pub(super) found_to: CardDest,
    pub(super) rest_to: CardDest,
    pub(super) rest_random: bool,
    pub(super) shuffle: bool,
}

pub(super) struct PrivateDigPlan {
    pub(super) library: PlayerRef,
    pub(super) source_controller: bool,
    pub(super) count: Amount,
    pub(super) choose_one: bool,
    pub(super) choose_multiple: Option<u32>,
    pub(super) rest_to_graveyard: bool,
    pub(super) ordered_bottom: bool,
    pub(super) permission: card_model::ExilePlay,
}

pub(super) struct DigPlan {
    pub(super) attach_equipment: bool,
    pub(super) entry_counters: Option<card_model::EntryCounterBonus>,
    pub(super) who: PlayerRef,
    pub(super) count: Amount,
    pub(super) reveal: bool,
    pub(super) take: Take,
    pub(super) cards: Vec<Selector>,
    pub(super) to: CardDest,
    pub(super) reveal_taken: bool,
    pub(super) rest: CardDest,
    pub(super) rest_random: bool,
}

impl ResolveFrame {
    /// CR 608.2c, 701.20a, 701.24d. Complete this iteration before
    /// reading the library again, including when nothing is found.
    pub(super) fn reveal_creature_for(&mut self, st: &mut GameState, player: PlayerId) {
        let (revealed, found) = Self::reveal_until(st, player, 1, |st, card| {
            chars(st, card).is(CardType::Creature)
        });
        self.work.push(Work::Shuffle {
            players: vec![player],
        });
        if !found.is_empty() {
            self.work.push(Work::RevealedForEntry(revealed));
            self.work.push(Work::Place {
                player,
                by: player,
                cards: found,
                to: CardDest::Battlefield { tapped: false },
                random: false,
                ordered: false,
            });
        }
    }

    pub(super) fn eval_dig_until(
        &mut self,
        st: &mut GameState,
        k: usize,
        DigUntilPlan {
            who,
            until,
            share_target_type,
            share_dying_creature_type,
            gain_control,
            count,
            on_decline,
            found_to,
            rest_to,
            rest_random,
            shuffle,
        }: DigUntilPlan,
    ) -> Vec<Proposed> {
        let until = self.fix_mana_values(st, k, until);
        // CR 608.2h, 205.2b. Keep the full set of card types,
        // including kindred, even if the target was destroyed.
        let departed = if share_dying_creature_type {
            let Some(subject) = self.subject_chars(st) else {
                return Vec::new();
            };
            Some(subject)
        } else {
            None
        };
        let shared = if share_target_type {
            let Some(t) = self.target_known(k, 0) else {
                return Vec::new();
            };
            Some(t.chars.card_types.clone())
        } else {
            None
        };
        let n = self.amount(st, k, &count);
        if n == 0 {
            return Vec::new();
        }
        let players = self.players_apnap(st, k, who);
        // Last pushed is done first: the first player's cards first.
        for p in players.into_iter().rev() {
            let (revealed, found) = Self::reveal_until(st, p, n, |st, c| {
                until
                    .iter()
                    .any(|s| crate::targeting::card_matches(st, c, s))
                    && departed
                        .as_ref()
                        .is_none_or(|last| chars(st, c).shares_creature_type(last))
                    && shared.as_ref().is_none_or(|types| {
                        let card = chars(st, c);
                        card.is_permanent_type() && types.iter().any(|ty| card.is(*ty))
                    })
            });
            if revealed.is_empty() {
                continue;
            }
            if shuffle {
                self.work.push(Work::Shuffle { players: vec![p] });
            }
            let controller = self.controller;
            let under_control = |id| {
                let mut mv = move_to(id, found_to);
                if let Proposed::Move { controller: by, .. } = &mut mv {
                    *by = Some(controller);
                }
                mv
            };
            if matches!(who, PlayerRef::Target(_)) && rest_to == CardDest::Graveyard {
                // CR 404.3, 608.2f. One batch. Order actual arrivals
                // after replacements without reporting a mill.
                if !st.config.decision_version.orders_all_arrivals() && revealed.len() > 1 {
                    self.work.push(Work::OrderMilled {
                        player: p,
                        cards: revealed
                            .iter()
                            .map(|&id| st.object(id).card_instance)
                            .collect(),
                    });
                }
                let moves = revealed
                    .into_iter()
                    .map(|id| {
                        if gain_control && found.contains(&id) {
                            under_control(id)
                        } else {
                            move_to(id, rest_to)
                        }
                    })
                    .collect();
                self.queue_moves(moves);
                continue;
            }
            // D-2563. Two instructions, unlike the single batch above.
            // Keep the reveal visible through the creature's entry and
            // the surviving remainder's move (CR 608.2c, 701.20a).
            if gain_control {
                self.work.push(Work::RevealedForEntry(revealed.clone()));
            }
            // D-1779. Keep the public reveal visible through
            // entry and its defender choice, even if the card
            // cannot enter and stays in the library.
            let entering_attack =
                matches!(found_to, CardDest::BattlefieldAttacking { .. }).then(|| revealed.clone());
            // D-1364. Work::Place drops cards that left the library.
            // Keep declined matches with the randomized remainder
            // unless a single-card offer explicitly sends it to hand.
            let rest = if on_decline == Some(rest_to) {
                revealed
            } else {
                revealed
                    .into_iter()
                    .filter(|c| !found.contains(c))
                    .collect()
            };
            if !rest.is_empty() && rest_to != CardDest::Stay && !(on_decline.is_some() && shuffle) {
                self.work.push(Work::Place {
                    player: p,
                    by: p,
                    cards: rest,
                    to: rest_to,
                    random: rest_random,
                    ordered: false,
                });
            }
            if found.is_empty() {
                continue;
            }
            if let Some(cards) = entering_attack {
                self.work.push(Work::RevealedForEntry(cards));
            }
            if gain_control {
                self.queue_moves(found.into_iter().map(under_control).collect());
            } else if let Some(dest) = on_decline {
                self.work.push(Work::ChooseFound {
                    player: p,
                    found,
                    to: found_to,
                    decline_to_hand: dest == CardDest::Hand,
                });
            } else {
                self.work.push(Work::Place {
                    player: p,
                    by: p,
                    cards: found,
                    to: found_to,
                    random: false,
                    ordered: false,
                });
            }
        }
        Vec::new()
    }

    pub(super) fn eval_private_dig(
        &mut self,
        st: &mut GameState,
        k: usize,
        PrivateDigPlan {
            library,
            source_controller,
            count,
            choose_one,
            choose_multiple,
            rest_to_graveyard,
            ordered_bottom,
            permission,
        }: PrivateDigPlan,
    ) -> Vec<Proposed> {
        let Some(owner) = self.player(st, k, library) else {
            return Vec::new();
        };
        let player = if source_controller {
            let Some(p) = self.player(st, k, PlayerRef::TriggeringController) else {
                return Vec::new();
            };
            p
        } else {
            self.controller
        };
        let n = self.amount(st, k, &count);
        if n == 0 || !st.in_game(owner) {
            return Vec::new();
        }
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work
            .push(Work::GrantPrivatePlay { player, permission });
        self.work.push(Work::EndNote);
        if let Some(take) = choose_multiple.or(choose_one.then_some(1)) {
            self.work.push(Work::Dig {
                player: owner,
                chooser: player,
                n,
                spec: Box::new(DigSpec {
                    attach_equipment: false,
                    entry_counters: None,
                    hideaway: false,
                    private_exile: true,
                    reveal: false,
                    take: Take::Exactly(take),
                    cards: Vec::new(),
                    to: CardDest::Exile,
                    reveal_taken: false,
                    rest: if rest_to_graveyard {
                        CardDest::Graveyard
                    } else {
                        CardDest::LibraryBottom
                    },
                    rest_random: !rest_to_graveyard && !ordered_bottom,
                }),
                looking: Vec::new(),
            });
            Vec::new()
        } else {
            let cards = top_cards(st, owner, n);
            // CR 406.3. The controller sees these cards before the
            // exile. A replacement can still change that destination.
            if library == PlayerRef::You && !cards.is_empty() {
                st.emit(Event::LookedAt {
                    player,
                    cards: cards.clone(),
                });
            }
            cards
                .into_iter()
                .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::ExileFaceDown))
                .collect()
        }
    }

    pub(super) fn eval_hideaway(&mut self, n: u32) -> Vec<Proposed> {
        self.work.push(Work::Dig {
            player: self.controller,
            chooser: self.controller,
            n,
            spec: Box::new(DigSpec {
                attach_equipment: false,
                entry_counters: None,
                hideaway: true,
                private_exile: false,
                reveal: false,
                take: Take::Exactly(1),
                cards: Vec::new(),
                to: CardDest::Exile,
                reveal_taken: false,
                rest: CardDest::LibraryBottom,
                rest_random: true,
            }),
            looking: Vec::new(),
        });
        Vec::new()
    }

    pub(super) fn eval_dig(
        &mut self,
        st: &mut GameState,
        k: usize,
        DigPlan {
            attach_equipment,
            entry_counters,
            who,
            count,
            reveal,
            take,
            cards,
            to,
            reveal_taken,
            rest,
            rest_random,
        }: DigPlan,
    ) -> Vec<Proposed> {
        let n = self.amount(st, k, &count);
        let cards = self.fix_mana_values(st, k, cards);
        // CR 608.2h. Use the same game state for the size
        // of the look and the number of cards to take.
        let take = match take {
            Take::AllIfCastOutsideHand { ordinary } => {
                // CR 601.2a, 707.10. A stack copy has no cast event.
                let spell = st.object(self.source);
                if spell
                    .arrived
                    .cast
                    .is_some_and(|c| c.from != Zone::Hand || spell.owner != self.controller)
                {
                    Take::All
                } else {
                    Take::Exactly(ordinary)
                }
            }
            Take::Variable { number, optional } => {
                let chosen = self.amount(st, k, &number);
                if optional {
                    Take::UpTo(chosen)
                } else {
                    Take::Exactly(chosen)
                }
            }
            other => other,
        };
        let grouped = matches!(
            take,
            Take::OnePerKind | Take::OneOrBothAtX(_) | Take::TotalManaValue(_)
        );
        let spec = DigSpec {
            attach_equipment,
            entry_counters,
            hideaway: false,
            private_exile: false,
            reveal,
            take,
            cards,
            to,
            reveal_taken,
            rest,
            rest_random,
        };
        if grouped {
            let mut piles = Vec::new();
            for player in self.players_apnap(st, k, who) {
                let looking = top_cards(st, player, n);
                if looking.is_empty() || !st.in_game(player) {
                    continue;
                }
                st.emit(Event::LookedAtLibrary {
                    player,
                    count: looking.len() as u32,
                });
                if reveal {
                    st.emit(Event::Revealed {
                        player,
                        cards: looking.clone(),
                    });
                } else {
                    st.emit(Event::LookedAt {
                        player,
                        cards: looking.clone(),
                    });
                }
                piles.push(LibraryGroup {
                    player,
                    looking,
                    taken: Vec::new(),
                });
            }
            if !piles.is_empty() {
                self.work.push(Work::DigGroups {
                    piles,
                    player: 0,
                    category: 0,
                    spec: Box::new(spec),
                });
            }
            return Vec::new();
        }
        for player in self.players_apnap(st, k, who).into_iter().rev() {
            self.work.push(Work::Dig {
                player,
                // The effect's controller looks and chooses, whoever's library.
                chooser: self.controller,
                n,
                spec: Box::new(spec.clone()),
                looking: Vec::new(),
            });
        }
        Vec::new()
    }
}
