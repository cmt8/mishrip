//! CR 608.2a,d. Decide conditions and available instructions from
//! this frame, the current game state and recorded choices.

use super::*;

impl ResolveFrame {
    /// [`card_fits`], with "those cards" known.
    pub(super) fn fits(&self, st: &GameState, id: ObjectId, selectors: &[Selector]) -> bool {
        selectors.is_empty()
            || selectors.iter().any(|s| {
                card_fits(
                    st,
                    id,
                    core::slice::from_ref(s),
                    self.this_card(st),
                    self.controller,
                ) && self.noted_ok(st, s, id)
            })
    }

    /// D-747. CR 701.23b. Try the at most five slots without
    /// committing to an assignment until the selection is complete.
    /// A dual land chosen first can still fill either slot.
    pub(super) fn fits_distinct_slots(
        &self,
        st: &GameState,
        slots: &[Selector],
        chosen: &[ObjectId],
        used: u8,
    ) -> bool {
        let Some((&id, remaining)) = chosen.split_first() else {
            return true;
        };
        slots.iter().enumerate().any(|(i, filter)| {
            used & (1 << i) == 0
                && self.fits(st, id, core::slice::from_ref(filter))
                && self.fits_distinct_slots(st, slots, remaining, used | (1 << i))
        })
    }

