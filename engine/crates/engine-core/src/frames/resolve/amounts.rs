//! CR 107.1, 608.2h. Evaluate quantities for the current instruction,
//! retaining the distinction between the actor and the resolving controller.

use super::*;

impl ResolveFrame {
    /// CR 608.2h, 713.8c. Match the last controller before the
    /// simultaneous move. Several cards can share the same snapshot
    /// when one merged permanent leaves. Use its toughness only once.
    pub(super) fn your_sacrificed_toughness(&self) -> i32 {
        self.noted
            .iter()
            .filter_map(|card| card.before.as_ref())
            .find(|before| before.controller == self.controller)
            .and_then(|before| before.toughness)
            .unwrap_or(0)
    }

    pub(super) fn amount(&self, st: &GameState, k: usize, a: &Amount) -> u32 {
        self.amount_as(st, k, a, self.controller, None)
    }

    /// D-115: the amount for `player`, one of the players the instruction is done to or by
    /// ([`Amount::PerPlayer`] counts for that player).
    pub(super) fn amount_for(&self, st: &GameState, k: usize, a: &Amount, player: PlayerId) -> u32 {
        self.amount_as(st, k, a, self.controller, Some(player))
    }

    /// The amount for each of `players`, all counted before anything is done (CR 608.2h).
    pub(super) fn amounts_for(
        &self,
        st: &GameState,
        k: usize,
        a: &Amount,
        players: Vec<PlayerId>,
    ) -> Vec<(PlayerId, u32)> {
        let once = (!a.per_player()).then(|| self.amount(st, k, a));
        players
            .into_iter()
            .map(|p| (p, once.unwrap_or_else(|| self.amount_for(st, k, a, p))))
            .collect()
    }

