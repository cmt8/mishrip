//! CR 401, 608.2h. Reveal, mill and compare cards, including successive
//! looks whose results affect the next instruction.

use super::*;

impl ResolveFrame {
    pub(super) fn eval_repeat_reveal_loss(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        // CR 608.2c. Only the next pass is optional. Read
        // the mana value from just this pass and clear the
        // remembered card before asking again.
        if st.in_game(self.controller) && crate::players::library_top(st, self.controller).is_some()
        {
            let again = Effect::If {
                test: Condition::Compare {
                    amount: Amount::LibraryOf(PlayerRef::You),
                    cmp: card_model::Cmp::AtLeast,
                    n: 1,
                },
                then: Box::new(Effect::May(Box::new(Effect::RepeatRevealLoss))),
            };
            self.queue_effect(k, again);
            self.work.push(Work::ForgetNoted);
            let life = Effect::LoseLife {
                who: PlayerRef::You,
                amount: Amount::NotedTotal(Measure::ManaValue),
            };
            self.queue_effect(k, life);
            let top = Effect::Dig {
                attach_equipment: false,
                note_revealed: false,
                entry_counters: None,
                who: PlayerRef::You,
                count: Amount::Fixed(1),
                reveal: true,
                take: Take::All,
                cards: Vec::new(),
                to: CardDest::Hand,
                reveal_taken: false,
                // All cards are taken. Stay would ask for
                // a private-look acknowledgement.
                rest: CardDest::LibraryBottom,
                rest_random: false,
            };
            self.queue_effect(k, Effect::Note(Box::new(top)));
        }
        Vec::new()
    }