    /// What each instruction of a `ChooseOne` says, as the card's text says it (mode `k`'s
    /// targets named as the card names them).
    pub(super) fn instruction_texts(
        &self,
        st: &GameState,
        k: usize,
        options: &[Effect],
    ) -> Vec<alloc::string::String> {
        let def = st.catalog.get(self.card);
        let mut labels: Vec<_> = options
            .iter()
            .map(|e| {
                card_model::describe::mode_text(
                    def,
                    &card_model::Mode {
                        targets: self.filters.get(k).cloned().unwrap_or_default(),
                        effect: e.clone(),
                        groups: Vec::new(),
                    },
                )
            })
            .collect();
        if matches!(
            options,
            [
                Effect::ReturnToBattlefield {
                    what: ObjRef::ThisCard
                },
                Effect::ReturnThisCardFaceDown
            ]
        ) {
            labels[0] = "Return this card to the battlefield face up.".into();
        }
        // D-1000. Each instruction on its own loses the information
        // that this is a choice for one card, displayed after exile.
        if let [
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped },
                controller: None,
                counters,
                transformed: false,
                entering,
                ..
            },
            Effect::DelayedTrigger {
                objects: Some(ObjRef::Noted),
                one: true,
                ..
            },
        ] = options
            && counters.is_empty()
            && entering.is_empty()
        {
            let tapped = if *tapped { " tapped" } else { "" };
            labels[0] = alloc::format!(
                "Return that card to the battlefield{tapped} under its owner's control now."
            );
        }
        labels
    }

    /// "If …" of an instruction, asked as it is reached.
    /// The condition of an `Effect::If` / `IfElse` as the instruction is reached (CR
    /// 608.2c): `None` when it is about one object nothing is known of (an illegal target:
    /// "any part of the effect that requires that information won't happen", CR 608.2b).
    pub(super) fn decides(&self, st: &GameState, k: usize, c: &Condition) -> Option<bool> {
        match c {
            Condition::EvidenceCollected => Some(st.stack_object(self.source).is_some_and(|s| {
                s.optional == Some(card_model::OptionalCostKind::CollectEvidence)
            })),
            // CR 608.2h, 702.171b. Another permanent represented by
            // the same card cannot change the old source's status.
            Condition::SourceSaddled(expected) => {
                let saddled = if st.still_there(self.source) {
                    st.object(self.source).saddled
                } else {
                    self.last_source(st)?.was_saddled
                };
                Some(saddled == *expected)
            }
            // CR 608.2h. Use last known power if the entering creature
            // is gone. A new object represented by its card can tie it.
            // CR 107.1b. Compare the two signed powers before applying
            // any floor that would be appropriate for an amount.
            Condition::EnteringPowerLessThanSource => {
                let entrant = self.subject_chars(st)?.power.unwrap_or(0);
                let source = self.source_chars(st)?.power.unwrap_or(0);
                Some(entrant < source)
            }
            Condition::EnteringPowerGreater => {
                let subject = self.subject?;
                let c = self.subject_chars(st)?;
                let power = c.power.unwrap_or(0);
                let view = crate::layers::view(st);
                Some(
                    c.is(CardType::Creature)
                        && st.zones.battlefield.iter().all(|id| {
                            *id == subject
                                || view.get(id).is_none_or(|other| {
                                    !other.is(CardType::Creature)
                                        || power > other.power.unwrap_or(0)
                                })
                        }),
                )
            }
            Condition::TriggeringPlayerOwnsMarkedExile { kind, at_least } => Some(
                crate::layers::count_amount(
                    st,
                    &Amount::OwnedExileWithCounter(*kind),
                    self.source,
                    self.facts.player?,
                ) >= *at_least,
            ),
            Condition::TriggeringPlayerLifeAtMost(limit) => Some(
                self.facts
                    .player
                    .is_some_and(|p| st.in_game(p) && st.player(p).life <= *limit),
            ),
            Condition::TriggeringPlayerMost(what) => {
                Some(st.player_most(self.facts.player?, *what))
            }
            Condition::ManaSpent { .. } | Condition::TriggeringPlayerCount { .. } => {
                Some(crate::triggers::trigger_condition_holds(
                    st,
                    Some(c),
                    self.controller,
                    (self.source, self.card),
                    self.last_source(st),
                    &self.facts,
                    (self.subject, self.subject_lki.as_ref()),
                ))
            }
            // CR 400.7j, 603.7e. Check the new permanent just after
            // its move. Exile LKI can't tell us whether it entered.
            Condition::ReturnedUnderYou => Some(self.findable_noted(st).iter().any(|&id| {
                let o = st.object(id);
                o.zone == Zone::Battlefield
                    && o.arrived.from == Some(Zone::Exile)
                    && chars(st, id).controller == self.controller
            })),
            // CR 608.2i. Who was attacked is a historical fact.
            Condition::NoneAttackedYou => st.combat.as_ref().map(|combat| {
                !combat
                    .declared
                    .iter()
                    .any(|d| d.defender == self.controller && d.attacks_player())
            }),
            // CR 608.2c, 608.2h (2026-11-06). An earlier look at
            // the top cards does not limit the amount being compared.
            Condition::LibraryAtMost(limit) => Some(
                crate::players::library_size(st, self.controller)
                    <= self.amount(st, k, limit) as usize,
            ),
            Condition::RollBeatsDamageOrEquals(n) => {
                // Compare the final result. A modified result above
                // the named number does not satisfy the equality.
                let result = self.amount(st, k, &Amount::Outcome(card_model::Outcome::Roll));
                Some(result > self.facts.amount || result == u32::from(*n))
            }
            Condition::Compare { amount, cmp, n } => {
                Some(cmp.holds(self.amount(st, k, amount), *n))
            }
            // CR 608.2h. Use the actual hand size at resolution,
            // and every kind of counter on the original object.
            Condition::SourceCountersOrHand { counters, cards } => Some(
                st.zones.hands[self.controller.index()].len() >= *cards as usize
                    || self.amount(st, k, &Amount::AllCountersOnThis) >= *counters,
            ),
            Condition::FromHandAndAnotherNamed(name) => {
                let o = st.objects.get(&self.source)?;
                let cast_here = o.owner == self.controller
                    && o.arrived.cast.is_some_and(|c| c.from == Zone::Hand);
                let includes_this = o.arrived.cast.is_some_and(|c| c.by == self.controller)
                    && chars(st, self.source).name == *name;
                let casts = st
                    .player(self.controller)
                    .named_casts
                    .get(name)
                    .copied()
                    .unwrap_or(0);
                Some(cast_here && casts > u32::from(includes_this))
            }
            // D-175. A spell copy has no cast event. CR 500.2: the
            // phase can't end with a spell still waiting to resolve.
            Condition::SpellWasCast { test, main_phase } => {
                let o = st.objects.get(&self.source)?;
                let pass =
                    crate::layers::cast_passes(*test, o.arrived.cast, o.owner, self.controller);
                Some(
                    pass && (!*main_phase
                        || (st.turn.active == self.controller && st.turn.step.is_main_phase())),
                )
            }
            Condition::CreatureDiedOtherThanTarget => {
                // CR 400.7, 608.2i, 700.4. A prior incarnation
                // counts even if this same card has since returned.
                let target = self.target_known(k, 0)?.object;
                Some(st.zone_entries.iter().any(|entry| {
                    entry.from == Some(Zone::Battlefield)
                        && entry.to == Zone::Graveyard
                        && entry.old != Some(target)
                        && entry.lki.chars.is(CardType::Creature)
                }))
            }
            Condition::ControlExceptTarget(what) => {
                let target = self.obj(st, k, ObjRef::Target(0))?;
                Some(st.zones.battlefield.iter().copied().any(|id| {
                    id != target
                        && crate::layers::matches(
                            st,
                            what,
                            &chars(st, id),
                            st.object(id),
                            self.source,
                            self.controller,
                        )
                }))
            }
            // D-142. A spell includes its announced value of X (CR
            // 202.3e). For a graveyard target, use its printed cost (D-611).
            Condition::TargetAtMost { what, count } => {
                let value = if let Some(t) = self.target_known(k, 0) {
                    match what {
                        card_model::Measure::ColorCount => t.chars.colors.len() as i64,
                        card_model::Measure::ManaValue => i64::from(t.mana_value),
                        card_model::Measure::Power => i64::from(t.power?),
                        card_model::Measure::Toughness => i64::from(t.toughness?),
                    }
                } else {
                    let Seen::Live(id) = self.seen(st, k, ObjRef::Target(0))? else {
                        return None;
                    };
                    let c = chars(st, id);
                    match what {
                        card_model::Measure::ColorCount => c.colors.len() as i64,
                        card_model::Measure::ManaValue => i64::from(c.mana_value()),
                        card_model::Measure::Power => i64::from(c.power?),
                        card_model::Measure::Toughness => i64::from(c.toughness?),
                    }
                };
                Some(value <= i64::from(self.amount(st, k, count)))
            }
            // D-119: one object, as it is if it is still where it was expected, else as it
            // last existed (CR 608.2h).
            Condition::Is {
                what,
                matches,
                negated,
            } => {
                let source = self.this_card(st);
                let hit = |sel: &card_model::Selector| -> Option<bool> {
                    let sel = crate::chosen::bind_for(st, sel, self.source);
                    Some(match self.seen(st, k, *what)? {
                        Seen::Live(id) => {
                            let c = chars(st, id);
                            crate::layers::matches(
                                st,
                                &sel,
                                &c,
                                st.object(id),
                                source,
                                self.controller,
                            )
                        }
                        Seen::Known {
                            id,
                            chars: c,
                            owner,
                        } => {
                            let facts = crate::layers::Facts {
                                id,
                                controller: c.controller,
                                owner,
                                is_token: false,
                                tapped: false,
                                attacking: false,
                                blocking: false,
                                arrival: crate::layers::Arrival::default(),
                            };
                            (!sel.greatest_power
                                || crate::layers::has_greatest_power(
                                    st,
                                    &c,
                                    sel.controller,
                                    self.controller,
                                    None,
                                ))
                                && crate::layers::matches_parts(
                                    &sel,
                                    &c,
                                    facts,
                                    source,
                                    self.controller,
                                )
                        }
                    })
                };
                let mut any = false;
                for sel in matches {
                    any |= hit(sel)?;
                }
                if matches.is_empty() {
                    self.seen(st, k, *what)?;
                    any = true;
                }
                Some(any != *negated)
            }
            other => Some(condition_holds(
                st,
                Some(other),
                self.controller,
                self.source,
            )),
        }
    }

    /// CR 608.2h, 702.51c, 707.10. Keep the identity of
    /// each convoker on a copy of the spell as well. Recover
    /// only that object's departure snapshot when it has left.
    pub(super) fn convokers(&self, st: &GameState) -> Vec<ActingPermanent> {
        st.stack_object(self.source)
            .into_iter()
            .flat_map(|spell| spell.convokers.iter())
            .filter_map(|&(object, ref last)| {
                if st.still_there(object) {
                    return Some(ActingPermanent::live(st, object));
                }
                Some(ActingPermanent {
                    object,
                    last: last.clone()?,
                })
            })
            .collect()
    }

    pub(super) fn rooms_to_unlock(&self, st: &GameState) -> Vec<ObjectId> {
        zone_cards(st, CardZone::Battlefield, self.controller)
            .into_iter()
            .filter(|&id| {
                let o = st.object(id);
                (!o.doors.left || !o.doors.right)
                    && o.room(&st.catalog).is_some()
                    && chars(st, id).has_subtype("Room")
            })
            .collect()
    }

    // CR 608.2d. Present only possible alternatives. The importer
    // requires these presence checks to match the action exactly.
    pub(super) fn instruction_allowed(&self, st: &GameState, k: usize, e: &Effect) -> bool {
        match e {
            // CR 303.4g, 608.2d. Returning a targeted card to hand
            // remains possible even when it cannot enter.
            Effect::ReturnToBattlefield {
                what: what @ ObjRef::Target(_),
            } => self.obj(st, k, *what).is_some_and(|id| {
                st.object(id).zone == Zone::Graveyard && can_put_onto_battlefield(st, id, None)
            }),
            // D-1120. The spell can target a permanent even when
            // an instruction would place a prohibited counter on it.
            Effect::PutCounters {
                what: what @ ObjRef::Target(_),
                kind,
                count: Amount::Fixed(1..),
            } => self
                .obj(st, k, *what)
                .is_some_and(|id| crate::layers::can_put_counters(st, id, *kind)),
            Effect::ChangeDoor { room: None, .. } => !self.rooms_to_unlock(st).is_empty(),
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Graveyard,
                to: CardDest::Hand,
                count: Amount::Fixed(1),
                must: true,
                from_all: false,
                cards,
                ..
            } => zone_cards(st, CardZone::Graveyard, self.controller)
                .into_iter()
                .any(|id| self.fits(st, id, cards)),
            _ => self.optional_instruction_allowed(st, k, e),
        }
    }

    /// CR 608.2d, 121.2b–3a, 701.23. An optional draw requires
    /// the full amount for the actual recipient. A prohibited search
    /// cannot be chosen. An empty library is not a prohibition.
    pub(super) fn optional_instruction_allowed(
        &self,
        st: &GameState,
        k: usize,
        e: &Effect,
    ) -> bool {
        match e {
            // CR 400.7. Both alternatives return the same card.
            choice if choice.return_face_choice() => {
                self.obj(st, k, ObjRef::ThisCard).is_some_and(|id| {
                    st.object(id).zone == Zone::Graveyard && can_put_onto_battlefield(st, id, None)
                })
            }
            // CR 608.2d, 701.27g. Includes transformations as a cost
            // before a conditional reward. Recheck at resolution.
            Effect::Transform { what } => self
                .obj(st, k, *what)
                .is_some_and(|id| can_transform(st, id) && !self.transformed_since(st, id)),
            // CR 603.7c, 608.2d. A dealer that left the battlefield
            // cannot be exiled by this delayed ability.
            Effect::Exile {
                what: ObjRef::Triggering,
            } => self.obj(st, k, ObjRef::Triggering).is_some(),
            // CR 118.12, 608.2d. Check a voluntary discard after earlier
            // instructions (including any replaced draws) have finished.
            Effect::Discard {
                who: PlayerRef::You,
                amount: Amount::Fixed(n),
                cards,
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                unless,
            } if cards.is_empty() && unless.is_empty() => {
                st.zones.hands[self.controller.index()].len() >= *n as usize
            }
            Effect::DistributeCounters { kind, count } => {
                self.amount(st, k, count) > 0
                    && !crate::layers::creatures_for_counters(st, self.controller, *kind).is_empty()
            }
            Effect::DistributeDepartedCounters(kind) => {
                self.amount(st, k, &Amount::DepartedCounters(Some(*kind))) > 0
                    && !crate::layers::creatures_for_counters(st, self.controller, *kind).is_empty()
            }
            Effect::PutInto {
                what: ObjRef::TriggeringCard,
                ..
            } if self
                .ability
                .is_some_and(|a| st.catalog.ability(a).once_death_return()) =>
            {
                !self.objs(st, k, ObjRef::TriggeringCard).is_empty()
            }
            Effect::ReturnToHand {
                what: ObjRef::TriggeringCard,
            } if self
                .ability
                .is_some_and(|a| st.catalog.ability(a).returns_graveyard_card()) =>
            {
                self.obj(st, k, ObjRef::TriggeringCard).is_some()
            }
            Effect::LendToTriggeringPlayer => {
                self.obj(st, k, ObjRef::This).is_some()
                    && self.player(st, k, PlayerRef::TriggeringPlayer).is_some()
            }
            // CR 608.2d. With no legal model, the controller
            // cannot choose to copy one or spend a limited action.
            Effect::CopyPermanent {
                what: card_model::CopyWhat::Choose(which),
                ..
            } => !self.matching(st, which).is_empty(),
            Effect::CopySpellWithHaste => self
                .subject
                .is_some_and(|id| !crate::replacement::stack_copy_prohibited(st, id)),
            Effect::CopySpell { what, .. } => self
                .copy_original(st, k, *what)
                .is_some_and(|id| !crate::replacement::stack_copy_prohibited(st, id)),
            // CR 118.12, 608.2d, 701.26a. An optional self tap
            // cannot be paid by a departed or already tapped source.
            Effect::IfDone { first, .. }
                if matches!(first.as_ref(), Effect::Tap { what: ObjRef::This }) =>
            {
                self.obj(st, k, ObjRef::This)
                    .is_some_and(|id| !st.object(id).tapped)
            }
            Effect::Note(first) | Effect::IfDone { first, .. } => {
                self.optional_instruction_allowed(st, k, first)
            }
            // CR 121.3. One choice covers both the discard and
            // the redraw. An empty hand can still be discarded.
            Effect::Seq(parts)
                if let [
                    Effect::DiscardHand {
                        who: PlayerRef::You,
                        cards,
                        reveal: false,
                    },
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::TargetPlayerDamage,
                    },
                ] = parts.as_slice()
                    && cards.is_empty() =>
            {
                self.optional_instruction_allowed(st, k, &parts[1])
            }
            Effect::Seq(parts) => parts
                .first()
                .is_none_or(|first| self.optional_instruction_allowed(st, k, first)),
            Effect::ChooseCards {
                who,
                from: CardZone::Library,
                cards,
                search_also,
                by,
                ..
            } if search_also.is_empty()
                && !cards.iter().any(|s| s.noted == Some(true))
                && let [owner] = self.players(st, k, *who).as_slice()
                && let Some(searcher) =
                    self.chooser(st, k, *by).and_then(|c| c.player_for(*owner)) =>
            {
                !crate::players::search_prohibited(st, self.controller, searcher, *owner)
            }
            Effect::EachPlayer(EachPlayerAction::Draw(n)) => self
                .players(st, k, PlayerRef::Each)
                .into_iter()
                .all(|player| *n <= crate::players::draw_allowance(st, player)),
            Effect::Draw { who, amount } => self
                .amounts_for(st, k, amount, self.players(st, k, *who))
                .into_iter()
                .all(|(player, n)| n <= crate::players::draw_allowance(st, player)),
            _ => true,
        }
    }
}
