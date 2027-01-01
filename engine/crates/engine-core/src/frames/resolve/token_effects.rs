//! CR 111, 508.4, 707.2. Create tokens and determine which attacking
//! assignments and copy exceptions apply.

use super::*;

pub(super) struct CopyPermanentPlan {
    pub(super) what: card_model::CopyWhat,
    pub(super) count: Amount,
    pub(super) except: Vec<card_model::CopyExcept>,
    pub(super) gains: Vec<Keyword>,
    pub(super) tapped: bool,
    pub(super) attacking: bool,
}

pub(super) struct CopyMatchingPlan {
    pub(super) affected: Selector,
    pub(super) target: Option<u8>,
    pub(super) optional: bool,
    pub(super) exclude_target: bool,
    pub(super) except: Vec<card_model::CopyExcept>,
    pub(super) until_end_of_turn: bool,
}

pub(super) struct BecomeCopyPlan {
    pub(super) recipient: Option<u8>,
    pub(super) what: ObjRef,
    pub(super) except: Vec<card_model::CopyExcept>,
    pub(super) keep_ability: bool,
    pub(super) end: crate::copy::CopyEnd,
}

impl ResolveFrame {
    /// CR 608.2h. Resolve membership after earlier instructions.
    /// An absent host supplies last-known Equipment identities, never
    /// an attachment destination for a returning card.
    fn copy_attachments(&self, st: &GameState, k: usize) -> Vec<Proposed> {
        let Some(host) = self.subject else {
            return Vec::new();
        };
        let live = self.obj(st, k, ObjRef::Triggering).is_some();
        let prior = if live { None } else { self.subject_chars(st) };
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter_map(|id| {
                let o = st.object(id);
                let attached = if live {
                    o.attached_to == Some(host)
                } else {
                    prior
                        .as_ref()
                        .is_some_and(|c| c.prior_equipment.contains(&id))
                };
                if o.is_token || !attached {
                    return None;
                }
                let values = crate::copy::token_values(st, id);
                let mut event =
                    self.copies(values, 1, Vec::new(), (false, false), self.controller, None);
                let Proposed::CreateTokens {
                    token,
                    copy,
                    attach_to,
                    ..
                } = &mut event
                else {
                    unreachable!("copy produces tokens")
                };
                if !crate::replacement::can_create_attached(
                    st,
                    *token,
                    self.controller,
                    host,
                    copy.clone(),
                ) {
                    return None;
                }
                if live {
                    *attach_to = Some(Target::Object(host));
                }
                Some(event)
            })
            .collect()
    }

    pub(super) fn eval_repeat_token_mill(
        &mut self,
        k: usize,
        token: alloc::string::String,
        subtype: card_model::CreatureType,
    ) -> Vec<Proposed> {
        self.noted.clear();
        self.work.push(Work::RepeatForSubtype {
            k,
            token: token.clone(),
            subtype,
        });
        self.queue_effect(
            k,
            Effect::Note(Box::new(Effect::Mill {
                who: PlayerRef::You,
                amount: Amount::Fixed(1),
            })),
        );
        self.queue_effect(
            k,
            Effect::CreateToken {
                token,
                who: PlayerRef::You,
                count: Amount::Fixed(1),
            },
        );
        Vec::new()
    }

    pub(super) fn eval_exile_for_power_tokens(
        &mut self,
        st: &mut GameState,
        k: usize,
        token: alloc::string::String,
    ) -> Vec<Proposed> {
        self.noted.clear();
        self.work.push(Work::TokensAfterExile { k, token });
        let exile = Effect::MoveAll {
            stat: None,
            from: CardZone::Battlefield,
            whose: PlayerRef::Each,
            cards: vec![Selector {
                types: vec![CardType::Creature],
                ..Selector::default()
            }],
            to: CardDest::Exile,
            shuffle: false,
            random_bottom: false,
            controller: None,
        };
        let events = self.eval_note(st, k, Box::new(exile));
        // CR 713.8c, 731.3c. One contribution for the creature,
        // even when several physical cards end up in exile.
        self.noting.as_mut().expect("noting exile").count_permanents = true;
        events
    }