    pub(super) fn eval_exile_by_reveal(
        &mut self,
        st: &mut GameState,
        k: usize,
        comparison: card_model::RevealComparison,
    ) -> Vec<Proposed> {
        use card_model::RevealComparison::*;
        let Some(payment) = self
            .object
            .and_then(|o| st.stack_object(o))
            .and_then(|s| s.revealed_payment.as_deref())
        else {
            return Vec::new();
        };
        let reveal = payment
            .last
            .clone()
            .unwrap_or_else(|| crate::layers::chars(st, payment.card));
        let exile = |id| Proposed::moving(id, Zone::Exile, MoveCause::Rule);
        match comparison {
            TargetPowerAtMost => self
                .objs(st, k, ObjRef::Target(0))
                .into_iter()
                .filter(|&id| {
                    crate::layers::chars(st, id).power.unwrap_or(0) <= reveal.power.unwrap_or(0)
                })
                .map(exile)
                .collect(),
            CreatureOrPlaneswalkerManaValueLess => st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = crate::layers::chars(st, id);
                    (c.is(card_model::CardType::Creature)
                        || c.is(card_model::CardType::Planeswalker))
                        && c.mana_value() < reveal.mana_value()
                })
                .map(exile)
                .collect(),
        }
    }

    pub(super) fn eval_parley(
        &mut self,
        st: &mut GameState,
        k: usize,
        reward: card_model::ParleyReward,
    ) -> Vec<Proposed> {
        // CR 605.1a. The mandatory draws make an activated
        // version use the stack. Count only now.
        let mut n = 0;
        for player in st.apnap_order() {
            if let Some(id) = crate::players::library_top(st, player) {
                n += u32::from(!chars(st, id).is(CardType::Land));
                st.emit(Event::Revealed {
                    player,
                    cards: vec![id],
                });
            }
        }
        self.queue_effect(
            k,
            Effect::Draw {
                who: PlayerRef::Each,
                amount: Amount::Fixed(1),
            },
        );
        if n > 0 {
            self.queue_effect(k, reward.for_count(n));
        }
        Vec::new()
    }

    pub(super) fn eval_reveal_by_type(&mut self, st: &mut GameState, count: u32) -> Vec<Proposed> {
        let player = self.controller;
        let cards = top_cards(st, player, count);
        if !cards.is_empty() {
            st.emit(Event::Revealed {
                player,
                cards: cards.clone(),
            });
            let mut pending = Vec::new();
            for &id in &cards {
                for &kind in &chars(st, id).card_types {
                    if !pending.contains(&kind) {
                        pending.push(kind);
                    }
                }
            }
            pending.sort_unstable();
            pending.reverse();
            self.work.push(Work::RevealTypes {
                cards,
                pending,
                taken: Vec::new(),
            });
        }
        Vec::new()
    }

    pub(super) fn eval_reveal_pair(&mut self, st: &mut GameState, k: usize) -> Vec<Proposed> {
        let Some(opponent) = self.player(st, k, PlayerRef::Target(0)) else {
            return Vec::new();
        };
        let mut moves = Vec::new();
        let mut cards = Vec::new();
        for player in st.apnap_order() {
            if player != opponent && player != self.controller {
                continue;
            }
            if let Some(id) = top_cards(st, player, 1).first().copied() {
                cards.push(id);
                st.emit(Event::Revealed {
                    player,
                    cards: vec![id],
                });
                let amount = chars(st, id).mana_value();
                if amount > 0 {
                    let other = if player == opponent {
                        self.controller
                    } else {
                        opponent
                    };
                    moves.push(Proposed::LoseLife {
                        player: other,
                        amount,
                    });
                }
            }
        }
        if !cards.is_empty() {
            self.work.push(Work::TakeRevealedPair(cards));
        }
        moves
    }

    pub(super) fn eval_face_down_library_entry(
        &mut self,
        st: &mut GameState,
        count: u32,
        how: card_model::FaceDown,
    ) -> Vec<Proposed> {
        let Some(owner) = self.facts.player.filter(|p| st.in_game(*p)) else {
            return Vec::new();
        };
        if !st.in_game(self.controller) {
            return Vec::new();
        }
        // CR 708.3. Set all the characteristics before any as-enters
        // check. Propose one simultaneous move batch and restore
        // each card whose move was prevented.
        top_cards(st, owner, count)
            .into_iter()
            .map(|card| self.face_down_entry(st, self.controller, card, how))
            .collect()
    }

    /// CR 708.3. Set the face-down characteristics before evaluating
    /// entry replacements. Restore the card if its move is prevented.
    pub(super) fn face_down_entry(
        &mut self,
        st: &mut GameState,
        player: PlayerId,
        card: ObjectId,
        how: card_model::FaceDown,
    ) -> Proposed {
        self.work.push(Work::AfterManifest {
            player,
            card,
            looking: Vec::new(),
        });
        execute(st, GameAction::FaceDown { object: card, how });
        let mut mv = move_to(card, CardDest::Battlefield { tapped: false });
        if let Proposed::Move { controller, .. } = &mut mv {
            *controller = Some(player);
        }
        mv
    }

    /// CR 607.3, 701.62a. A copied entry can have exiled
    /// several cards. Each owner manifests dread just once.
    pub(super) fn eval_linked_owners_manifest(&mut self, st: &mut GameState) -> Vec<Proposed> {
        let owners: Vec<_> = st
            .linked_exile(self.source, self.card)
            .map(|id| st.object(id).owner)
            .collect();
        let order: Vec<_> = st
            .apnap_order()
            .into_iter()
            .filter(|p| owners.contains(p))
            .collect();
        match order.as_slice() {
            [] => {}
            &[player] => self.work.push(Work::Manifest {
                player,
                how: ManifestMode::Dread,
                remaining: 1,
                looking: Vec::new(),
            }),
            _ => {
                let piles = order
                    .iter()
                    .map(|&player| {
                        let cards = top_cards(st, player, 2);
                        if !cards.is_empty() {
                            st.emit(Event::LookedAtLibrary {
                                player,
                                count: cards.len() as u32,
                            });
                            st.emit(Event::LookedAt {
                                player,
                                cards: cards.clone(),
                            });
                        }
                        (player, cards)
                    })
                    .collect();
                self.begin_player_choices(PlayerChoice::ManifestDread(piles), 1, order);
            }
        }
        Vec::new()
    }

    pub(super) fn eval_owners_choose_library_ends(
        &mut self,
        st: &mut GameState,
        sel: Selector,
    ) -> Vec<Proposed> {
        let objects = self.matching(st, &sel);
        if !objects.is_empty() {
            let groups = st
                .apnap_order()
                .into_iter()
                .filter_map(|p| {
                    let own: Vec<_> = objects
                        .iter()
                        .copied()
                        .filter(|&id| st.object(id).owner == p)
                        .collect();
                    (!own.is_empty()).then_some((p, own))
                })
                .collect();
            self.work.push(Work::ChooseLibraryEnds {
                groups,
                chosen: Vec::new(),
            });
        }
        Vec::new()
    }

    pub(super) fn eval_look_at(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        top: bool,
    ) -> Vec<Proposed> {
        if let Some(p) = self.player(st, k, who) {
            let cards = if top {
                top_cards(st, p, 1)
            } else {
                st.zones.hands[p.index()].clone()
            };
            if !cards.is_empty() {
                st.emit(Event::LookedAt {
                    player: self.controller,
                    cards: cards.clone(),
                });
                let hidden: Vec<_> = cards
                    .into_iter()
                    .filter(|id| !st.revealed_in_hand(*id))
                    .collect();
                if !hidden.is_empty() {
                    st.emit(Event::NoLongerRevealed { cards: hidden });
                }
            }
        }
        Vec::new()
    }

    pub(super) fn eval_reveal_spell(
        &mut self,
        st: &mut GameState,
        effect: Effect,
    ) -> Vec<Proposed> {
        let player = self.controller;
        let Some(card) = crate::players::library_top(st, player) else {
            return Vec::new();
        };
        st.emit(Event::Revealed {
            player,
            cards: vec![card],
        });
        self.work.push(Work::RevealedForEntry(vec![card]));
        if let Effect::RevealCreatureForLife = effect {
            let c = chars(st, card);
            if !c.is(card_model::CardType::Creature) {
                return Vec::new();
            }
            // CR 608.2c,h. Keep the card publicly revealed in the
            // library through both life changes and any replacements.
            self.work.push(Work::TakeRevealedCard(card));
            self.work.push(Work::RevealedPowerLoss {
                card,
                last_power: c.power.unwrap_or(0),
            });
            let amount = c.toughness.unwrap_or(0).max(0) as u32;
            return if amount > 0 {
                vec![Proposed::GainLife { player, amount }]
            } else {
                Vec::new()
            };
        }
        if let Effect::RevealTopForDraw(kind) = effect {
            // CR 121.1, 701.20a. The reveal never moves the
            // card. Only the subsequent draw can do so.
            return if chars(st, card).is(kind) {
                vec![Proposed::Draw { player }]
            } else {
                Vec::new()
            };
        }
        if let Some(id) = self.subject
            && st
                .stack_object(id)
                .is_some_and(|item| item.kind == StackKind::Spell)
            && chars(st, card).mana_value() == self.facts.spell_value(st, self.subject)
        {
            return counter_on_stack(st, id, CardDest::Graveyard, player, self.object);
        }
        Vec::new()
    }
}
