//! CR 608.2b,h. Resolve player and object references, target legality
//! and last known information for the original objects.

use super::*;

impl ResolveFrame {
    pub(super) fn battlefield_context<'s>(
        &'s self,
        st: &'s GameState,
    ) -> crate::layers::BattlefieldContext<'s> {
        crate::layers::BattlefieldContext {
            player: self.facts.player,
            attacker: self.subject,
            last_source: self.last_source(st),
        }
    }

    /// D-119: the one object a condition is about — the object itself while it is still
    /// where the effect expects it, else what is known of it as it last existed there (CR
    /// 608.2h, 113.7a); nothing for an illegal target (CR 608.2b) or a player.
    pub(super) fn seen(&self, st: &GameState, k: usize, r: ObjRef) -> Option<Seen> {
        match r {
            ObjRef::Target(i) => {
                if let Some(t) = self.target_known(k, i) {
                    // Kept up to date while it is where it was targeted (`note_targets`).
                    let here = TargetInfo::now(st, t.object).is_some_and(|n| n.spell == t.spell);
                    return Some(if here {
                        Seen::Live(t.object)
                    } else {
                        Seen::Known {
                            id: t.object,
                            chars: (*t.chars).clone(),
                            owner: t.owner,
                        }
                    });
                }
                // A card in a graveyard or in exile: while it is still the legal target.
                match self.target(st, k, TargetRef::Target(i))? {
                    Target::Object(id) => Some(Seen::Live(id)),
                    Target::Player(_) => None,
                }
            }
            ObjRef::This if st.still_there(self.source) => Some(Seen::Live(self.source)),
            ObjRef::This => self.source_chars(st).map(|c| Seen::Known {
                id: self.source,
                owner: c.controller,
                chars: c,
            }),
            ObjRef::Triggering => match self.subject {
                Some(id) if st.still_there(id) => Some(Seen::Live(id)),
                Some(id) => self.subject_chars(st).map(|c| Seen::Known {
                    id,
                    owner: c.controller,
                    chars: c,
                }),
                None => None,
            },
            // D-1447. The return must have happened. If a replacement
            // changed the destination there is no permanent to test.
            ObjRef::Noted => match self.findable_noted(st).as_slice() {
                [id] => Some(Seen::Live(*id)),
                _ => None,
            },
            // D-1704. The source can use last known information
            // but the equipped creature must still be there.
            ObjRef::Host => self.obj(st, k, r).map(Seen::Live),
            // Not compiled (card-db refuses them in such a condition).
            ObjRef::ThisCard
            | ObjRef::DepartedAura { .. }
            | ObjRef::TriggeringCard
            | ObjRef::DiscardedCard
            | ObjRef::EventGraveyardCard
            | ObjRef::Combatants { .. }
            | ObjRef::Grantor
            | ObjRef::TargetedPermanents
            | ObjRef::TargetedGraveyardCards
            | ObjRef::LinkedCreatures => None,
        }
    }

    pub(super) fn acting_permanent(
        &self,
        st: &GameState,
        k: usize,
        what: ObjRef,
    ) -> Option<ActingPermanent> {
        // An illegal target tells us nothing (CR 608.2b). A
        // remembered card must actually have reached the field.
        if what == ObjRef::Noted {
            self.obj(st, k, what)
                .filter(|id| st.object(*id).zone == Zone::Battlefield)
                .map(|id| ActingPermanent::live(st, id))
        } else {
            self.seen(st, k, what).map(|seen| match seen {
                Seen::Live(object) => ActingPermanent::live(st, object),
                Seen::Known { id, chars, .. } => ActingPermanent {
                    object: id,
                    last: Box::new(chars),
                },
            })
        }
    }

    /// CR 608.2b. Resolve this group against the legal targets
    /// recorded at the start of resolution.
    pub(super) fn targeted_permanents(&self, st: &GameState, k: usize) -> Vec<ObjectId> {
        self.targeted_objects_in(st, k, Zone::Battlefield)
    }

    fn targeted_objects_in(&self, st: &GameState, k: usize, zone: Zone) -> Vec<ObjectId> {
        (0..self.targets[k].len())
            .filter_map(|i| match self.target_at(st, k, i)? {
                Target::Object(o) if st.still_there(o) && st.object(o).zone == zone => Some(o),
                _ => None,
            })
            .collect()
    }

    /// One unpartitioned player group. Check each target separately.
    pub(super) fn targeted_players(&self, st: &GameState, k: usize) -> Vec<PlayerId> {
        (0..self.targets[k].len())
            .filter_map(|i| match self.target_at(st, k, i)? {
                Target::Player(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    pub(super) fn players_apnap(&self, st: &GameState, k: usize, r: PlayerRef) -> Vec<PlayerId> {
        let who = self.players(st, k, r);
        st.apnap_order()
            .into_iter()
            .filter(|p| who.contains(p))
            .collect()
    }

    pub(super) fn target(&self, st: &GameState, k: usize, r: TargetRef) -> Option<Target> {
        let TargetRef::Target(i) = r else {
            return None;
        };
        self.target_at(st, k, i as usize)
    }

    // D-192. Printed references use a small slot number, but a variable
    // group can hold an arbitrary number of chosen targets.
    pub(super) fn target_at(&self, st: &GameState, k: usize, i: usize) -> Option<Target> {
        let chosen = self.target_gaps.index(k, i)?;
        let t = *self.targets.get(k)?.get(chosen)?;
        // CR 608.2b: test legality as resolution begins. The recorded
        // result for a permanent still on the battlefield is final, even
        // if an earlier instruction gave it shroud or removed flying.
        // A permanent that left and came back has a new id (CR 400.7).
        if let Target::Object(id) = t
            && let Some(known) = self.target_info.get(k).and_then(|v| v.get(i))
            && st
                .objects
                .get(&id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            return known
                .as_ref()
                .is_some_and(|info| !info.spell && info.object == id)
                .then_some(t);
        }
        is_legal(
            st,
            &self.filters[k][i],
            t,
            self.controller,
            self.object,
            self.ability_source(st),
        )
        .then_some(t)
    }

    /// CR 508.5. Keep the identity even if an effect only needs
    /// information about a defender who has left the game.
    pub(super) fn current_or_last_defender(&self, st: &GameState) -> Option<PlayerId> {
        st.combat
            .as_ref()
            .and_then(|combat| combat.defending_player(self.source))
            .or(self.facts.player)
    }

    /// The players an effect applies to (none if a targeted player is no longer legal).
    pub(super) fn players(&self, st: &GameState, k: usize, r: PlayerRef) -> Vec<PlayerId> {
        match r {
            PlayerRef::DefendingPlayer => self
                .current_or_last_defender(st)
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::Active => st
                .in_game(st.turn.active)
                .then_some(st.turn.active)
                .into_iter()
                .collect(),
            PlayerRef::You => st
                .in_game(self.controller)
                .then_some(self.controller)
                .into_iter()
                .collect(),
            PlayerRef::TargetOrController(i) => match self.target(st, k, TargetRef::Target(i)) {
                Some(Target::Player(p)) if st.in_game(p) => vec![p],
                _ => self.players(st, k, PlayerRef::ControllerOf(i)),
            },
            PlayerRef::Target(i) => match self.target(st, k, TargetRef::Target(i)) {
                Some(Target::Player(p)) => vec![p],
                _ => Vec::new(),
            },
            // In turn order from the controller (CR 101.4); the effects are simultaneous.
            PlayerRef::EachOpponent => st.opponents(self.controller),
            // CR 701.9, 108.3, 400.3. A discard is from its owner's
            // hand. A replacement can change the destination, even to
            // a hidden zone. We only need the player's identity.
            PlayerRef::OpponentsWithoutDiscard => st
                .opponents(self.controller)
                .into_iter()
                .filter(|p| {
                    !self
                        .noted
                        .iter()
                        .any(|n| st.objects.get(&n.object).is_some_and(|o| o.owner == *p))
                })
                .collect(),
            PlayerRef::EmptyHandOpponents => st
                .opponents(self.controller)
                .into_iter()
                .filter(|p| st.zones.hands[p.index()].is_empty())
                .collect(),
            // CR 608.2h. Use the recorded recipient even if they have since
            // left the game. The other opponents are determined now.
            PlayerRef::OtherOpponents => match self.facts.player {
                Some(hit) => st
                    .opponents(self.controller)
                    .into_iter()
                    .filter(|&p| p != hit)
                    .collect(),
                None => Vec::new(),
            },
            PlayerRef::SourceController => self
                .source_chars(st)
                .map(|c| c.controller)
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::AuraPlayer => self
                .source_chars(st)
                .and_then(|c| c.attached_player)
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::ExceptCaster | PlayerRef::ExceptDepartedOwner => match self.facts.player {
                Some(except) => st
                    .apnap_order()
                    .into_iter()
                    .filter(|&p| p != except)
                    .collect(),
                None => Vec::new(),
            },
            PlayerRef::Each => st.apnap_order(),
            PlayerRef::OpponentsOfDepartedController => {
                let Some(subject) = self.subject_chars(st) else {
                    return Vec::new();
                };
                st.apnap_order()
                    .into_iter()
                    .filter(|p| *p != subject.controller)
                    .collect()
            }
            // CR 608.2h (2026-11-06). The subject can still be a
            // spell. A departed spell already has its last known data.
            PlayerRef::TriggeringController => self
                .subject
                .and_then(|id| st.stack_object(id))
                .filter(|object| !object.is_ability())
                .map(|spell| spell.controller)
                .or_else(|| self.subject_chars(st).map(|c| c.controller))
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::OtherChosenPlayer => self
                .facts
                .source_chosen_player
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::ChosenAtEntry => self
                .chosen
                .iter()
                .find_map(|choice| match choice {
                    card_model::Chosen::Player(seat) => Some(PlayerId(*seat)),
                    _ => None,
                })
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::GiftRecipient => st
                .stack_object(self.source)
                .and_then(|s| match s.optional {
                    Some(card_model::OptionalCostKind::Gift(seat)) => Some(PlayerId(seat)),
                    _ => None,
                })
                // CR 702.174b. An entry trigger keeps its recipient
                // after the spell and even the permanent have left.
                .or(self.facts.player)
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::AttackingEnchantedPlayer => st
                .apnap_order()
                .into_iter()
                .filter(|&p| {
                    p != self.controller
                        && st.combat.as_ref().is_some_and(|combat| {
                            combat.attackers.iter().any(|a| {
                                Some(a.defender) == self.facts.player
                                    && a.attacks_player()
                                    && chars(st, a.attacker).controller == p
                            })
                        })
                })
                .collect(),
            // CR 608.2h, 121.2c. Select recipients once before the
            // first draw or simultaneous token creation events.
            PlayerRef::ArtifactOrEnchantmentControllers
            | PlayerRef::FewestCreatureControllers
            | PlayerRef::ControllersWithMinimumPower(_) => {
                let fewest = r == PlayerRef::FewestCreatureControllers;
                let players = st.apnap_order();
                let mut counts = vec![0usize; st.num_players()];
                let view = crate::layers::view(st);
                for id in &st.zones.battlefield {
                    let c = &view[id];
                    let matches = if let PlayerRef::ControllersWithMinimumPower(n) = r {
                        c.is(CardType::Creature) && c.power.is_some_and(|p| p >= n)
                    } else if fewest {
                        c.is(CardType::Creature)
                    } else {
                        c.is(CardType::Artifact) || c.is(CardType::Enchantment)
                    };
                    if matches {
                        counts[c.controller.index()] += 1;
                    }
                }
                let least = players.iter().map(|p| counts[p.index()]).min();
                players
                    .into_iter()
                    .filter(|p| {
                        if fewest {
                            Some(counts[p.index()]) == least
                        } else {
                            counts[p.index()] > 0
                        }
                    })
                    .collect()
            }
            PlayerRef::AttackedBySourceThisTurn => st
                .apnap_order()
                .into_iter()
                .filter(|&p| st.player(p).attacked_by_this_turn.contains(&self.source))
                .collect(),
            PlayerRef::TargetedPlayers => self.targeted_players(st, k),
            PlayerRef::YouAndAttackedPlayers => st
                .apnap_order()
                .into_iter()
                .filter(|p| {
                    *p == self.controller
                        || self
                            .facts
                            .attacked_players
                            .is_some_and(|mask| p.0 < 8 && mask & (1 << p.0) != 0)
                })
                .collect(),
            PlayerRef::YouAndTriggeringPlayer => st
                .apnap_order()
                .into_iter()
                .filter(|p| *p == self.controller || Some(*p) == self.facts.player)
                .collect(),
            PlayerRef::SourceOwner
            | PlayerRef::TriggeringPlayer
            | PlayerRef::EnteringOwner
            | PlayerRef::DepartedOwner => self
                .facts
                .player
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            // The controller or owner of the targeted spell or permanent — as it last
            // existed, if it is gone by now (CR 608.2h). A player who has left the game
            // is no one an effect can apply to.
            PlayerRef::ControllerOf(i) => self
                .target_known(k, i)
                .map(|t| t.controller)
                .or_else(|| {
                    self.ability_targets
                        .iter()
                        .find(|&&(mode, slot, _)| mode == k && slot == i as usize)
                        .and_then(|&(_, _, id)| st.stack_with_lki(id))
                        .map(|(ability, _)| ability.controller)
                })
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            PlayerRef::OwnerOf(i) => self
                .target_known(k, i)
                .map(|t| t.owner)
                .filter(|p| st.in_game(*p))
                .into_iter()
                .collect(),
            // Who controls "those cards" (as each is now on the battlefield, or last was
            // before it moved, CR 608.2h) — or who controls none of them. APNAP order.
            PlayerRef::NotedControllers | PlayerRef::NotNotedControllers => {
                let controllers: Vec<PlayerId> = self
                    .noted
                    .iter()
                    .filter_map(|n| self.noted_chars(st, n))
                    .map(|c| c.controller)
                    .collect();
                let want = r == PlayerRef::NotedControllers;
                st.apnap_order()
                    .into_iter()
                    .filter(|p| controllers.contains(p) == want)
                    .collect()
            }
        }
    }

    /// What is known about target slot `i` of the `k`-th mode (nothing if it was illegal
    /// as resolution began, CR 608.2b).
    pub(super) fn target_known(&self, k: usize, i: u8) -> Option<&TargetInfo> {
        self.target_info.get(k)?.get(i as usize)?.as_ref()
    }

    /// CR 608.2h: bring what is known about each target up to date while it is still the
    /// object that was targeted, where it was targeted. Done before every step of the
    /// resolution, so that a target that has just left is known as it last existed.
    pub(super) fn note_targets(&mut self, st: &GameState) {
        for known in self.target_info.iter_mut().flatten().flatten() {
            if let Some(now) = TargetInfo::now(st, known.object)
                && now.spell == known.spell
            {
                *known = now;
            }
        }
    }

    /// The one player an effect applies to (effects that can't be spread over several).
    pub(super) fn player(&self, st: &GameState, k: usize, r: PlayerRef) -> Option<PlayerId> {
        self.players(st, k, r).into_iter().next()
    }

    /// Who picks (D-117): `None` if the effect names a player who isn't there (an illegal
    /// target): then nobody picks and nothing happens.
    pub(super) fn chooser(
        &self,
        st: &GameState,
        k: usize,
        by: card_model::Picker,
    ) -> Option<Chooser> {
        Some(match by {
            card_model::Picker::Owner => Chooser::Owner,
            card_model::Picker::Random => Chooser::Random,
            card_model::Picker::DefendingPlayer => {
                Chooser::Player(self.player(st, k, PlayerRef::DefendingPlayer)?)
            }
            card_model::Picker::Player(r) => Chooser::Player(self.player(st, k, r)?),
        })
    }

    /// An object the effect refers to, if it's still where the effect expects it.
    pub(super) fn obj(&self, st: &GameState, k: usize, r: ObjRef) -> Option<ObjectId> {
        match r {
            ObjRef::Target(i) => match self.target(st, k, TargetRef::Target(i))? {
                Target::Object(o) => Some(o),
                Target::Player(_) => None,
            },
            ObjRef::Grantor => {
                let id = ObjectId(self.ability?.gained_from?);
                st.objects
                    .get(&id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                    .then_some(id)
            }
            ObjRef::This => st
                .objects
                .get(&self.source)
                .is_some_and(|o| o.zone == Zone::Battlefield)
                .then_some(self.source),
            // "This card", off the battlefield: while it is still the same object there
            // (CR 400.7). (A phased-out permanent is no card off the battlefield, CR 702.26d.)
            ObjRef::ThisCard => {
                // CR 400.7k. A cycling trigger can still see a card
                // that madness just put into its owner's graveyard.
                let card = self.this_card(st);
                st.objects
                    .get(&card)
                    .is_some_and(|o| {
                        !matches!(o.zone, Zone::Battlefield | Zone::Stack | Zone::PhasedOut)
                    })
                    .then_some(card)
            }
            // D-446. Event::Discarded names the new object. Only
            // declining madness can supply a later identity (400.7k).
            // D-834. A sacrifice has the old permanent as subject and
            // the new card in moved. Its destination matters here.
            ObjRef::DiscardedCard | ObjRef::EventGraveyardCard => {
                self.facts.moved.or(self.subject).filter(|id| {
                    st.objects
                        .get(id)
                        .is_some_and(|o| o.zone == Zone::Graveyard)
                })
            }
            // The card the triggering permanent became, while it is still in the zone it
            // went to (CR 400.7: anywhere else it is a different object).
            ObjRef::TriggeringCard => self.facts.moved.filter(|id| {
                st.objects.get(id).is_some_and(|o| {
                    matches!(o.zone, Zone::Graveyard | Zone::Exile | Zone::Command)
                })
            }),
            // CR 301.5f, 303.4m, 113.7a, 608.2h (2026-11-06). Ask the source
            // now, or as it last existed if it left (even to pay for this ability).
            // The host itself must still be that permanent (CR 400.7).
            ObjRef::Host => self.source_chars(st)?.attached_to.filter(|id| {
                st.objects
                    .get(id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            }),
            // CR 400.7f (2026-11-06): only this exact graveyard object.
            ObjRef::DepartedAura { owned } => self.facts.aura_card.filter(|id| {
                st.objects.get(id).is_some_and(|o| {
                    o.zone == Zone::Graveyard && (!owned || o.owner == self.controller)
                })
            }),
            // "It": only while it is still the object that triggered this (CR 400.7).
            ObjRef::Triggering => self.subject.filter(|id| {
                st.objects
                    .get(id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            }),
            ObjRef::Noted => self.findable_noted(st).first().copied(),
            // These sets are handled by objs().
            ObjRef::Combatants { .. }
            | ObjRef::LinkedCreatures
            | ObjRef::TargetedPermanents
            | ObjRef::TargetedGraveyardCards => None,
        }
    }

    /// Every object `r` stands for: "those cards" can be several.
    pub(super) fn objs(&self, st: &GameState, k: usize, r: ObjRef) -> Vec<ObjectId> {
        match r {
            ObjRef::Noted => self.findable_noted(st),
            // CR 713.8c, 731.3c. Include all cards the creature became
            // that are still in the graveyard. A noncreature component
            // can be exiled, but cannot pay a creature-card cost.
            ObjRef::EventGraveyardCard
                if self.ability.is_some_and(|a| {
                    let trigger = st.catalog.ability(a);
                    trigger.tracks_cards_for_death_exile()
                }) =>
            {
                self.obj(st, k, r)
                    .into_iter()
                    .chain(self.findable_noted(st))
                    .filter(|&id| {
                        st.object(id).zone == Zone::Graveyard && crate::copy::is_card(st.object(id))
                    })
                    .collect()
            }
            // CR 400.7e, 713.8c, 731.3c. Check each component separately.
            ObjRef::TriggeringCard
                if self.ability.is_some_and(|a| {
                    let ability = st.catalog.ability(a);
                    ability.returns_departure_to_hand()
                        || ability.delays_sacrifice_or_arrival()
                        || ability.puts_death_components_in_library()
                }) =>
            {
                self.obj(st, k, r)
                    .into_iter()
                    .chain(self.findable_noted(st))
                    .filter(|&id| {
                        matches!(st.object(id).zone, Zone::Graveyard | Zone::Exile)
                            && crate::copy::is_card(st.object(id))
                    })
                    .collect()
            }
            // D-1449. Include only cards still in the graveyard. A
            // legal proposal may still be replaced during the move.
            ObjRef::TriggeringCard
                if self
                    .ability
                    .is_some_and(|a| st.catalog.ability(a).returns_death_components()) =>
            {
                self.obj(st, k, r)
                    .into_iter()
                    .chain(self.findable_noted(st))
                    .filter(|&id| {
                        let o = st.object(id);
                        o.zone == Zone::Graveyard
                            && crate::copy::is_card(o)
                            && chars(st, id).is_permanent_type()
                            && can_enter_under(st, id, None, Some(self.controller))
                    })
                    .collect()
            }
            ObjRef::TargetedPermanents => self.targeted_permanents(st, k),
            ObjRef::TargetedGraveyardCards => self.targeted_objects_in(st, k, Zone::Graveyard),
            ObjRef::Combatants { blockers } => self.matching(
                st,
                &Selector {
                    types: alloc::vec![card_model::CardType::Creature],
                    attacking: Some(true),
                    // Both true is the attack-or-block predicate.
                    blocking: blockers.then_some(true),
                    ..Selector::default()
                },
            ),
            ObjRef::LinkedCreatures => st
                .linked_exile(self.source, self.card)
                .filter(|&id| {
                    st.object(id).face_down.is_none()
                        && chars(st, id).is(card_model::CardType::Creature)
                })
                .collect(),
            other => self.obj(st, k, other).into_iter().collect(),
        }
    }

    /// CR 701.27g. For a delayed trigger check since creation.
    /// Otherwise check since this ability went on the stack.
    pub(super) fn transformed_since(&self, st: &GameState, object: ObjectId) -> bool {
        object == self.source
            && self
                .object
                .and_then(|id| st.stack_object(id))
                .and_then(|so| so.facts.delayed_transforms.or(so.source_transforms))
                .is_some_and(|n| n != st.object(object).transforms)
    }

    /// For an ability: the object it is on ("another target …" is other than it).
    pub(super) fn ability_source(&self, st: &GameState) -> Option<ObjectId> {
        (self.object != Some(self.source)).then(|| self.this_card(st))
    }

    /// What "another" is other than (`triggers::this_card`): the source, or the card it
    /// became if this ability triggered on its leaving the battlefield.
    pub(super) fn this_card(&self, st: &GameState) -> ObjectId {
        crate::triggers::this_card(st, self.source, self.subject, self.facts.moved)
    }

    /// CR 400.7e, 603.6c. Only this cost refers to the source in the
    /// graveyard. The ability itself still has the original source.
    pub(super) fn payment_source(&self, st: &GameState, cost: &card_model::Cost) -> ObjectId {
        if cost.exiles_dying_source() {
            self.this_card(st)
        } else {
            self.source
        }
    }

    /// The source's current characteristics, or its last known ones (CR 608.2h, 113.7a).
    pub(super) fn source_chars(&self, st: &GameState) -> Option<Characteristics> {
        if st.still_there(self.source) {
            Some(chars(st, self.source))
        } else {
            // (One that phased out as this resolves: the stack object has it since, D-108.)
            self.last_source(st).cloned()
        }
    }

    pub(super) fn last_source<'s>(&'s self, st: &'s GameState) -> Option<&'s Characteristics> {
        self.source_lki.as_ref().or_else(|| {
            self.object
                .and_then(|o| st.stack_object(o))
                .and_then(|so| so.source_lki.as_ref())
        })
    }

    /// CR 608.2h. Compare spell types on the stack, including
    /// a chosen Adventure, or as the spell last existed there.
    /// Only a live spell can move again.
    pub(super) fn subject_spell_types(
        &self,
        st: &GameState,
    ) -> Option<(Option<ObjectId>, Vec<CardType>)> {
        let id = self.subject?;
        if st
            .stack_object(id)
            .is_some_and(|so| so.kind == StackKind::Spell)
        {
            Some((Some(id), chars(st, id).card_types))
        } else {
            Some((None, self.subject_chars(st)?.card_types))
        }
    }

    /// A trigger's or station ability's subject as it is now, or last was.
    pub(super) fn subject_chars(&self, st: &GameState) -> Option<Characteristics> {
        match self.subject {
            Some(id)
                if st
                    .objects
                    .get(&id)
                    .is_some_and(|o| o.zone == Zone::Battlefield) =>
            {
                Some(chars(st, id))
            }
            _ => self.subject_lki.clone().or_else(|| {
                self.object
                    .and_then(|o| st.stack_object(o))
                    .and_then(|so| so.subject_lki.clone())
            }),
        }
    }
}
