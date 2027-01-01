//! CR 603.7, 603.12. Bind delayed triggers and capture information
//! required by reflexive triggers.

use super::*;

pub(super) struct DelayedTriggerPlan {
    pub(super) ability: u16,
    pub(super) window: card_model::DelayWindow,
    pub(super) player: Option<PlayerRef>,
    pub(super) amount: Option<Amount>,
    pub(super) objects: Option<ObjRef>,
    pub(super) one: bool,
    pub(super) every_time: bool,
}

impl ResolveFrame {
    /// CR 118.12a, 608.2h. Ask once for all tokens from this creation.
    /// Departures are already in the event amount. Check live values at
    /// resolution, including copies that changed their model since entry.
    pub(super) fn eval_sacrifice_unless_energy(
        &mut self,
        st: &GameState,
        k: usize,
    ) -> Vec<Proposed> {
        let Some(trigger) = self.object.and_then(|id| st.stack_object(id)) else {
            return Vec::new();
        };
        let mut energy = self.facts.amount;
        for &id in &trigger.remembered {
            if let Some(o) = st.objects.get(&id) {
                let value = if o.zone == Zone::PhasedOut {
                    crate::copy::base(st, id, o.face, o.last_controller).mana_value()
                } else {
                    chars(st, id).mana_value()
                };
                energy = energy.saturating_add(value);
            }
        }
        self.work.push(Work::Pay {
            k,
            player: self.controller,
            cost: Box::new(card_model::Cost {
                energy,
                ..Default::default()
            }),
            paid: Box::new(Effect::Seq(Vec::new())),
            unpaid: Box::new(Effect::SacrificeIt {
                what: ObjRef::Noted,
            }),
        });
        Vec::new()
    }

    /// CR 603.12a. Each occurrence produces an independent
    /// pending trigger with its own target choices.
    pub(super) fn reflexive_triggers(&mut self, k: usize, ability: u16, n: u32) {
        for _ in 0..n {
            self.queue_effect(
                k,
                Effect::DelayedTrigger {
                    ability,
                    window: card_model::DelayWindow::Reflexive,
                    player: None,
                    amount: None,
                    objects: None,
                    one: false,
                    every_time: false,
                },
            );
        }
    }

    pub(super) fn eval_reflexive_counter(
        &mut self,
        st: &mut GameState,
        k: usize,
        ability: u16,
        kind: card_model::CounterKind,
    ) -> Vec<Proposed> {
        let Some(source) = st
            .objects
            .get(&self.source)
            .filter(|o| o.zone == Zone::Battlefield)
        else {
            return Vec::new();
        };
        self.work.push(Work::CounterTriggers {
            k,
            ability,
            kind,
            before: source.counters_of(kind),
        });
        vec![Proposed::PutCounters {
            from_effect: true,
            by: Some(self.controller),
            object: self.source,
            kind,
            count: 1,
        }]
    }