    pub(super) fn eval_linked_owner_tokens(
        &mut self,
        st: &mut GameState,
        token: alloc::string::String,
    ) -> Vec<Proposed> {
        // CR 607.3. One token per distinct owner. Every token
        // uses the sum for all cards that remain in exile.
        let token = st.catalog.find(&token).expect("validated token");
        let mut owners = Vec::new();
        let mut sum = 0u32;
        for id in st.linked_exile(self.source, self.card) {
            owners.push(st.object(id).owner);
            sum = sum.saturating_add(chars(st, id).mana_value());
        }
        let x = sum.min(i32::MAX as u32) as i32;
        st.apnap_order()
            .into_iter()
            .filter(|p| owners.contains(p))
            .map(|owner| {
                let mut event = Self::tokens(token, owner, 1, false, false);
                if let Proposed::CreateTokens { token_pt, .. } = &mut event {
                    *token_pt = Some((x, x));
                }
                event
            })
            .collect()
    }

    pub(super) fn eval_token_then_mill(
        &mut self,
        st: &mut GameState,
        k: usize,
        token: alloc::string::String,
        count: u32,
        color: card_model::Color,
        kind: card_model::CounterKind,
    ) -> Vec<Proposed> {
        self.work.push(Work::MillAfterTokens {
            k,
            tokens_from: st.next_card_instance,
            count,
            color,
            kind,
        });
        self.create_tokens(
            st,
            k,
            token,
            Amount::Fixed(1),
            PlayerRef::You,
            (false, false),
        )
    }

    pub(super) fn eval_incubate(
        &mut self,
        st: &mut GameState,
        k: usize,
        token: alloc::string::String,
        count: Amount,
        who: PlayerRef,
        times: Option<Box<Amount>>,
    ) -> Vec<Proposed> {
        let n = self.amount(st, k, &count);
        if let Some(times) = times {
            // CR 608.2c. Finish this creation and its replacements before
            // the next one. Hold one continuation even for a large X.
            match self.amount(st, k, &times) {
                0 => return Vec::new(),
                1 => {}
                times => self.queue_effect(
                    k,
                    Effect::Incubate {
                        token: token.clone(),
                        count: Amount::Fixed(n),
                        who,
                        times: (times > 2).then(|| Box::new(Amount::Fixed(times - 1))),
                    },
                ),
            }
        }
        let mut events = self.create_tokens(st, k, token, Amount::Fixed(1), who, (false, false));
        if n > 0 {
            for event in &mut events {
                if let Proposed::CreateTokens {
                    initial_counters, ..
                } = event
                {
                    initial_counters.push((card_model::CounterKind::PlusOne, n));
                }
            }
        }
        events
    }

    pub(super) fn eval_empower_jace(
        &mut self,
        st: &GameState,
        k: usize,
        token: alloc::string::String,
        count: Amount,
    ) -> Vec<Proposed> {
        let count = self.amount(st, k, &count);
        self.work.push(Work::EmpowerJace { count });
        if self.jace_tokens(st).is_empty() {
            self.create_tokens(
                st,
                k,
                token,
                Amount::Fixed(1),
                PlayerRef::You,
                (false, false),
            )
        } else {
            Vec::new()
        }
    }

    pub(super) fn eval_amass(
        &mut self,
        st: &mut GameState,
        k: usize,
        token: alloc::string::String,
        subtype: card_model::CreatureType,
        count: Amount,
    ) -> Vec<Proposed> {
        // CR 701.47a (2026-11-06). Even for N = 0 create the token
        // if needed, choose an Army and check its types.
        let count = self.amount(st, k, &count);
        // CR 701.47c. A noted amass remembers the chosen Army, not
        // the tokens (possibly more than one) created here.
        let remember = self.noting.take().is_some();
        self.work.push(Work::Amass {
            k,
            subtype,
            count,
            remember,
        });
        if self.armies(st).is_empty() {
            self.create_tokens(
                st,
                k,
                token,
                Amount::Fixed(1),
                PlayerRef::You,
                (false, false),
            )
        } else {
            Vec::new()
        }
    }

