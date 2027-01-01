//! CR 400.7, 608.2c. Group moves, departures from the battlefield and the
//! objects affected by a zone change instruction.

use super::*;

pub(super) struct PutIntoPlan {
    pub(super) what: ObjRef,
    pub(super) to: CardDest,
    pub(super) shuffle: bool,
    pub(super) controller: Option<PlayerRef>,
    pub(super) counters: Vec<(card_model::CounterKind, u32)>,
    pub(super) transformed: bool,
    pub(super) below: u32,
    pub(super) entering: Vec<ContinuousEffect>,
}

pub(super) struct MoveAllPlan {
    pub(super) from: CardZone,
    pub(super) whose: PlayerRef,
    pub(super) cards: Vec<Selector>,
    pub(super) to: CardDest,
    pub(super) shuffle: bool,
    pub(super) random_bottom: bool,
    pub(super) controller: Option<PlayerRef>,
    pub(super) stat: Option<Box<card_model::StatComparison>>,
}

impl ResolveFrame {
    pub(super) fn eval_return_all_with_changes(
        &mut self,
        st: &mut GameState,
        k: usize,
        all_graveyards: bool,
        entering: Vec<ContinuousEffect>,
        counters: Option<(card_model::CounterKind, u32)>,
    ) -> Vec<Proposed> {
        let whose = if all_graveyards {
            PlayerRef::Each
        } else {
            PlayerRef::You
        };
        let cards = self
            .players_apnap(st, k, whose)
            .into_iter()
            .flat_map(|p| zone_cards(st, CardZone::Graveyard, p))
            .filter(|&id| {
                crate::copy::is_card(st.object(id))
                    && chars(st, id).is(card_model::CardType::Creature)
            })
            .collect();
        self.return_targets(cards, Some(self.controller), &entering, counters, false);
        Vec::new()
    }

    pub(super) fn eval_return_face_down(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
        how: card_model::FaceDown,
    ) -> Vec<Proposed> {
        let Some(card) = self
            .obj(st, k, what)
            .filter(|&id| st.object(id).zone == Zone::Graveyard)
        else {
            return Vec::new();
        };
        let player = st.object(card).owner;
        if !st.in_game(player) {
            return Vec::new();
        }
        // CR 708.3. Entry replacements see the face-down form.
        // Restore a card whose move is prevented.
        self.work.push(Work::AfterManifest {
            player,
            card,
            looking: Vec::new(),
        });
        execute(st, GameAction::FaceDown { object: card, how });
        vec![move_to(card, CardDest::Battlefield { tapped: false })]
    }