    /// `you`: the player "you" in the amount is (the controller, or with
    /// [`Amount::PerPlayer`] the player it is counted for: `that`).
    fn amount_as(
        &self,
        st: &GameState,
        k: usize,
        a: &Amount,
        you: PlayerId,
        that: Option<PlayerId>,
    ) -> u32 {
        match a {
            Amount::EnteringManaValue => self.subject_chars(st).map_or(0, |c| c.mana_value()),
            // CR 107.1b. Keep negative operands until after subtraction.
            Amount::EnteringStatDifference => self.subject_chars(st).map_or(0, |c| {
                c.power.unwrap_or(0).abs_diff(c.toughness.unwrap_or(0))
            }),
            Amount::TriggeringPower | Amount::AmassedPower => self
                .subject_chars(st)
                .and_then(|c| c.power)
                .unwrap_or(0)
                .max(0) as u32,
            Amount::TriggeringToughness => self
                .subject_chars(st)
                .and_then(|c| c.toughness)
                .unwrap_or(0)
                .max(0) as u32,
            Amount::Fixed(n) => *n,
            Amount::X => self.x,
            // D-164. A trigger can offer a payment during resolution, so
            // consult the resolving object's current payment record.
            Amount::SacrificedPower => self
                .object
                .and_then(|id| st.stack_object(id))
                .map_or(self.sacrificed_power, |so| so.sacrificed_power),
            Amount::PaidDiscard(test) => {
                use card_model::DiscardTest as D;
                let card = self
                    .object
                    .and_then(|id| st.stack_object(id))
                    .and_then(|so| so.paid_discard.as_deref());
                u32::from(card.is_some_and(|c| match test {
                    D::Land => c.is(CardType::Land),
                    D::Nonland => !c.is(CardType::Land),
                    D::Type(t) => c.is(*t),
                    D::OfType(t) => c.has_subtype(t.name()),
                }))
            }
            Amount::PaidSacrifice(what) => {
                use card_model::SacrificeMeasure as S;
                let Some(so) = self.object.and_then(|id| st.stack_object(id)) else {
                    return 0;
                };
                so.sacrifices
                    .iter()
                    .map(|c| match what {
                        S::ManaValue => i64::from(c.mana_value()),
                        S::Toughness => i64::from(c.toughness.unwrap_or(0)),
                        S::Colors => c.colors.len() as i64,
                        S::Number => 1,
                        S::Legendary => {
                            i64::from(c.supertypes.contains(&card_model::Supertype::Legendary))
                        }
                        S::Counters(kind) => i64::from(
                            c.counters
                                .iter()
                                .find(|(k, _)| k == kind)
                                .map_or(0, |(_, n)| *n),
                        ),
                        S::OfType(kind) => i64::from(c.has_subtype(kind.name())),
                        S::LegendaryCreature => i64::from(
                            c.is(CardType::Creature)
                                && c.supertypes.contains(&card_model::Supertype::Legendary),
                        ),
                        S::Outlaw => {
                            i64::from(card_model::OUTLAW_TYPES.iter().any(|t| c.has_subtype(t)))
                        }
                        S::Color(color) => i64::from(c.colors.contains(color)),
                        S::Type(ty) => i64::from(c.is(*ty)),
                        S::Vehicle => i64::from(c.has_subtype("Vehicle")),
                        S::Treasure => i64::from(c.has_subtype("Treasure")),
                        S::Modified => i64::from(c.modified()),
                    })
                    .sum::<i64>()
                    .clamp(0, i64::from(u32::MAX)) as u32
            }
            Amount::DeclaredGroupPower { total } => {
                let Some(trigger) = self.object.and_then(|id| st.stack_object(id)) else {
                    return 0;
                };
                let powers = trigger.remembered.iter().map(|&id| {
                    let power = if st.still_there(id) {
                        chars(st, id).power
                    } else {
                        st.combat.as_ref().and_then(|combat| {
                            combat
                                .declared
                                .iter()
                                .find(|d| d.attacker == id)?
                                .last_power
                        })
                    };
                    i64::from(power.unwrap_or(0))
                });
                let n = if *total {
                    powers.sum::<i64>()
                } else {
                    powers.max().unwrap_or(0)
                };
                n.clamp(0, i64::from(u32::MAX)) as u32
            }
            Amount::TriggeringAmount => self.facts.amount,
            Amount::YourSacrificedToughness => self.your_sacrificed_toughness().max(0) as u32,
            Amount::PaidCounterGroups(per) => self.facts.amount / *per,
            Amount::TappedByHostController(kind) => {
                // CR 303.4m, 608.2h. Read the current attachment
                // or the Aura's LKI, then the host's controller now.
                let Some(host) = self.obj(st, k, ObjRef::Host) else {
                    return 0;
                };
                let player = crate::layers::controller_of(st, host);
                st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| {
                        if !st.object(id).tapped {
                            return false;
                        }
                        let c = chars(st, id);
                        c.controller == player && c.is(*kind)
                    })
                    .count() as u32
            }
            Amount::ControlledByTargets(kind) => {
                // CR 608.2b,h. One count across the legal targeted players,
                // not one instruction per player.
                let players = self.targeted_players(st, k);
                st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| {
                        let c = chars(st, id);
                        players.contains(&c.controller) && c.is(*kind)
                    })
                    .count() as u32
            }
            Amount::ForTargetedPlayer(base) => {
                let Some(Target::Player(p)) = self.target(st, k, TargetRef::Target(0)) else {
                    return 0;
                };
                self.amount_as(st, k, base, p, None)
            }
            Amount::TargetLands(kind) => {
                let Some(Target::Player(p)) = self.target(st, k, TargetRef::Target(0)) else {
                    return 0;
                };
                st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| {
                        let c = chars(st, id);
                        c.controller == p && c.is(CardType::Land) && c.land_types.contains(kind)
                    })
                    .count() as u32
            }
            Amount::DyingGroupPower => self
                .facts
                .dying_group_power
                .expect("validated group death trigger"),
            Amount::CreaturesRelativeToTrigger { of, share_type } => {
                // The event fixes the identity. Types, controllers and
                // combat status can change before resolution.
                let Some(id) = self.subject else { return 0 };
                let subject = self.subject_chars(st);
                st.zones
                    .battlefield
                    .iter()
                    .filter(|&&candidate| {
                        let c = chars(st, candidate);
                        crate::layers::matches(st, of, &c, st.object(candidate), id, you)
                            && (!*share_type
                                || subject.as_ref().is_some_and(|s| c.shares_creature_type(s)))
                    })
                    .count() as u32
            }
            // CR 400.7, 608.2h. The damage source may already
            // have left play. Its battlefield identity is unchanged
            // in the turn history even if the card returns.
            Amount::SourceEnteredThisTurn(required) => u32::from(
                *required
                    == st
                        .zone_entries
                        .iter()
                        .any(|e| e.to == Zone::Battlefield && e.new == self.source),
            ),
            Amount::TriggeringMatches { matches, .. } => {
                let (Some(id), Some(c)) = (self.subject, self.subject_chars(st)) else {
                    return 0;
                };
                // CR 608.2h. Characteristics, attacking on departure,
                // or a separate test of the actual attack destination.
                let facts = crate::layers::Facts {
                    id,
                    controller: c.controller,
                    owner: c.controller,
                    is_token: false,
                    tapped: false,
                    attacking: self.facts.departed_attacking,
                    blocking: false,
                    arrival: crate::layers::Arrival::default(),
                };
                u32::from(matches.iter().any(|sel| {
                    // CR 508.7, 608.2h. Re-evaluate the attacking
                    // subject even if the Aura moved or left.
                    if sel.combat_relation.is_some() {
                        return *sel == card_model::Selector::attacking_an_opponent()
                            && st.attacked_player(id).is_some_and(|p| p != you);
                    }
                    crate::layers::matches_parts(sel, &c, facts, self.source, you)
                }))
            }
            // D-218. The subject may differ from the source. Its
            // pre-move counters survive the zone change only as LKI.
            Amount::DepartedAurasYouControlled => {
                self.subject_chars(st).map_or(0, |c| c.prior_auras(you))
            }
            Amount::DepartedCounters(kind) => self.subject_chars(st).map_or(0, |c| {
                c.counters
                    .iter()
                    .filter(|(k, _)| kind.is_none_or(|want| *k == want))
                    .fold(0u32, |n, (_, count)| n.saturating_add(*count))
            }),
            // CR 608.2h. The spell can be countered before this
            // trigger resolves or by an earlier instruction of it.
            Amount::TriggeringPlayerSpellCount => self
                .facts
                .player
                .filter(|&player| st.in_game(player))
                .map_or(0, |player| st.player(player).cast_this_turn.len() as u32),
            Amount::TriggeringSpellManaSpent => self.facts.spell_payment.total(),
            Amount::TriggeringSpellConverge => self.facts.spell_payment.colors(),
            Amount::TriggeringSpellColors => match self.seen(st, k, ObjRef::Triggering) {
                Some(Seen::Live(id)) => chars(st, id).colors.len() as u32,
                Some(Seen::Known { chars, .. }) => chars.colors.len() as u32,
                None => 0,
            },
            // CR 903.8. The current count includes any completed
            // recast before resolution, even if the first spell left.
            Amount::TriggeringCommanderCasts => self.facts.paid_commander.map_or(0, |id| {
                st.players
                    .iter()
                    .filter_map(|p| p.commander_casts.get(&id).copied())
                    .fold(0, u32::saturating_add)
            }),
            Amount::TriggeringSpellManaValue => self.facts.spell_value(st, self.subject),
            Amount::TriggeringSpellX => self
                .subject
                .and_then(|id| st.stack_with_lki(id))
                .map_or(0, |(spell, _)| spell.x),
            Amount::TriggeringPlayerCounters(kind) => self
                .facts
                .player
                .map_or(0, |p| st.player(p).counters_of(*kind)),
            Amount::TriggeringPlayerLifeShortfall(threshold) => {
                self.facts.life_shortfall(st, *threshold)
            }
            Amount::TriggeringSpellManaShortfall => self.facts.mana_shortfall(st, self.subject),
            Amount::LifeLostThisWay => self.life_lost,
            Amount::Outcome(which) => self
                .work
                .iter()
                .rev()
                .find_map(|w| match w {
                    Work::Outcome(n) => Some(*n),
                    Work::DiceCounts { odd, even, maximum } => match which {
                        card_model::Outcome::OddDice => Some(*odd),
                        card_model::Outcome::EvenDice => Some(*even),
                        card_model::Outcome::MaximumDice => Some(*maximum),
                        _ => None,
                    },
                    Work::ChosenRoll { chosen, other } => match which {
                        card_model::Outcome::ChosenRoll => Some(*chosen),
                        card_model::Outcome::OtherRoll => Some(*other),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or_default(),
            // CR 608.2: this resolution has begun and counts; a copy of the ability counts
            // for the same one.
            Amount::ResolvedThisTurn => self.ability.map_or(0, |a| {
                st.resolved_this_turn
                    .iter()
                    .find(|r| r.source == self.source && r.ability == st.catalog.printed_ability(a))
                    .map_or(0, |r| r.times)
            }),
            // CR 608.2h: on the source as it is, or as it last existed on the battlefield.
            Amount::AllCountersOnThis => self.source_chars(st).map_or(0, |c| {
                c.counters
                    .iter()
                    .fold(0u32, |sum, (_, n)| sum.saturating_add(*n))
            }),
            Amount::CountersOnThis(kind) => self
                .source_chars(st)
                .and_then(|c| c.counters.iter().find(|(k, _)| k == kind).map(|(_, n)| *n))
                .unwrap_or(0),
            // CR 608.2h: counted as the effect is applied.
            Amount::TargetPlayerDamage => self
                .player(st, k, PlayerRef::Target(0))
                .map_or(0, |p| st.player(p).damage_received_this_turn),
            Amount::TargetPlayerDiscards => self
                .player(st, k, PlayerRef::Target(0))
                .map_or(0, |p| st.player(p).discarded_this_turn),
            Amount::TargetPlayerLifeLost => self
                .player(st, k, PlayerRef::Target(0))
                .map_or(0, |p| st.player(p).life_lost_this_turn),
            Amount::DrawnBy(PlayerRef::You) => st.player(you).drawn_this_turn,
            Amount::DrawnBy(who) => self
                .player(st, k, *who)
                .map_or(0, |p| st.player(p).drawn_this_turn),
            // CR 107.1b, 401.3, 608.2h. Read the public amount at
            // this instruction, even when the trigger is older.
            Amount::LibraryOf(PlayerRef::You) => crate::players::library_size(st, you) as u32,
            Amount::LibraryOf(who) => self
                .player(st, k, *who)
                .map_or(0, |p| crate::players::library_size(st, p) as u32),
            Amount::LifeOf(PlayerRef::You) => st.player(you).life.max(0) as u32,
            Amount::LifeOf(who) => self
                .player(st, k, *who)
                .map_or(0, |p| st.player(p).life.max(0) as u32),
            Amount::HandOf(PlayerRef::You) => st.zones.hands[you.index()].len() as u32,
            Amount::HandOf(who) => self
                .player(st, k, *who)
                .map_or(0, |p| st.zones.hands[p.index()].len() as u32),
            // D-115: as if the player it is counted for were "you" (none: nothing to count).
            Amount::PerPlayer(inner) => that.map_or(0, |p| self.amount_as(st, k, inner, p, None)),
            Amount::CountersOnTarget { slot, kind } => self.target_known(k, *slot).map_or(0, |t| {
                t.chars
                    .counters
                    .iter()
                    .filter(|(k, _)| kind.is_none_or(|v| v == *k))
                    .fold(0u32, |sum, (_, n)| sum.saturating_add(*n))
            }),
            Amount::ActivationManaFrom(source) => self
                .object
                .and_then(|id| st.stack_object(id))
                .map_or(0, |so| so.facts.paid_from.units(*source)),
            Amount::CastSnowMana => st
                .stack_object(self.source)
                .map_or(0, |so| so.facts.paid_from.snow),
            Amount::ManaSpentOnTarget(slot) => self
                .target_known(k, *slot)
                .filter(|t| t.spell)
                .map_or(0, |t| t.chars.spent_to_cast.total()),
            // D-2181, CR 608.2b. No slot-size limit on a variable
            // target group. A departed target contributes nothing.
            Amount::TargetManaTotal => (0..self.targets[k].len())
                .filter_map(|i| match self.target_at(st, k, i)? {
                    Target::Object(id) if st.object(id).zone == Zone::Graveyard => {
                        Some(chars(st, id).mana_value())
                    }
                    _ => None,
                })
                .fold(0, u32::saturating_add),
            Amount::TargetPowerExcess { slot } => {
                let target = self
                    .target_known(k, *slot)
                    .and_then(|info| info.power)
                    .unwrap_or(0);
                let source = self.source_chars(st).and_then(|c| c.power).unwrap_or(0);
                (i64::from(target) - i64::from(source)).max(0) as u32
            }
            Amount::OfTarget { slot, what } => {
                self.target_known(k, *slot).map_or(0, |t| match what {
                    card_model::Measure::Power => t.power.unwrap_or(0).max(0) as u32,
                    card_model::Measure::Toughness => t.toughness.unwrap_or(0).max(0) as u32,
                    card_model::Measure::ColorCount => t.chars.colors.len() as u32,
                    card_model::Measure::ManaValue => t.mana_value,
                })
            }
            // Arithmetic and tests on amounts that may themselves need this resolution.
            Amount::Calc(base, card_model::Calc::Remainder(d))
                if matches!(base.as_ref(), Amount::AllCountersOnThis) =>
            {
                self.source_chars(st).map_or(0, |c| {
                    crate::layers::counter_remainder(c.counters.iter().map(|(_, n)| *n), *d)
                })
            }
            Amount::Calc(base, op) => op.apply(self.amount_as(st, k, base, you, that)),
            Amount::IfAtLeast {
                test,
                at_least,
                then,
                otherwise,
            } => {
                if self.amount_as(st, k, test, you, that) >= *at_least {
                    *then
                } else {
                    *otherwise
                }
            }
            // CR 707.10, 707.12. A spell copy has no cast event.
            // A copy of a card that was actually cast does have one.
            Amount::AtCast(_) => st
                .objects
                .get(&self.source)
                .and_then(|o| o.arrived.cast)
                .map_or(0, |_| self.facts.amount),
            Amount::OtherSpellManaValue => {
                // CR 202.3e, 601.2i, 707.10 (2026-11-06).
                // The cast snapshots retain each X. Remove this
                // spell once only if its controller actually cast
                // it, including when cast from a copy of a card.
                let total: u64 = st
                    .player(you)
                    .cast_this_turn
                    .iter()
                    .map(|cast| u64::from(cast.chars.mana_value()))
                    .sum();
                let own = st
                    .objects
                    .get(&self.source)
                    .filter(|o| {
                        o.zone == Zone::Stack
                            && o.arrived.turn == st.turn.turn_number
                            && o.arrived.cast.is_some_and(|cast| cast.by == you)
                    })
                    .map_or(0, |_| chars(st, self.source).mana_value());
                total
                    .saturating_sub(u64::from(own))
                    .min(u64::from(u32::MAX)) as u32
            }
            Amount::TimesKicked => st
                .stack_object(self.source)
                .map_or(self.facts.amount, |so| so.multikicker()),
            Amount::IfBlighted { then, otherwise } => {
                if st.stack_object(self.source).is_some_and(|s| {
                    matches!(
                        s.optional,
                        Some(
                            card_model::OptionalCostKind::Blight
                                | card_model::OptionalCostKind::BlightAllModes
                        )
                    )
                }) {
                    *then
                } else {
                    *otherwise
                }
            }
            Amount::IfWaterbent { then, otherwise } => {
                if st
                    .stack_object(self.source)
                    .is_some_and(|s| s.optional == Some(card_model::OptionalCostKind::Waterbend))
                {
                    *then
                } else {
                    *otherwise
                }
            }
            Amount::ChosenOrRevealedPower { otherwise } => {
                let Some(spell) = st
                    .stack_object(self.source)
                    .filter(|s| s.optional == Some(card_model::OptionalCostKind::RevealOrChoose))
                else {
                    return *otherwise;
                };
                let object = if let Some(shown) = spell.revealed_payment.as_deref() {
                    Some(shown.last.clone().unwrap_or_else(|| chars(st, shown.card)))
                } else {
                    self.subject_chars(st)
                };
                object.and_then(|c| c.power).unwrap_or(0).max(0) as u32
            }
            Amount::IfBargained {
                then,
                otherwise,
                times_x,
            } => {
                let n = if st
                    .stack_object(self.source)
                    .is_some_and(|s| s.optional == Some(card_model::OptionalCostKind::Bargain))
                {
                    *then
                } else {
                    *otherwise
                };
                if *times_x {
                    n.saturating_mul(self.x)
                } else {
                    n
                }
            }
            Amount::IfKicked { then, otherwise } => {
                if st.stack_object(self.source).is_some_and(|s| s.kicked()) {
                    *then
                } else {
                    *otherwise
                }
            }
            // CR 601.2a, 707.10: use the casting event, not an alternative
            // cost. A spell copy on the stack has no such event.
            Amount::IfForetold { then, otherwise } => {
                if st
                    .objects
                    .get(&self.source)
                    .and_then(|o| o.arrived.cast)
                    .is_some_and(|c| c.foretold)
                {
                    *then
                } else {
                    *otherwise
                }
            }
            Amount::IfCastFrom {
                zone,
                then,
                otherwise,
            } => {
                let cast = st.objects.get(&self.source).and_then(|o| o.arrived.cast);
                if cast.is_some_and(|c| c.from == Zone::from_affect(*zone)) {
                    self.amount_as(st, k, then, you, that)
                } else {
                    *otherwise
                }
            }
            // CR 400.7j, 608.2h. Ask only about the remembered
            // permanents now present, including their current types.
            Amount::Count(sel) if sel.noted.is_some() => self.matching(st, sel).len() as u32,
            Amount::Count(sel) if sel.combat_relation.is_some() => self
                .battlefield_context(st)
                .matching(st, sel, self.source, you)
                .len() as u32,
            Amount::Count(sel) if sel.attachment.is_some() && !st.still_there(self.source) => {
                crate::layers::count_matching(st, sel, self.source, you, self.last_source(st))
            }
            Amount::SourceToughness => self
                .source_chars(st)
                .and_then(|c| c.toughness)
                .unwrap_or(0)
                .max(0) as u32,
            Amount::Count(_)
            | Amount::TotalPower(_)
            | Amount::Among { .. }
            | Amount::BattlefieldAndGraveyards(_)
            | Amount::CountPair { .. }
            | Amount::ExtremeCountPair { .. }
            | Amount::MostControlled { .. }
            | Amount::FewestControlled { .. }
            | Amount::ChosenGraveyardSize
            | Amount::LargestGraveyard(_)
            | Amount::LargestHand(_)
            | Amount::MostDrawnThisTurn(_)
            | Amount::OpponentsDealtCombatDamage
            | Amount::OpponentsWithLargerHands
            | Amount::PlayersWithHandAtMost(_)
            | Amount::OpponentsWithHandAtMost(_)
            | Amount::PlaneswalkerActivationsThisTurn
            | Amount::SacrificedThisTurn(_)
            | Amount::AllSacrificedThisTurn(_)
            | Amount::DiscardsThisTurn(_)
            | Amount::PlayersWhoDiscardedThisTurn
            | Amount::OpponentDrawsThisTurn
            | Amount::LifeBelowStarting
            | Amount::CommanderCasts
            | Amount::LinkedCardCount
            | Amount::OpponentsWithDraws(_)
            | Amount::OpponentsWithLandEntries(_)
            | Amount::OpponentsAttackedThisCombat
            | Amount::PlayersBeingAttacked(_)
            | Amount::OpponentsAttackedThisTurn
            | Amount::StartingLife
            | Amount::YourSpeed
            | Amount::CompletedDungeons
            | Amount::PlayersWithMore { .. }
            | Amount::HasInitiative
            | Amount::CardsInExileOwnedBy(_)
            | Amount::AllCardsInExile
            | Amount::OwnedExileWithCounter(_)
            | Amount::Revolt
            | Amount::Void
            | Amount::CastThisTurn { .. }
            | Amount::CastThisTurnFrom(_)
            | Amount::InGraveyards { .. }
            | Amount::CardsIn { .. }
            | Amount::Domain
            | Amount::Party
            | Amount::ControlsLands(_)
            | Amount::Devotion(_)
            | Amount::Greatest { .. }
            | Amount::GreatestCommanderManaValue
            | Amount::GreatestCommanderInPlayOrCommand
            | Amount::GreatestExileManaValue
            | Amount::HandSize
            | Amount::LifeTotal
            | Amount::AllUnspentMana
            | Amount::UnspentMana(_)
            | Amount::Players(_)
            | Amount::LifeAmong { .. }
            | Amount::PlayerCounters { .. }
            | Amount::Monarch(_)
            | Amount::TemptationsAsBearer
            | Amount::HaveRingBearer
            | Amount::CitysBlessing
            | Amount::EnduringStory
            | Amount::AllAttackersDeclared
            | Amount::AttackersDeclared
            | Amount::NoncombatDamageOfColor(_)
            | Amount::MaxOpponentDamageThisTurn
            | Amount::DamageToOpponents
            | Amount::NoncombatDamageToOpponents
            | Amount::LifeThisTurn { .. }
            | Amount::PlayersWhoLost
            | Amount::PlayersWhoLostLife
            | Amount::PlayersWithGraveyardAtLeast(_)
            | Amount::OpponentsWhoLostLife
            | Amount::OpponentsWithLessLife
            | Amount::EnergyRemovedThisTurn
            | Amount::DescentsThisTurn
            | Amount::CountersPlacedThisTurn(_)
            | Amount::EnteredThisTurn { .. } => {
                crate::layers::count_amount(st, a, self.source, you)
            }
            Amount::CastTotalManaSpent
            | Amount::CastManaType(_)
            | Amount::Converge
            | Amount::CounterKindsOnThis => {
                crate::layers::count_amount_from(st, a, self.source, you, self.last_source(st))
            }
            Amount::RingBearerPower => st
                .ring_bearer(you)
                .map(|id| chars(st, id))
                .filter(|c| c.is(CardType::Creature))
                .and_then(|c| c.power)
                .unwrap_or(0)
                .max(0) as u32,
            // CR 603.6a, 608.2i. Use the same snapshots as other
            // entry counts but exclude this trigger's subject. An
            // entrant that left and returned has two identities.
            Amount::OtherEntrantsThisTurn(kind) => st
                .zone_entries
                .iter()
                .filter(|entry| {
                    entry.to == Zone::Battlefield
                        && Some(entry.new) != self.subject
                        && entry.lki.controller == you
                        && entry.lki.chars.has_subtype(kind.name())
                })
                .count() as u32,
            Amount::SourceDamageByYouThisTurn => self
                .source_chars(st)
                .and_then(|c| c.damage_history?.by_controller.get(&you).copied())
                .unwrap_or(0),
            Amount::SourceDamageReceivedThisTurn => self
                .source_chars(st)
                .map_or(0, |c| c.damage_received_this_turn()),
            // CR 731.2, 608.2h. Each mutation adds a component.
            // Copy effects can give abilities without adding a component.
            // CR 607.3. Read the original source's links now, even
            // if the ability was copied or the source has departed.
            Amount::LinkedCardsManaValue => self
                .linked_cards(st)
                .into_iter()
                .map(|id| chars(st, id).mana_value())
                .fold(0, u32::saturating_add),
            Amount::TimesMutated => {
                if st.still_there(self.source) {
                    st.object(self.source).merged.len() as u32
                } else {
                    self.last_source(st).map_or(0, |c| c.mutations)
                }
            }
            Amount::SourcePower => self
                .source_chars(st)
                .and_then(|c| c.power)
                .unwrap_or(0)
                .max(0) as u32,
            // D-113: the most of those cards one player owns.
            // D-614. Only the objects of this delayed trigger,
            // checked again when damage is determined (CR 603.7c).
            Amount::PerCardStillExiled(n) => n.saturating_mul(
                self.noted
                    .iter()
                    .filter(|card| {
                        card.at == Zone::Exile
                            && card.findable
                            && st
                                .objects
                                .get(&card.object)
                                .is_some_and(|o| o.zone == Zone::Exile)
                    })
                    .count() as u32,
            ),
            // CR 701.9. The preceding Note can record at most
            // one discard per opponent, including a move to exile.
            Amount::OpponentsUnableToDiscard => self
                .amount_as(
                    st,
                    k,
                    &Amount::Players(card_model::Who::Opponent),
                    you,
                    that,
                )
                .saturating_sub(self.noted.len() as u32),
            Amount::GraveyardArrivalTypes => {
                let mut types = self.facts.departed_graveyard_types.unwrap_or_default();
                for card in &self.noted {
                    if let Some(c) = self.noted_chars(st, card) {
                        types.include(&c.card_types);
                    }
                }
                types.count()
            }
            Amount::DistinctTypesDiscarded => self
                .noted
                .iter()
                .filter_map(|card| self.noted_chars(st, card))
                .flat_map(|c| c.card_types)
                .collect::<alloc::collections::BTreeSet<_>>()
                .len() as u32,
            Amount::NotedInGraveyard(kind) => self
                .noted
                .iter()
                .filter(|n| {
                    st.objects.get(&n.object).is_some_and(|o| {
                        o.zone == Zone::Graveyard
                            && !o.is_token
                            && kind.is_none_or(|t| chars(st, n.object).card_types.contains(&t))
                    })
                })
                .count() as u32,
            Amount::NotedExiledPermanents => {
                // CR 713.8e. One departure may produce several new
                // objects. Count the departures for this batch only.
                let group = self
                    .noted
                    .iter()
                    .map(|n| n.object)
                    .collect::<alloc::collections::BTreeSet<_>>();
                st.zone_entries
                    .iter()
                    .filter(|entry| {
                        entry.from == Some(Zone::Battlefield)
                            && entry.to == Zone::Exile
                            && group.contains(&entry.new)
                    })
                    .filter_map(|entry| entry.old)
                    .collect::<alloc::collections::BTreeSet<_>>()
                    .len() as u32
            }
            Amount::NotedMostOfOnePlayer => {
                let mut per: alloc::collections::BTreeMap<PlayerId, u32> = Default::default();
                for n in &self.noted {
                    if let Some(o) = st.objects.get(&n.object) {
                        *per.entry(o.owner).or_default() += 1;
                    }
                }
                per.values().copied().max().unwrap_or(0)
            }
            Amount::Noted(sels) => self
                .noted
                .iter()
                .filter(|n| {
                    sels.is_empty()
                        || self.noted_chars(st, n).is_some_and(|c| {
                            st.objects.get(&n.object).is_some_and(|o| {
                                sels.iter().any(|s| {
                                    (!s.other || !n.was_source)
                                        && crate::layers::matches(st, s, &c, o, self.source, you)
                                })
                            })
                        })
                })
                .count() as u32,
            // D-2001. Read current characteristics in exile. Ignore
            // other cards there and the departed creatures' old power.
            Amount::GreatestPowerExiled => self
                .noted
                .iter()
                .filter(|n| {
                    st.objects
                        .get(&n.object)
                        .is_some_and(|o| o.zone == Zone::Exile && crate::copy::is_face_up_card(o))
                })
                .map(|n| chars(st, n.object))
                .filter(|c| c.is(CardType::Creature))
                .filter_map(|c| c.power)
                .max()
                .unwrap_or(0)
                .max(0) as u32,
            // D-1682. Only actual departures have a before snapshot.
            // Compare signed powers, then floor the final life gain.
            Amount::GreatestManaValueDiscarded => self
                .noted
                .iter()
                .filter_map(|card| self.noted_chars(st, card))
                .map(|c| c.mana_value())
                .max()
                .unwrap_or(0),
            Amount::GreatestPowerSacrificed => self
                .noted
                .iter()
                .filter_map(|n| n.before.as_ref()?.power)
                .max()
                .unwrap_or(0)
                .max(0) as u32,
            Amount::NotedTotal(what) => self
                .noted
                .iter()
                .filter_map(|n| self.noted_chars(st, n))
                .map(|c| match what {
                    // CR 107.1b. Negative power contributes to a total.
                    // Clamp only the result, never each summand.
                    Measure::Power => i64::from(c.power.unwrap_or(0)),
                    Measure::Toughness => i64::from(c.toughness.unwrap_or(0)),
                    Measure::ColorCount => c.colors.len() as i64,
                    Measure::ManaValue => i64::from(c.mana_value()),
                })
                .sum::<i64>()
                .clamp(0, i64::from(u32::MAX)) as u32,
        }
    }

    /// D-190. CR 608.2h. Freeze this comparison once at the instruction,
    /// before matching any cards or presenting any choices.
    pub(super) fn fix_mana_value(&self, st: &GameState, k: usize, s: &mut card_model::Selector) {
        use card_model::ManaValueTest;
        if let Some(a) = s.mana_value_at_most.take() {
            // CR 107.1b. A comparison uses negative power as is.
            // There is no card with a lower or equal mana value.
            let power = match *a {
                Amount::TriggeringPower => self.subject_chars(st),
                Amount::SourcePower => self.source_chars(st),
                _ => None,
            }
            .and_then(|c| c.power);
            let v = match power {
                Some(p) if p < 0 => {
                    s.mana_value_min = Some(1);
                    s.mana_value_max = Some(0);
                    return;
                }
                Some(p) => p as u32,
                None => self.amount(st, k, &a),
            };
            s.mana_value_max = Some(s.mana_value_max.map_or(v, |m| m.min(v)));
        }
        if let Some(test) = s.mana_value_test.take() {
            match *test {
                ManaValueTest::LessThanDeparted
                | ManaValueTest::LessThanDepartedOther
                | ManaValueTest::AtMostControllerGraveyard
                | ManaValueTest::AtMostSourcePower
                | ManaValueTest::BelowSourcePower
                | ManaValueTest::AtMostGraveyardPermanents
                | ManaValueTest::AtMostLifeGained
                | ManaValueTest::AtMostLifeLost
                | ManaValueTest::AtMostControlledSubtype(_)
                | ManaValueTest::AtMostTriggeringSpellManaValue => {
                    unreachable!("validated only on a target")
                }
                ManaValueTest::Exactly(a) => {
                    let v = self.amount(st, k, &a);
                    s.mana_value_min = Some(v);
                    s.mana_value_max = Some(v);
                }
                ManaValueTest::GreaterThan(a) => {
                    let v = self.amount(st, k, &a);
                    s.mana_value_min = Some(v.saturating_add(1));
                    if v == u32::MAX {
                        s.mana_value_max = Some(0);
                    }
                }
                ManaValueTest::LessThan(a) => {
                    let v = self.amount(st, k, &a);
                    // Strictly below zero has no matches, including lands.
                    s.mana_value_max = Some(v.saturating_sub(1));
                    if v == 0 {
                        s.mana_value_min = Some(1);
                    }
                }
            }
        }
    }

    /// Fix every alternative before testing any object.
    pub(super) fn fix_mana_values(
        &self,
        st: &GameState,
        k: usize,
        mut cards: Vec<card_model::Selector>,
    ) -> Vec<card_model::Selector> {
        for s in &mut cards {
            self.fix_mana_value(st, k, s);
        }
        cards
    }
}