    /// CR 702.128, 702.141, 707.8a. Use the activation's own
    /// source, even if it was exiled to pay for a granted ability.
    pub(super) fn graveyard_copy(&self, st: &GameState) -> crate::copy::Copiable {
        let card = self
            .object
            .and_then(|id| st.stack_object(id))
            .and_then(|o| match &o.kind {
                StackKind::Ability { source_card, .. } => Some(*source_card),
                StackKind::Spell => None,
            })
            .unwrap_or(self.card);
        let def = st.catalog.get(st.catalog.card_of(card));
        crate::copy::Copiable {
            card,
            except: Vec::new(),
            retained: Vec::new(),
            native: false,
            faces: def.layout.double_faced() && !def.faces.is_empty(),
        }
    }

    pub(super) fn eval_encore(&mut self, st: &mut GameState) -> Vec<Proposed> {
        let opponents: Vec<_> = st
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != self.controller)
            .map(|p| p.id)
            .collect();
        if opponents.is_empty() {
            return Vec::new();
        }
        let values = self.graveyard_copy(st);
        vec![self.copies(
            values,
            opponents.len() as u32,
            vec![card_model::Keyword::Haste],
            (false, false),
            self.controller,
            Some(crate::replacement::PerOpponent {
                opponents,
                players_only: false,
                assigned: vec![1],
            }),
        )]
    }

    pub(super) fn eval_create_attackers_per_opponent(
        &mut self,
        st: &mut GameState,
        k: usize,
        token: alloc::string::String,
        count: u32,
        tapped: bool,
        assignment: card_model::AttackAssignment,
    ) -> Vec<Proposed> {
        use card_model::AttackAssignment;
        let (creator, opponents) = if assignment == AttackAssignment::AttackedOpponent {
            let (Some(attacker), Some(defender)) =
                (self.facts.player, self.facts.attacked_opponent)
            else {
                return Vec::new();
            };
            // Keep a departed defender in the filter. Its absence
            // prevents an attack but does not prevent creation.
            (attacker, vec![defender])
        } else {
            (
                self.controller,
                self.players_apnap(st, k, PlayerRef::EachOpponent),
            )
        };
        if opponents.is_empty() || !st.in_game(creator) {
            return Vec::new();
        }
        let token = st.catalog.find(&token).expect("validated by card-db");
        let total = count.saturating_mul(opponents.len() as u32);
        let mut event = Self::tokens(token, creator, total, false, false);
        if let Proposed::CreateTokens { copy, .. } = &mut event {
            // CR 508.4. Use the same allocation as Myriad,
            // retaining the token's own printed characteristics.
            *copy = Some(Box::new(crate::replacement::TokenCopy {
                values: None,
                embalmed: false,
                tapped,
                attacking: true,
                per_opponent: Some(crate::replacement::PerOpponent {
                    opponents,
                    players_only: assignment != AttackAssignment::OpponentsOrWalkers,
                    assigned: vec![count],
                }),
                gains: Vec::new(),
                source: self.source,
                controller: self.controller,
                card: self.card,
            }));
        }
        vec![event]
    }

    pub(super) fn eval_copy_permanent(
        &mut self,
        st: &mut GameState,
        k: usize,
        CopyPermanentPlan {
            what,
            count,
            except,
            gains,
            tapped,
            attacking,
        }: CopyPermanentPlan,
    ) -> Vec<Proposed> {
        use card_model::CopyWhat;
        let count = self.amount(st, k, &count);
        let dead = if matches!(what, CopyWhat::DeadWithHalfStats) {
            // CR 700.4. A resolved destruction can still
            // leave the card somewhere other than a graveyard.
            let Some(c) = self.noted.iter().find_map(|n| {
                let moved = st.objects.get(&n.object)?;
                if moved.zone != Zone::Graveyard {
                    return None;
                }
                n.before.as_ref()
            }) else {
                return Vec::new();
            };
            Some(c)
        } else {
            None
        };
        let controller = if let Some(c) = dead {
            c.controller
        } else if let CopyWhat::SourceForPlayer(i) | CopyWhat::TargetForPlayer { player: i, .. } =
            what
        {
            let Some(player) = self.player(st, k, PlayerRef::Target(i)) else {
                return Vec::new();
            };
            player
        } else if matches!(what, CopyWhat::TriggeringController) {
            let Some(c) = self.subject_chars(st) else {
                return Vec::new();
            };
            c.controller
        } else {
            self.controller
        };
        if !st.in_game(controller) {
            return Vec::new();
        }
        let live = |id| {
            chars(st, id)
                .is_permanent_type()
                .then(|| crate::copy::token_values(st, id))
        };
        let mut extra_counter = None;
        let originals: Vec<_> = match what {
            // CR 608.2h, 707.2. A delayed copy never follows a new
            // object in the graveyard. Only the explicit entry instruction
            // places counters on the copy, before replacements apply.
            CopyWhat::DelayedDeparture { half_counters } => {
                let Some(subject) = &self.subject_lki else {
                    return Vec::new();
                };
                let Some(values) = subject.copiable.as_deref() else {
                    return Vec::new();
                };
                let mut event = self.copies(
                    values.clone(),
                    count,
                    gains,
                    (tapped, attacking),
                    controller,
                    None,
                );
                if let Some(kind) = half_counters
                    && let Some((_, n)) = subject.counters.iter().find(|(k, _)| *k == kind)
                    && *n >= 2
                    && let Proposed::CreateTokens {
                        initial_counters, ..
                    } = &mut event
                {
                    initial_counters.push((kind, *n / 2));
                }
                return vec![event];
            }
            CopyWhat::CombinedCreature(kind) => {
                let creatures = Selector {
                    types: vec![CardType::Creature],
                    controller: card_model::Who::You,
                    ..Selector::default()
                };
                let groups: Vec<_> = st
                    .opponents(self.controller)
                    .into_iter()
                    .map(|p| crate::layers::matching(st, &creatures, self.source, p))
                    .filter(|g| !g.is_empty())
                    .collect();
                if !groups.is_empty() {
                    self.work.push(Work::CombineCreatures {
                        kind,
                        groups,
                        chosen: Vec::new(),
                    });
                }
                return Vec::new();
            }
            CopyWhat::AttackingOtherOpponents => {
                // CR 508.4. The trigger records which player was
                // attacked. Every other opponent gets a mandatory
                // attacker, without a choice of planeswalker.
                let opponents = self.players_apnap(st, k, PlayerRef::OtherOpponents);
                if opponents.is_empty() {
                    return Vec::new();
                }
                let Some(values) = self.source_copy(st) else {
                    return Vec::new();
                };
                return vec![self.copies(
                    values.with(self.card, &except),
                    count.saturating_mul(opponents.len() as u32),
                    gains,
                    (tapped, attacking),
                    controller,
                    Some(crate::replacement::PerOpponent {
                        opponents,
                        players_only: true,
                        assigned: vec![count],
                    }),
                )];
            }
            CopyWhat::AttackingSamePlayer => {
                let Some(defender) = self.facts.attacked_opponent else {
                    return Vec::new();
                };
                let Some(original) = self.obj(st, k, ObjRef::Target(0)).and_then(live) else {
                    return Vec::new();
                };
                return vec![self.copies(
                    original.with(self.card, &except),
                    count,
                    gains,
                    (tapped, attacking),
                    controller,
                    Some(crate::replacement::PerOpponent {
                        opponents: vec![defender],
                        players_only: true,
                        assigned: vec![count],
                    }),
                )];
            }
            CopyWhat::LinkedPerOpponent => {
                // CR 607.3. Each current card supplies its own
                // values. Replacements preserve the specified
                // defender per copy (CR 508.4).
                let opponents = self.players_apnap(st, k, PlayerRef::EachOpponent);
                if opponents.is_empty() {
                    return Vec::new();
                }
                return self
                    .linked_cards(st)
                    .into_iter()
                    .filter_map(live)
                    .map(|values| {
                        self.copies(
                            values,
                            opponents.len() as u32,
                            Vec::new(),
                            (tapped, attacking),
                            controller,
                            Some(crate::replacement::PerOpponent {
                                opponents: opponents.clone(),
                                players_only: true,
                                assigned: vec![1],
                            }),
                        )
                    })
                    .collect();
            }
            // D-2460. Use the pre-destruction copiable values even when
            // a replacement changed the graveyard destination. Consume
            // this group so the delayed exile sees only new tokens.
            CopyWhat::DestroyedThisWay => self
                .noted
                .drain(..)
                .filter_map(|n| n.before?.copiable.map(|values| *values))
                .collect(),
            CopyWhat::DeadWithHalfStats => {
                let c = dead.expect("checked graveyard move");
                // CR 107.1a–b. Signed ceiling division,
                // including negative power and i32::MAX.
                let half = |v: i32| v.div_euclid(2) + v.rem_euclid(2);
                let pt = card_model::CopyExcept::SetPT {
                    power: half(c.power.unwrap_or(0)),
                    toughness: half(c.toughness.unwrap_or(0)),
                };
                c.copiable
                    .as_deref()
                    .cloned()
                    .map(|v| v.with(self.card, &[pt]))
                    .into_iter()
                    .collect()
            }
            CopyWhat::AttachedNontokens => return self.copy_attachments(st, k),
            CopyWhat::ChooseDifferentNames(which) => {
                let view = crate::layers::view(st);
                let mut options = self.matching(st, &which);
                options.retain(|id| view.get(id).is_some_and(|c| !c.name.is_empty()));
                if !options.is_empty() {
                    self.work.push(Work::CopyDifferentNames {
                        options,
                        chosen: Vec::new(),
                    });
                }
                return Vec::new();
            }
            CopyWhat::Populate | CopyWhat::Choose(_) | CopyWhat::LinkedCard => {
                // CR 608.2d, 701.36b. Each instance can pick
                // a token created by the preceding instruction.
                let permanent = matches!(what, CopyWhat::Choose(_) | CopyWhat::LinkedCard);
                let options: Vec<_> = if let CopyWhat::LinkedCard = what {
                    self.linked_cards(st)
                } else if let CopyWhat::Choose(which) = what {
                    self.matching(st, &which)
                } else {
                    st.zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| {
                            if !st.object(id).is_token {
                                return false;
                            }
                            let c = chars(st, id);
                            c.controller == self.controller && c.is(card_model::CardType::Creature)
                        })
                        .collect()
                };
                if options.len() > 1 {
                    self.work.push(Work::Populate {
                        permanent,
                        options,
                        gains,
                        tapped,
                        attacking,
                    });
                    return Vec::new();
                }
                options.into_iter().filter_map(live).collect()
            }
            CopyWhat::EachOfPlayer { what, target } => {
                let Some(controller) = self.player(st, k, PlayerRef::Target(target)) else {
                    return Vec::new();
                };
                crate::layers::matching(st, &what, self.source, self.controller)
                    .into_iter()
                    .filter(|&id| crate::layers::controller_of(st, id) == controller)
                    .filter_map(live)
                    .collect()
            }
            // CR 707.2, 707.9. Snapshot all cards before
            // creating the tokens. The cards stay put.
            CopyWhat::OwnedExileCreaturesWithCounter(kind) => st
                .zones
                .exile
                .iter()
                .copied()
                .filter(|&id| {
                    let card = st.object(id);
                    card.owner == controller
                        && crate::copy::is_face_up_card(card)
                        && card.counters_of(kind) > 0
                        && chars(st, id).is(CardType::Creature)
                })
                .map(|id| crate::copy::token_values(st, id))
                .collect(),
            CopyWhat::YourGraveyardCreatures => st.zones.graveyards[controller.index()]
                .iter()
                .copied()
                .filter(|&id| {
                    crate::copy::is_card(st.object(id)) && chars(st, id).is(CardType::Creature)
                })
                .map(|id| crate::copy::token_values(st, id))
                .collect(),
            CopyWhat::Each(sel) => crate::layers::matching(st, &sel, self.source, self.controller)
                .into_iter()
                .filter_map(live)
                .collect(),
            CopyWhat::TargetWithEntryCounters {
                target,
                kind,
                number,
            } => {
                extra_counter = Some((kind, number));
                self.obj(st, k, ObjRef::Target(target))
                    .filter(|&id| st.object(id).zone == Zone::Battlefield)
                    .and_then(live)
                    .into_iter()
                    .collect()
            }
            CopyWhat::Obj(r) => self
                .obj(st, k, r)
                .and_then(live)
                .or_else(|| self.last_copy(st, r))
                .into_iter()
                .collect(),
            // CR 608.2b, 707.2. Read all legal targets
            // before any copy enters, without a fallback to
            // the last known values of an illegal target.
            CopyWhat::EachTarget => (0..self.targets[k].len())
                .filter_map(|i| match self.target_at(st, k, i)? {
                    Target::Object(id) if st.object(id).zone == Zone::Battlefield => live(id),
                    _ => None,
                })
                .collect(),
            CopyWhat::EnteringTokens => self
                .entering_values(st)
                .into_iter()
                .map(|(_, values)| values)
                .collect(),
            // CR 608.2h, 707.10. Use the payment recorded on
            // this activation, also when resolving a copy.
            CopyWhat::SacrificedPermanent => self
                .object
                .and_then(|id| st.stack_object(id))
                .and_then(|so| so.sacrifices.first())
                .and_then(|c| c.copiable.as_deref().cloned())
                .into_iter()
                .collect(),
            // D-1351. Madness can leave the card in exile
            // or send it to the graveyard. A subsequent cast
            // creates a new object and cannot change the model.
            CopyWhat::DiscardedCreature => self
                .subject
                .filter(|id| {
                    st.objects.get(id).is_some_and(|o| {
                        matches!(o.zone, Zone::Graveyard | Zone::Exile | Zone::Command)
                    })
                })
                .and_then(live)
                .or_else(|| self.last_copy(st, ObjRef::Triggering))
                .into_iter()
                .collect(),
            CopyWhat::OneEntrant => {
                self.work.push(Work::CopyOneEntrant);
                return Vec::new();
            }
            CopyWhat::SourceForPlayer(_) => self.source_copy(st).into_iter().collect(),
            CopyWhat::TargetForPlayer { model, .. } => self
                .obj(st, k, ObjRef::Target(model))
                .and_then(live)
                .into_iter()
                .collect(),
            CopyWhat::DeadForLinkedReturn => {
                // CR 608.2h. The model is the battlefield permanent,
                // not any of the cards it became.
                let Some(ability) = self.ability else {
                    return Vec::new();
                };
                let Some((_, slot)) = st.catalog.ability(ability).death_copy_link() else {
                    return Vec::new();
                };
                let cards: Vec<_> = self
                    .findable_noted(st)
                    .into_iter()
                    .filter(|&id| st.object(id).zone == Zone::Exile)
                    .collect();
                if cards.is_empty() {
                    return Vec::new();
                }
                self.work.push(Work::LinkDeathCopies {
                    tokens_from: st.next_card_instance,
                    cards,
                    ability: card_model::AbilityId::granted(ability.card, slot),
                });
                self.last_copy(st, ObjRef::Triggering).into_iter().collect()
            }
            CopyWhat::ReplacePriorTokens => {
                self.work.push(Work::ReplacePriorTokens {
                    tokens_from: st.next_card_instance,
                });
                self.obj(st, k, ObjRef::Triggering)
                    .and_then(live)
                    .or_else(|| self.last_copy(st, ObjRef::Triggering))
                    .into_iter()
                    .collect()
            }
            // D-1516. Copy values of the spell, even if it has
            // left the stack. A token is made directly (CR 608.2h).
            CopyWhat::CastSpellToken => st
                .stack_with_lki(self.source)
                .and_then(|(_, object)| object)
                .map(|object| crate::copy::of_object(&st.catalog, object))
                .into_iter()
                .collect(),
            CopyWhat::OriginalCastTarget | CopyWhat::TriggeringController => self
                .obj(st, k, ObjRef::Triggering)
                .and_then(live)
                .or_else(|| self.last_copy(st, ObjRef::Triggering))
                .into_iter()
                .collect(),
        };
        originals
            .into_iter()
            .map(|values| {
                let mut event = self.copies(
                    values.with_token_exceptions(&st.catalog, self.card, &except),
                    count,
                    gains.clone(),
                    (tapped, attacking),
                    controller,
                    None,
                );
                if let Some(extra) = extra_counter
                    && let Proposed::CreateTokens {
                        initial_counters, ..
                    } = &mut event
                {
                    initial_counters.push(extra);
                }
                event
            })
            .collect()
    }

    pub(super) fn eval_copy_matching(
        &mut self,
        st: &mut GameState,
        k: usize,
        CopyMatchingPlan {
            affected,
            target,
            optional,
            exclude_target,
            except,
            until_end_of_turn,
        }: CopyMatchingPlan,
    ) -> Vec<Proposed> {
        let mut options = self.matching(st, &affected);
        if let Some(slot) = target {
            if let Some(model) = self.obj(st, k, ObjRef::Target(slot)) {
                if exclude_target {
                    options.retain(|&id| id != model);
                }
                let values = crate::copy::values(st, model).with(self.card, &except);
                self.copy_group(st, values, options, until_end_of_turn);
            }
        } else if !options.is_empty() {
            self.work.push(Work::ChooseCopyModel {
                options,
                optional,
                until_end_of_turn,
            });
        }
        Vec::new()
    }

    pub(super) fn eval_become_copy(
        &mut self,
        st: &mut GameState,
        k: usize,
        BecomeCopyPlan {
            recipient,
            what,
            except,
            keep_ability,
            end,
        }: BecomeCopyPlan,
    ) -> Vec<Proposed> {
        // CR 608.2b. An illegal recipient or model cannot
        // participate, even when the other target is legal.
        let this = self.obj(st, k, recipient.map_or(ObjRef::This, ObjRef::Target));
        let model = self
            .obj(st, k, what)
            .map(|id| crate::copy::values(st, id))
            .or_else(|| self.last_copy(st, what));
        if let (Some(this), Some(model)) = (this, model) {
            let mut values = model.with(self.card, &except);
            // CR 707.8. A snapshot can carry both faces for token
            // creation. An existing permanent copies only the face up.
            values.faces = false;
            if keep_ability && let Some(ability) = self.ability {
                // CR 603.12, 707.9a. A "when you do" copy
                // retains the text that created the reflexive trigger.
                let retained = if ability.granted
                    && matches!(
                        st.catalog.ability(ability),
                        AbilityDef::Triggered {
                            when: card_model::Trigger::Reflexive,
                            ..
                        }
                    ) {
                    let parent = st
                        .catalog
                        .get(ability.card)
                        .paid_reflexive_parent(usize::from(ability.index))
                        .expect("validated reflexive copy parent");
                    card_model::AbilityId::printed(ability.card, parent)
                } else {
                    ability
                };
                values.retained.push(retained);
            }
            execute(
                st,
                match end {
                    crate::copy::CopyEnd::Ordinary { until_end_of_turn } => {
                        GameAction::BecomeCopy {
                            object: this,
                            origin: self.object,
                            values,
                            until_end_of_turn,
                        }
                    }
                    crate::copy::CopyEnd::NextTurn(controller) => GameAction::BecomeCopyUntilTurn {
                        object: this,
                        origin: self.object,
                        values,
                        controller,
                    },
                },
            );
        }
        Vec::new()
    }
}