    pub(super) fn eval_destroy_matching(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: Vec<Selector>,
        attached_to_target: Option<u8>,
    ) -> Vec<Proposed> {
        let host = match attached_to_target {
            Some(i) => match self.target(st, k, TargetRef::Target(i)) {
                Some(Target::Object(id)) => Some(id),
                _ => return Vec::new(),
            },
            None => None,
        };
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| host.is_none() || st.object(id).attached_to == host)
            .filter(|&id| {
                let c = chars(st, id);
                what.iter().any(|s| {
                    crate::layers::matches(st, s, &c, st.object(id), self.source, self.controller)
                })
            })
            .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Destroy))
            .collect()
    }

    pub(super) fn eval_destroy_by_strength(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Effect,
    ) -> Vec<Proposed> {
        let (slot, weaker) = match effect {
            Effect::DestroyStronger { than } => (than, false),
            _ => (0, true),
        };
        let Some(id) = self.obj(st, k, ObjRef::Target(slot)) else {
            return Vec::new();
        };
        let Some(bound) = chars(st, id)
            .power
            .and_then(|p| p.checked_add(if weaker { -1 } else { 1 }))
        else {
            return Vec::new();
        };
        let filter = Selector {
            types: vec![CardType::Creature],
            power_min: (!weaker).then_some(bound),
            power_max: weaker.then_some(bound),
            ..Selector::default()
        };
        self.matching(st, &filter)
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Destroy))
            .collect()
    }

    pub(super) fn eval_remove_with_same_name(
        &mut self,
        st: &mut GameState,
        k: usize,
        other_type: Option<CardType>,
        action: card_model::SameNameAction,
    ) -> Vec<Proposed> {
        let Some(id) = self.obj(st, k, ObjRef::Target(0)) else {
            return Vec::new();
        };
        let target = chars(st, id);
        let battlefield = &st.zones.battlefield;
        let (pool, to, cause) = match action {
            card_model::SameNameAction::Destroy => {
                (battlefield, Zone::Graveyard, MoveCause::Destroy)
            }
            card_model::SameNameAction::ReturnToHand => (battlefield, Zone::Hand, MoveCause::Rule),
            card_model::SameNameAction::Exile
            | card_model::SameNameAction::ExileWithControllersTokens => {
                (battlefield, Zone::Exile, MoveCause::Rule)
            }
            card_model::SameNameAction::Recover => (
                &st.zones.graveyards[self.controller.index()],
                Zone::Hand,
                MoveCause::Rule,
            ),
            card_model::SameNameAction::ReanimateTapped => (
                &st.zones.graveyards[self.controller.index()],
                Zone::Battlefield,
                MoveCause::Rule,
            ),
        };
        let matching = pool.iter().copied().filter(|&other| {
            if other == id {
                return true;
            }
            let c = chars(st, other);
            // CR 201.2, 608.2b (2026-11-06). The first
            // permanent alone is targeted. Check peers
            // before performing any of the moves.
            target.shares_name(&c)
                && other_type.is_none_or(|ty| c.is(ty))
                && (action != card_model::SameNameAction::ExileWithControllersTokens
                    || (st.object(other).is_token && c.controller == target.controller))
        });
        if to == Zone::Battlefield {
            // CR 201.2a, 608.2b. Peers are not targets. Include
            // namesakes that entered the graveyard while paying.
            let cards = matching
                .filter(|&id| {
                    crate::copy::is_card(st.object(id)) && chars(st, id).is_permanent_type()
                })
                .collect();
            self.return_targets(cards, Some(self.controller), &[], None, true);
            Vec::new()
        } else {
            matching
                .map(|object| Proposed::moving(object, to, cause))
                .collect()
        }
    }

    pub(super) fn eval_exile_then_protect(
        &mut self,
        st: &mut GameState,
        k: usize,
        affected: Selector,
    ) -> Vec<Proposed> {
        // CR 608.2h. The target's last battlefield colors include
        // copy and layer 5 effects. Select recipients after exile.
        let Some(id) = self.obj(st, k, ObjRef::Target(0)) else {
            return Vec::new();
        };
        let colors = chars(st, id).colors;
        if !colors.is_empty() {
            let protection = colors
                .into_iter()
                .map(|color| Keyword::Protection(card_model::Quality::Color(color)))
                .collect();
            self.queue_effect(
                k,
                Effect::ApplyAll {
                    affected,
                    effects: vec![ContinuousEffect::AddKeywords(protection)],
                    until_end_of_turn: true,
                },
            );
        }
        vec![Proposed::moving(id, Zone::Exile, MoveCause::Rule)]
    }

    pub(super) fn eval_exile(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
    ) -> Vec<Proposed> {
        let cause = if let Some(link) = self.restart_link(st) {
            link
        } else if let Some(ability) = self.ability
            && !ability.granted
            && ability.gained_from.is_none()
            && matches!(what,ObjRef::Target(slot) if matches!(self.filters[k].get(slot as usize),
                        Some(TargetFilter::CardInGraveyard{..})))
            && st.catalog.get(ability.card).abilities.iter().any(|a| {
                matches!(a,AbilityDef::Static{effects,..} if effects.iter().any(|e|
                            matches!(e,ContinuousEffect::GainLinkedActivated(_))))
            })
        {
            MoveCause::LinkedExile {
                source: self.source,
                ability,
            }
        } else {
            MoveCause::Rule
        };
        self.objs(st, k, what)
            .into_iter()
            .map(|o| Proposed::moving(o, Zone::Exile, cause))
            .collect()
    }

    pub(super) fn eval_return_from_exile_and_draw(
        &mut self,
        st: &mut GameState,
        k: usize,
        kind: card_model::CounterKind,
    ) -> Vec<Proposed> {
        // CR 608.2h. Lock in X before the card leaves exile, including
        // if the move or the incoming counters are replaced.
        let Some(card) = st
            .objects
            .get(&self.source)
            .filter(|o| o.zone == Zone::Exile)
        else {
            return Vec::new();
        };
        let count = card.counters_of(kind);
        if count != 0 {
            self.queue_effect(
                k,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(count),
                },
            );
        }
        let mut mv = Proposed::moving(self.source, Zone::Battlefield, MoveCause::Rule);
        if let Proposed::Move {
            controller,
            counters,
            ..
        } = &mut mv
        {
            *controller = Some(self.controller);
            if count != 0 {
                counters.push((card_model::CounterKind::PlusOne, count));
            }
        }
        vec![mv]
    }

    /// D-2184, D-2258. CR 400.7j. A cost or an earlier instruction
    /// already exiled this card. Put the counters on that new object
    /// before checking whether it already has suspend.
    pub(super) fn suspend_exiled_card(&mut self, st: &mut GameState, id: ObjectId, time: u32) {
        if st.object(id).zone != Zone::Exile {
            return;
        }
        self.work
            .push(Work::GrantSuspend(st.object(id).card_instance));
        // As for MoveCause::Suspend, this card in exile is neither
        // a permanent nor already suspended.
        execute(
            st,
            GameAction::PutCounters {
                object: id,
                kind: card_model::CounterKind::TIME,
                n: time,
            },
        );
    }

    pub(super) fn eval_exile_with_suspend(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
        time: u32,
        counter: bool,
    ) -> Vec<Proposed> {
        let object = if what == ObjRef::Triggering {
            self.subject.filter(|&id| {
                st.stack_object(id)
                    .is_some_and(|s| s.kind == StackKind::Spell)
            })
        } else {
            self.obj(st, k, what)
        };
        let Some(id) = object else {
            return Vec::new();
        };
        if what == ObjRef::Noted {
            self.suspend_exiled_card(st, id, time);
            return Vec::new();
        }
        let mut moves = if counter {
            counter_on_stack(st, id, CardDest::Exile, self.controller, self.object)
        } else {
            vec![Proposed::moving(id, Zone::Exile, MoveCause::Rule)]
        };
        if let [Proposed::Move { counters, .. }] = moves.as_mut_slice() {
            counters.push((card_model::CounterKind::TIME, time));
            self.work
                .push(Work::GrantSuspend(st.object(id).card_instance));
        }
        moves
    }

    pub(super) fn eval_this_spell_to_transformed(
        &mut self,
        st: &mut GameState,
        k: usize,
        counter: card_model::CounterKind,
    ) -> Vec<Proposed> {
        // CR 608.2c,n. Complete both instructions before
        // priority. Only the new exile object may return.
        let spell = self.object.expect("resolving spell");
        if st.stack_object(spell).is_none() {
            return Vec::new();
        }
        if !st.object(spell).spell_copy {
            self.noted.clear();
            self.noting = Some(Noting {
                tokens_from: st.next_card_instance,
                only_to: Some(Zone::Exile),
                follow_actual: false,
                count_permanents: false,
            });
            self.queue_effect(
                k,
                Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    controller: None,
                    shuffle: false,
                    counters: vec![(counter, 1)],
                    transformed: true,
                    below: 0,
                    entering: Vec::new(),
                },
            );
            self.work.push(Work::EndNote);
        }
        st.emit(Event::Resolved { spell });
        vec![Proposed::moving(spell, Zone::Exile, MoveCause::Resolve)]
    }

    pub(super) fn eval_put_into(
        &mut self,
        st: &mut GameState,
        k: usize,
        PutIntoPlan {
            what,
            to,
            shuffle,
            controller,
            counters,
            transformed,
            below,
            entering,
        }: PutIntoPlan,
    ) -> Vec<Proposed> {
        let mut objs = self.objs(st, k, what);
        if what == ObjRef::ThisCard && matches!(to, CardDest::BattlefieldAttacking { .. }) {
            // D-1784. “From your graveyard” refers to the
            // controller of this ability, even for a copy.
            objs.retain(|id| {
                st.object(*id).zone == Zone::Graveyard && st.object(*id).owner == self.controller
            });
        }
        if shuffle && what == ObjRef::DiscardedCard {
            // CR 109.5, 701.24c. "Your graveyard" and
            // "your library" refer to this ability's controller.
            // Even a missing card leaves the shuffle in place.
            objs.retain(|&id| st.object(id).owner == self.controller);
            self.work.push(Work::Shuffle {
                players: vec![self.controller],
            });
            return objs.into_iter().map(|id| move_to(id, to)).collect();
        }
        if what == ObjRef::Noted
            && matches!(to, CardDest::Graveyard | CardDest::Battlefield { .. })
            && self
                .noting
                .as_ref()
                .is_some_and(|n| n.only_to == Some(card_dest(to).0))
        {
            // The group to move is now fixed. Note only its
            // arrivals, after all replacements (CR 614.6).
            self.noted.clear();
        }
        let onto = matches!(
            to,
            CardDest::Battlefield { .. } | CardDest::BattlefieldAttacking { .. }
        );
        let controller = match controller {
            Some(who) if onto => {
                // CR 800.4b (2026-11-06): the designated player
                // left the game. The card remains where it is.
                let Some(player) = self.player(st, k, who) else {
                    return Vec::new();
                };
                Some(player)
            }
            _ => None,
        };
        // CR 401.4: "second from the top" and the like — each owner's own library.
        if below > 0 && to == CardDest::LibraryTop {
            let moves = objs
                .into_iter()
                .map(|o| {
                    let mut mv = move_to(o, to);
                    if let Proposed::Move { position, .. } = &mut mv {
                        *position = crate::zones::LibraryPosition::Beneath(below);
                    }
                    mv
                })
                .collect::<Vec<_>>();
            if !moves.is_empty() {
                self.queue_moves(moves);
            }
            return Vec::new();
        }
        if (onto && (transformed || controller.is_some() || !entering.is_empty()))
            || (onto || to == CardDest::Exile) && !counters.is_empty()
        {
            // "… under your control", "… with a +1/+1 counter on it", "… transformed":
            // all at once; the counters and the face are part of the move (CR 122.6,
            // 712.11a).
            let moves = objs
                .into_iter()
                .filter_map(|o| {
                    // CR 712.11a–b: a card that isn't double-faced, or whose other
                    // face is an instant or sorcery, stays where it is.
                    let face = match transformed {
                        true => Some(back_face_to_enter(st, o)?),
                        false => None,
                    };
                    // D-1872. Entry counters belong to the same
                    // move that asks for a defender after entry.
                    let mut mv = if transformed
                        && what == ObjRef::Noted
                        && let Some(activation) = self.object
                        && st
                            .stack
                            .iter()
                            .any(|so| so.id == activation && !so.crafted_with.is_empty())
                    {
                        move_with_cause(o, to, MoveCause::Crafted(activation))
                    } else if let CardDest::BattlefieldAttacking { fixed_defender } = to {
                        move_with_cause(o, to, self.attacking_entry_cause(fixed_defender))
                    } else {
                        move_to(o, to)
                    };
                    if let Proposed::Move {
                        controller: c,
                        counters: cs,
                        face: f,
                        entering: entry,
                        ..
                    } = &mut mv
                    {
                        if !entering.is_empty() {
                            *entry = Some(Box::new(crate::effects::EnteringEffect {
                                copiable: Vec::new(),
                                temporary: Vec::new(),
                                emblems: Vec::new(),
                                player_links: Vec::new(),
                                text_change: None,
                                controller: self.controller,
                                source: self.source,
                                card: self.card,
                                effects: entering.clone(),
                            }));
                        }
                        *c = controller;
                        cs.extend(counters.iter().copied());
                        if let Some(face) = face {
                            *f = face;
                        }
                    }
                    Some(mv)
                })
                .collect::<Vec<_>>();
            if !moves.is_empty() {
                self.queue_moves(moves);
            }
            return Vec::new();
        }
        // Each owner's cards to that owner's zone (CR 400.3), in APNAP order.
        let order = st.apnap_order();
        let mut owners: Vec<PlayerId> = objs.iter().map(|&o| st.object(o).owner).collect();
        owners.sort_by_key(|p| order.iter().position(|q| q == p));
        owners.dedup();
        // D-588, D-1666. CR 701.24c. The specific card may have
        // left its graveyard in response. Its owner remains
        // known and still shuffles the library.
        if shuffle
            && matches!(what, ObjRef::ThisCard | ObjRef::TriggeringCard)
            && owners.is_empty()
            && self.subject == Some(self.source)
            && let Some(owner) = self.facts.player.filter(|p| st.in_game(*p))
        {
            owners.push(owner);
        }
        // D-2467. The controller and the player dealt damage
        // can both differ from the departed source's owner.
        if shuffle
            && what == ObjRef::This
            && owners.is_empty()
            && let Some(owner) = self.facts.source_owner.filter(|p| st.in_game(*p))
        {
            owners.push(owner);
        }
        // CR 701.24c: "shuffle it into its owner's library" shuffles that library
        // whatever becomes of the object on the way.
        if shuffle && !owners.is_empty() {
            self.work.push(Work::Shuffle {
                players: owners.clone(),
            });
        }
        for owner in owners.into_iter().rev() {
            self.work.push(Work::Place {
                player: owner,
                by: owner,
                cards: objs
                    .iter()
                    .copied()
                    .filter(|&o| st.object(o).owner == owner)
                    .collect(),
                to,
                random: false,
                // CR 701.24a. Components shuffled into the library
                // have no relative order for the owner to choose.
                ordered: shuffle && what == ObjRef::TriggeringCard && objs.len() > 1,
            });
        }
        Vec::new()
    }

    fn stat_filter<'s>(
        &self,
        st: &'s GameState,
        k: usize,
        stat: Option<&card_model::StatComparison>,
    ) -> impl Fn(ObjectId) -> bool + use<'s> {
        // CR 608.2h, 107.1b. Read the count just once. Compare
        // final characteristics as signed values, including below zero.
        let limit = stat.map(|test| {
            (
                test.stat,
                test.relation,
                i64::from(self.amount(st, k, &test.count)),
            )
        });
        move |id| {
            limit.is_none_or(|(stat, relation, n)| {
                let c = chars(st, id);
                let actual = match stat {
                    card_model::CreatureStat::Power => c.power,
                    card_model::CreatureStat::Toughness => c.toughness,
                };
                actual.is_some_and(|value| match relation {
                    card_model::StatRelation::AtMost => i64::from(value) <= n,
                    card_model::StatRelation::LessThan => i64::from(value) < n,
                    card_model::StatRelation::GreaterThan => i64::from(value) > n,
                })
            })
        }
    }

    pub(super) fn destroy_creatures_by_stat(
        &self,
        st: &GameState,
        k: usize,
        test: &card_model::StatComparison,
    ) -> Vec<Proposed> {
        let qualifies = self.stat_filter(st, k, Some(test));
        let creatures = Selector {
            types: vec![CardType::Creature],
            ..Selector::default()
        };
        self.matching(st, &creatures)
            .into_iter()
            .filter(|&id| qualifies(id))
            .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Destroy))
            .collect()
    }

    pub(super) fn eval_move_all(
        &mut self,
        st: &mut GameState,
        k: usize,
        MoveAllPlan {
            from,
            whose,
            cards,
            to,
            shuffle,
            random_bottom,
            controller,
            stat,
        }: MoveAllPlan,
    ) -> Vec<Proposed> {
        let cards = self.fix_mana_values(st, k, cards);
        let qualifies = self.stat_filter(st, k, stat.as_deref());
        // "Under your control": the controller of what enters (CR 110.2a).
        let under = controller.and_then(|p| self.player(st, k, p));
        let players = self.players_apnap(st, k, whose);
        let mut found: Vec<ObjectId> = Vec::new();
        for &p in &players {
            found.extend(
                zone_cards(st, from, p)
                    .into_iter()
                    .filter(|&id| self.fits(st, id, &cards) && qualifies(id)),
            );
        }
        // D-633. CR 401.4. Only the hand's owner sees this order.
        if from == CardZone::Hand
            && to == CardDest::LibraryBottom
            && !shuffle
            && !random_bottom
            && let [player] = players.as_slice()
        {
            self.work.push(Work::Place {
                player: *player,
                by: *player,
                cards: found,
                to,
                random: false,
                ordered: false,
            });
            return Vec::new();
        }
        // Permanents in timestamp order whoever controls them.
        if from == CardZone::Battlefield {
            found.sort_by_key(|id| st.zones.battlefield.iter().position(|b| b == id));
            // D-1736. Public moves precede the owners' private orders.
            if matches!(to, CardDest::LibraryTop | CardDest::LibraryBottom)
                && !shuffle
                && !random_bottom
            {
                self.put_library_group(st, found, to, 0);
                return Vec::new();
            }
        }
        // CR 401.4. Apply moves in public order and then
        // randomize only those actually reaching the library.
        if random_bottom && found.len() > 1 {
            self.work.push(Work::RandomBottom {
                library: Some(st.object(found[0]).owner),
                cards: found
                    .iter()
                    .map(|&id| st.object(id).card_instance)
                    .collect(),
            });
        }
        if shuffle {
            self.work.push(Work::Shuffle { players });
        }
        self.queue_moves(
            found
                .into_iter()
                .map(|o| {
                    let mut mv = move_to(o, to);
                    if let (Proposed::Move { controller, .. }, Some(p)) = (&mut mv, under) {
                        *controller = Some(p);
                    }
                    mv
                })
                .collect(),
        );
        Vec::new()
    }
}