    pub(super) fn eval_delayed_trigger(
        &mut self,
        st: &mut GameState,
        k: usize,
        DelayedTriggerPlan {
            ability,
            window,
            player,
            amount,
            objects,
            one,
            every_time,
        }: DelayedTriggerPlan,
    ) -> Vec<Proposed> {
        let turn = st.turn.turn_number;
        let facts = crate::triggers::EventFacts {
            player: player.and_then(|p| self.player(st, k, p)),
            amount: amount.as_ref().map_or(0, |a| self.amount(st, k, a)),
            ..crate::triggers::EventFacts::default()
        };
        let ability = card_model::AbilityId::granted(self.card, ability);
        // CR 603.7e: the source of a granted ability is the card
        // that had it. Its text can come from a different card.
        let source_card = self
            .object
            .and_then(|id| st.stack_object(id))
            .and_then(|top| match &top.kind {
                StackKind::Ability { source_card, .. } => Some(*source_card),
                StackKind::Spell => None,
            })
            .unwrap_or(self.card);
        // CR 603.12: a reflexive triggered ability is reached only where what it
        // waits for has just happened ("you may pay {3}. When you do, …"): it
        // triggers now, and goes on the stack the next time a player would
        // receive priority (603.3) — after this resolution — with its targets
        // chosen then. What it refers to is fixed now (603.7c): "that creature"
        // of this ability's event, the player or amount it remembers.
        if matches!(
            window,
            card_model::DelayWindow::Reflexive | card_model::DelayWindow::ReflexiveEquipment
        ) {
            let mut remembered: Vec<ObjectId> =
                objects.map_or_else(Vec::new, |r| self.objs(st, k, r));
            if window == card_model::DelayWindow::ReflexiveEquipment {
                remembered.retain(|&id| {
                    st.object(id).zone == Zone::Battlefield
                        && chars(st, id).has_subtype("Equipment")
                });
            }
            if (player.is_some() && facts.player.is_none())
                || (objects.is_some() && remembered.is_empty())
            {
                return Vec::new();
            }
            // CR 701.47c. Follow the chosen Army rather
            // than the parent ability's event subject. The
            // normal subject path records its LKI if it leaves.
            let amassed = matches!(st.catalog.ability(ability), card_model::AbilityDef::Triggered {
                        body: card_model::Body::Effect(mode), ..
                    } if matches!(mode.targets.as_slice(), [card_model::TargetFilter::CreatureAtMostArmyPower { .. }])
                        || matches!(mode.effect,Effect::DealDamage { amount: Amount::AmassedPower, .. }));
            // CR 603.12, 400.7e. When the source itself was
            // sacrificed, "another" excludes that graveyard object.
            let sacrificed = self.noted.iter().find(|n| {
                self.subject.is_none()
                    && n.was_source
                    && n.at == Zone::Graveyard
                    && st
                        .objects
                        .get(&n.object)
                        .is_some_and(|o| o.zone == Zone::Graveyard)
            });
            let t = crate::triggers::PendingTrigger {
                token_group: Vec::new(),
                controller: self.controller,
                source: self.source,
                source_card,
                ability,
                // As it is now: it goes on the stack after this resolution, when a
                // spell that made it is gone, or a source this resolution goes on
                // to move (CR 113.7a). (The source itself is read while it exists.)
                source_lki: self.source_chars(st),
                subject: if amassed {
                    remembered.first().copied()
                } else {
                    self.subject.or(sacrificed.map(|_| self.source))
                },
                subject_lki: if amassed {
                    None
                } else {
                    self.subject_lki
                        .clone()
                        .or_else(|| sacrificed.and_then(|n| n.before.clone()))
                },
                facts: crate::triggers::EventFacts {
                    moved: sacrificed.map(|n| n.object).or(self.facts.moved),
                    player: facts.player.or(self.facts.player),
                    amount: if amount.is_some() {
                        facts.amount
                    } else {
                        self.facts.amount
                    },
                    // CR 107.3, 603.12. Make the calculated X public
                    // on the reflexive trigger before any responses.
                    entry_x: (matches!(
                        amount,
                        Some(Amount::NotedTotal(card_model::Measure::Toughness))
                    ) && facts.amount != 0)
                        .then_some(facts.amount),
                    aura_card: self.facts.aura_card,
                    ..crate::triggers::EventFacts::default()
                },
                remembered,
            };
            crate::triggers::queue_reflexive(st, t);
            return Vec::new();
        }
        // A "that player" who is gone: nothing for it to refer to.
        // Its objects, fixed now (CR 603.7c); about objects of which none is left,
        // it would do nothing.
        let mut remembered: Vec<ObjectId> = objects.map_or_else(Vec::new, |r| self.objs(st, k, r));
        // D-1534. The exiled model shares the resolution's note.
        // Only the tokens that entered belong to this delayed ability.
        if matches!(st.catalog.ability(ability), AbilityDef::Triggered{
                    body:card_model::Body::Effect(mode), ..
                } if mode.effect.exile_tokens_unless_bearer())
        {
            remembered.retain(|id| {
                st.objects
                    .get(id)
                    .is_some_and(|o| o.zone == Zone::Battlefield && o.is_token)
            });
        }
        // D-700, D-1246. If no token entered, no
        // departure of that token can ever occur.
        if matches!(
            st.catalog.ability(ability),
            AbilityDef::Triggered {
                when: card_model::Trigger::Leaves(card_model::ObjFilter::Remembered),
                ..
            }
        ) && !remembered.iter().any(|&id| {
            st.objects
                .get(&id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        }) {
            return Vec::new();
        }
        // D-614, D-971. These end-step triggers are
        // unconditional even if the group was empty.
        // D-1287. An unconditional group return triggers even
        // when no nontoken creatures were exiled.
        let group_return = !one
            && objects == Some(ObjRef::Noted)
            && matches!(
                st.catalog.ability(ability),
                AbilityDef::Triggered {
                    body: Body::Effect(card_model::Mode {
                        effect: Effect::PutInto {
                            what: ObjRef::Noted,
                            to: CardDest::Battlefield { .. },
                            ..
                        },
                        ..
                    }),
                    ..
                }
            );
        // D-2492. The next end step still occurs even if the
        // particular card left before this trigger resolved.
        let delayed_arrival = objects == Some(ObjRef::TriggeringCard)
            && self
                .ability
                .is_some_and(|id| st.catalog.ability(id).delays_sacrifice_or_arrival());
        let empty_group = group_return
            || delayed_arrival
            || objects == Some(ObjRef::TargetedPermanents)
            || (!one
                && objects == Some(ObjRef::Noted)
                && st.catalog.ability(ability).discards_then_returns_hands())
            || matches!(
                st.catalog.ability(ability),
                AbilityDef::Triggered {
                    body: Body::Effect(card_model::Mode {
                        effect: Effect::ReturnWithTypeCounters
                            | Effect::DealDamage {
                                amount: Amount::PerCardStillExiled(_),
                                ..
                            },
                        ..
                    }),
                    ..
                }
            );
        // CR 400.7f, 603.7c. Both delayed Aura returns need
        // the original graveyard object. The end step still
        // occurs if a specified host failed to return.
        let returns_aura = matches!(
            st.catalog.ability(ability),
            AbilityDef::Triggered {
                body: Body::Effect(card_model::Mode {
                    effect: Effect::ReturnDepartedAura
                        | Effect::PutInto {
                            what: ObjRef::DepartedAura { .. },
                            ..
                        },
                    ..
                }),
                ..
            }
        );
        let facts = if returns_aura {
            crate::triggers::EventFacts {
                aura_card: self.facts.aura_card,
                ..facts
            }
        } else {
            facts
        };
        if (player.is_none() || facts.player.is_some())
            && (objects.is_none() || !remembered.is_empty() || empty_group || returns_aura)
        {
            let (from_turn, until_turn) = match window {
                card_model::DelayWindow::Next
                | card_model::DelayWindow::ThroughNextTurn
                | card_model::DelayWindow::UntilYourTurn
                | card_model::DelayWindow::ThisCombat
                | card_model::DelayWindow::Reflexive => (turn, None),
                card_model::DelayWindow::ReflexiveEquipment => {
                    unreachable!("handled as a reflexive trigger")
                }
                card_model::DelayWindow::ReflexiveSearch => {
                    unreachable!("handled by the search")
                }
                card_model::DelayWindow::PaidModes { .. }
                | card_model::DelayWindow::PaidX(_)
                | card_model::DelayWindow::CollectEvidenceX => {
                    unreachable!("handled as a payment")
                }
                card_model::DelayWindow::ReflexiveTokens { .. }
                | card_model::DelayWindow::ReflexiveCounter(_) => {
                    unreachable!("handled as a placement")
                }
                card_model::DelayWindow::ThisTurn => (turn, Some(turn)),
                card_model::DelayWindow::NextTurn => (turn + 1, Some(turn + 1)),
            };
            let delayed = crate::effects::Delayed {
                subject_lki: if st.catalog.ability(ability).copies_delayed_departure() {
                    self.subject_lki.clone().map(Box::new)
                } else {
                    None
                },
                through_next_turn_of: (window == card_model::DelayWindow::ThroughNextTurn)
                    .then_some(facts.player.unwrap_or(self.controller)),
                until_your_turn: window == card_model::DelayWindow::UntilYourTurn,
                until_end_of_combat: window == card_model::DelayWindow::ThisCombat,
                id: 0,
                ability,
                every_time,
                source: self.source,
                source_card,
                source_lki: self.source_chars(st),
                controller: self.controller,
                facts,
                from_turn,
                until_turn,
                objects: remembered,
            };
            if matches!(
                st.catalog.ability(ability),
                AbilityDef::Triggered {
                    when: card_model::Trigger::ChosenOpponentEndStep,
                    ..
                }
            ) {
                self.work
                    .push(Work::ChooseDelayedOpponent(Box::new(delayed)));
            } else {
                execute(st, GameAction::AddDelayed { delayed });
            }
        }
        Vec::new()
    }
}
