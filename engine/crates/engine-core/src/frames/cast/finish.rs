//! CR 601.2h–i, 602.2b, 603.3d. Pay the locked cost and complete the announcement.

use super::*;

impl CastFrame {
    pub(super) fn pay_source_and_sacrifice(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
        return_next: Option<bool>,
    ) -> StageResult {
        // CR 601.2h. Replacement processing of the first move
        // finishes before we construct the second event.
        let returning = match return_next {
            Some(next) => {
                self.stage = CastStage::Paid;
                next
            }
            None => {
                let first = matches!(
                    input.take().expect("order chosen").picked_one(),
                    Some(OptionDesc::Accept)
                );
                self.stage = CastStage::PaySourceAndSacrifice {
                    return_next: Some(!first),
                };
                first
            }
        };
        let event = if returning {
            Proposed::moving(cost_source(&self.source), Zone::Hand, MoveCause::Rule)
        } else {
            Proposed::moving(self.pay_sacrifice[0], Zone::Graveyard, MoveCause::Sacrifice)
        };
        Break(Flow::Continue(vec![
            Frame::Cast(self),
            Frame::Apply(ApplyFrame::new(st, vec![event])),
        ]))
    }

    pub(super) fn random_discard(mut self: Box<Self>, st: &mut GameState, n: u32) -> StageResult {
        let hand = st.zones.hands[self.player.index()].clone();
        assert!(hand.len() >= n as usize, "unpayable random discard");
        let events = crate::actions::pick_at_random(st, hand, n as usize)
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Discard))
            .collect();
        let pay = Frame::Apply(ApplyFrame::new(st, events));
        self.stage = CastStage::Paid;
        Break(Flow::Continue(vec![Frame::Cast(self), pay]))
    }

    /// CR 601.2h: pay, including replaceable events (D-123).
    pub(super) fn finish(
        mut self: Box<Self>,
        st: &mut GameState,
        prop: Proposal,
        removal: Vec<(ObjectId, card_model::CounterKind, u32)>,
        life_recipient: Option<PlayerId>,
    ) -> Flow {
        let p = self.player;
        let req = self.pool_price(st, self.requirement(&prop));
        let (tap, sacrifice, life) = (prop.tap, prop.sacrifice, prop.extra.life);
        if req.total() > 0 {
            // CR 106.6, 601.2h (D-110): which floating mana pays — as chosen where that was
            // a real choice, otherwise restricted mana first (it is the least useful to
            // keep), then plain mana, then mana whose riders don't apply here.
            let payee = self.payee();
            let on = payee_object(payee);
            let mut release: Vec<(u32, u32)> = Vec::new();
            let mut ordinary = req;
            let mut allocated = self.generic;
            for &(index, n) in &self.nongeneric {
                if n == 0 {
                    continue;
                }
                let t = st.player(p).restricted_mana[index as usize].mana;
                allocated[t.index()] += credit_symbol(&mut ordinary, t, n);
                release.push((index, n));
            }
            let mut origins = Vec::new();
            let mut riders: Vec<(u32, u32)> = Vec::new();
            for t in ManaType::ALL {
                let need = ordinary.specific[t.index()] + self.generic[t.index()];
                if need == 0 {
                    continue;
                }
                let picks = match self.spend.iter().find(|(x, _)| *x == t) {
                    Some((_, picks)) => picks.clone(),
                    None => default_spend(&spend_groups(st, p, prop.spend_on(payee), t), need),
                };
                for (kind, n) in picks {
                    match kind {
                        PoolKind::Plain => {}
                        PoolKind::Restricted(i) => release.push((i, n)),
                        PoolKind::Rider(i) => riders.push((i, n)),
                        PoolKind::Origin(i) => origins.push((i, n)),
                    }
                }
            }
            // What the spent mana carries, as it was before it left the pool.
            let carried: Vec<(crate::state::CarriedMana, u32)> = release
                .iter()
                .map(|&(i, n)| (st.player(p).restricted_mana[i as usize].clone(), n))
                .chain(
                    riders
                        .iter()
                        .map(|&(i, n)| (st.player(p).rider_mana[i as usize].clone(), n)),
                )
                .collect();
            for (unit, n) in &carried {
                self.paid_from
                    .record(unit.origin, *n, &mut self.paid_sources);
            }
            // Last first: an emptied entry is removed.
            origins.sort_by_key(|&(i, _)| core::cmp::Reverse(i));
            for (entry, amount) in origins {
                self.paid_from.record(
                    st.player(p).origin_mana[entry as usize].origin,
                    amount,
                    &mut self.paid_sources,
                );
                execute(
                    st,
                    GameAction::SpendOriginMana {
                        player: p,
                        entry,
                        amount,
                    },
                );
            }
            release.sort_by_key(|&(i, _)| core::cmp::Reverse(i));
            riders.sort_by_key(|&(i, _)| core::cmp::Reverse(i));
            for (entry, amount) in release {
                execute(
                    st,
                    GameAction::ReleaseRestrictedMana {
                        player: p,
                        entry,
                        amount,
                        on,
                    },
                );
            }
            for (entry, amount) in riders {
                execute(
                    st,
                    GameAction::SpendRiderMana {
                        player: p,
                        entry,
                        amount,
                        on,
                    },
                );
            }
            execute(
                st,
                GameAction::PayMana {
                    note_for: match self.source {
                        CastSource::Ability { ability, .. }
                            if matches!(st.catalog.ability(ability), AbilityDef::Activated {
                                body: Body::Effect(card_model::Mode {effect: card_model::Effect::Seq(steps),..}), ..
                            } if matches!(steps.last(), Some(card_model::Effect::NoteActivationMana))) =>
                        {
                            self.object
                        }
                        _ => None,
                    },
                    spell: match payee {
                        Some(Payee::Spell(id) | Payee::SpellFace(id, _)) => Some(id),
                        _ => None,
                    },
                    player: p,
                    requirement: req,
                    generic: allocated,
                },
            );
            if let Some(payee) = payee {
                spend_riders(st, p, payee, self.object, &carried, &mut self.mana_haste);
            }
        }
        // CR 701.67c. Include a payment of zero and payments made
        // entirely with mana. A declined optional cost never gets here.
        if prop.extra.waterbend {
            crate::actions::bend(st, p, crate::turn::Bend::Water);
        }
        if let Some(source) = tap {
            execute(
                st,
                GameAction::Tap {
                    object: source,
                    cause: crate::events::TapCause::Cost,
                },
            );
            // D-1470, CR 601.2h. Exertion is a separate payment.
            // It has no linked attack trigger (CR 701.43d).
            if prop.extra.exert_self {
                execute(
                    st,
                    GameAction::Exert {
                        player: p,
                        object: source,
                        linked: None,
                    },
                );
            }
        }
        if prop.extra.unattach_self {
            let object = equipment_for_cost(&self.source).expect("reserved Equipment");
            debug_assert!(st.object(object).attached_to.is_some());
            if object != cost_source(&self.source) {
                execute(
                    st,
                    GameAction::SetAbilitySubject {
                        ability: self.object.expect("activation"),
                        object,
                    },
                );
            }
            execute(st, GameAction::Unattach { object });
        }
        // CR 702.184a. The chosen object, not its power, is fixed
        // here. Reuse the usual subject and its LKI tracking.
        if let CastSource::Ability { ability, .. } = &self.source
            && st.catalog.ability(*ability).station_threshold().is_some()
            && let [creature] = self.pay_tap.as_slice()
        {
            execute(
                st,
                GameAction::SetAbilitySubject {
                    ability: self.object.expect("activated ability"),
                    object: *creature,
                },
            );
        }
        // CR 702.122b,e. Crewing happens when the cost is paid,
        // independently of whether the Vehicle becomes crewed.
        if prop.extra.crew.is_some()
            && let CastSource::Ability { source, .. } = &self.source
            && chars(st, *source).has_subtype("Vehicle")
        {
            execute(
                st,
                GameAction::NoteCrew {
                    ability: self.object.expect("crew activation"),
                    vehicle: *source,
                    crew: self.pay_tap.clone(),
                },
            );
        }
        // CR 702.171c. Saddling is part of payment. The separate
        // designation on the mount waits for the ability to resolve.
        if prop.extra.saddle.is_some()
            && let CastSource::Ability { source, .. } = &self.source
        {
            execute(
                st,
                GameAction::NoteSaddlers {
                    mount: *source,
                    riders: self.pay_tap.clone(),
                },
            );
        }
        // "Tap an untapped creature you control", crew (CR 601.2h, 702.122a).
        if prop.extra.untap.is_some() {
            execute(
                st,
                GameAction::UntapTogether {
                    objects: self.pay_tap.clone(),
                    cause: crate::events::TapCause::Cost,
                },
            );
        } else if !self.pay_tap.is_empty() {
            execute(
                st,
                GameAction::TapTogether {
                    cause: crate::events::TapCause::Cost,
                    objects: self.pay_tap.clone(),
                },
            );
        }
        // CR 700.2a–b. Commit only successfully announced choices. Later
        // triggers in the same group see the choice before it resolves.
        if let Some(restriction) = prop.body.as_ref().and_then(Body::restriction)
            && let Some((source, ability)) = self.source.mode_key()
            && let [mode] = self.modes.as_slice()
        {
            execute(
                st,
                GameAction::NoteMode {
                    source,
                    ability,
                    mode: *mode,
                    restriction,
                },
            );
        }
        if let CastSource::Ability { ability, .. } = &self.source
            && matches!(
                st.catalog.ability(*ability),
                AbilityDef::Activated { equip: true, .. }
            )
        {
            execute(st, GameAction::NoteEquip { player: p });
        }
        // CR 602.5b (D-119): one more activation of an ability with a limit on its use.
        if let CastSource::Ability { source, ability } = &self.source
            && (matches!(
                st.catalog.ability(*ability),
                AbilityDef::Activated { limit: Some(_), .. }
            ) || ability.gained_from.is_some()
                && st
                    .objects
                    .get(source)
                    .is_some_and(|o| o.craft_grant(*ability)))
        {
            execute(
                st,
                GameAction::NoteActivated {
                    source: *source,
                    ability: *ability,
                },
            );
        }
        // The rest of the cost, paid at once (CR 601.2h). Sacrifices (CR 701.21a), discards
        // and life are events like any other: they go through the replacement pipeline
        // and can trigger ("dies", "whenever you discard", "whenever you lose life").
        let on_battlefield = |st: &GameState, id: &ObjectId| {
            st.objects
                .get(id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        };
        let paid_for = match self.source {
            CastSource::Payment { resolving, .. } => resolving,
            _ => self.object,
        };
        // CR 702.188a, 608.2h. Capture only the price used by this
        // spell. The returned creature could even be a token copy.
        if let Some(spell) = self.object
            && let [returned] = self.pay_return.as_slice()
            && on_battlefield(st, returned)
            && self.alt.is_some_and(|a| {
                matches!(
                    crate::frames::altcost::alt_cost(st, a).kind,
                    card_model::AltKind::WebSlinging
                )
            })
            && crate::layers::abilities(st, spell).iter().any(|(_, a)| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        with: card_model::ReplaceWith::EntersWithReturnedManaValue,
                        ..
                    }
                )
            })
        {
            execute(
                st,
                GameAction::NoteReturnedManaValue {
                    spell,
                    returned: *returned,
                },
            );
        }
        // CR 702.49c, 702.190b. Record the defender before the
        // return removes the creature from combat. No target is chosen.
        if let Some(object) = paid_for
            && let [returned] = self.pay_return.as_slice()
            && let Some(attack) = st
                .combat
                .as_ref()
                .and_then(|combat| combat.attackers.iter().find(|a| a.attacker == *returned))
        {
            let defender = match attack.planeswalker.or(attack.battle) {
                Some(walker) => crate::events::DamageTarget::Object(walker),
                None => crate::events::DamageTarget::Player(attack.defender),
            };
            if st
                .stack_object(object)
                .is_some_and(|so| so.ninjutsu.is_some())
            {
                execute(
                    st,
                    GameAction::NinjutsuPaid {
                        ability: object,
                        defender,
                    },
                );
            } else if crate::frames::altcost::sneak(st, self.alt)
                && crate::layers::chars(st, object).is_permanent_type()
            {
                execute(
                    st,
                    GameAction::SneakPaid {
                        spell: object,
                        defender,
                    },
                );
            }
        }
        if (sacrifice.is_some() || !self.pay_sacrifice.is_empty())
            && let Some(object) = paid_for
        {
            // CR 608.2h: snapshot the source too if it is itself the cost.
            // The final batch of sacrifices hasn't moved anything yet.
            let copying = matches!(&self.source, CastSource::Ability { ability,.. }
                if st.catalog.ability(*ability).copies_sacrificed_permanent());
            // CR 118.8. The first choice for a permission's cost
            // does not feed references to the spell's own sacrifice.
            let separate = self.sacrifice_land
                || self.zone_permission.is_some_and(|(_, id)| {
                    matches!(
                        st.catalog.ability(id),
                        AbilityDef::PlayerRule {
                            rule: card_model::PlayerRule::ZoneSpell(
                                card_model::ZoneSpell::TopForNonland
                            ),
                            ..
                        }
                    )
                });
            let sacrifices = sacrifice
                .iter()
                .chain(
                    self.pay_sacrifice
                        .iter()
                        .skip(usize::from(separate) + prop.casualties),
                )
                .filter(|id| on_battlefield(st, id))
                .map(|&id| {
                    if copying {
                        crate::copy::snapshot(st, id)
                    } else {
                        chars(st, id)
                    }
                })
                .collect();
            execute(st, GameAction::SetSacrifices { object, sacrifices });
        }
        // CR 702.153b. A separate grant is its own cost. Preserve
        // the printed sacrifice's identities above for linked effects.
        let casualty_payments = self.casualty_payments(&prop);
        let mut events: Vec<Proposed> = sacrifice
            .iter()
            .chain(self.pay_sacrifice.iter())
            .filter(|_| casualty_payments.is_none())
            .filter(|id| on_battlefield(st, id))
            .map(|&id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
            .collect();
        // CR 701.68, 118.11. This is a cost, even during the
        // resolution of a trigger. Apply counter replacements.
        if let Some((object, count)) = self.pay_blight.zip(prop.extra.blight)
            && count > 0
        {
            events.insert(
                0,
                Proposed::PutCounters {
                    from_effect: false,
                    by: Some(p),
                    object,
                    kind: card_model::CounterKind::MinusOne,
                    count,
                },
            );
        }
        // CR 601.2h, 701.17. This activation tapped first. Apply
        // replacements to the entire mill, as on resolution.
        if prop.extra.mill > 0 {
            events.push(Proposed::Mill {
                player: p,
                count: prop.extra.mill,
                order: false,
            });
        }
        // D-1122. A whole-hand cost uses the payer's current hand
        // and the same simultaneous discard payment as chosen cards.
        let discard = if prop.extra.discard_hand {
            &st.zones.hands[p.index()]
        } else {
            &self.pay_discard
        };
        events.extend(
            discard
                .iter()
                .filter(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Hand))
                .map(|&id| {
                    let mut discard = Proposed::moving(id, Zone::Graveyard, MoveCause::Discard);
                    // D-1743. A cost imposed by another player's spell
                    // can cause a discard even if payment is optional.
                    if let CastSource::Payment {
                        resolving: Some(id),
                        ..
                    } = self.source
                        && let Some(spell) = st.stack_object(id)
                    {
                        discard.note_discard_cause(st, spell.controller);
                    }
                    discard
                }),
        );
        // CR 701.4a, 607.2q. Only the selected hand card is
        // revealed. The link initially belongs to the spell.
        if let Some(id) = self.pay_behold
            && prop.extra.choose_permanent.is_some()
        {
            // D-2459. Keep a public nontarget subject with its LKI.
            execute(
                st,
                GameAction::SetAbilitySubject {
                    ability: self.object.expect("announced spell"),
                    object: id,
                },
            );
        } else if let Some(id) = self.pay_behold {
            if st.object(id).zone == Zone::Hand {
                st.emit(Event::Revealed {
                    player: p,
                    cards: alloc::vec![id],
                });
            }
            let source = self.object.expect("announced spell");
            let ability = crate::layers::abilities(st, source)
                .into_iter()
                .find_map(|(id, a)| match a {
                    AbilityDef::AdditionalCost(c) if c.behold_exile.is_some() => Some(id),
                    _ => None,
                })
                .expect("printed behold cost");
            events.push(Proposed::moving(
                id,
                Zone::Exile,
                MoveCause::LinkedExile { source, ability },
            ));
        }
        // CR 607.2q. Only the cards actually used for delve are
        // linked to the spell. D-159 excludes a second overlapping
        // payment from the graveyard. Hand costs remain independent.
        let delve_link = if self.delved.is_some_and(|n| n > 0) {
            let source = self.object.expect("announced spell");
            crate::layers::abilities(st, source)
                .into_iter()
                .find_map(|(ability, a)| {
                    matches!(
                        a,
                        AbilityDef::Replacement {
                            with: card_model::ReplaceWith::EntersWithDelvedSpells,
                            ..
                        }
                    )
                    .then_some(MoveCause::LinkedExile { source, ability })
                })
        } else {
            None
        };
        // CR 400.7j. The separately paid source is excluded.
        let exile_cause = match self.source {
            CastSource::Ability { .. } if prop.extra.craft_materials().is_some() => {
                MoveCause::CraftMaterial(self.object.expect("announced craft ability"))
            }
            CastSource::Ability { ability, .. }
                if !self.pay_exile.is_empty()
                    && remembers_exile_payment(st.catalog.ability(ability)) =>
            {
                MoveCause::ExileForActivation(self.object.expect("announced ability"))
            }
            _ => MoveCause::Rule,
        };
        events.extend(
            self.pay_exile
                .iter()
                .filter(|&&id| st.still_there(id))
                .map(|&id| {
                    let cause = delve_link
                        .filter(|_| st.object(id).zone == Zone::Graveyard)
                        .unwrap_or(exile_cause);
                    Proposed::moving(id, Zone::Exile, cause)
                }),
        );
        events.extend(
            self.pay_return
                .iter()
                .filter(|id| on_battlefield(st, id))
                .map(|&id| Proposed::moving(id, Zone::Hand, MoveCause::Rule)),
        );
        // CR 118.11, 601.2h. This is a cost event, so a replacement
        // may redirect the move without undoing the activation.
        if let Some(id) = self.pay_linked_creature {
            events.push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
        }
        if matches!(prop.extra.exile_from_graveyard, Some(GraveyardExile::All)) {
            events.extend(
                st.zones.graveyards[p.index()]
                    .iter()
                    .filter(|id| !self.pay_exile.contains(id))
                    .map(|&id| Proposed::moving(id, Zone::Exile, MoveCause::Rule)),
            );
        }
        if prop.extra.bottom_this_permanent {
            // CR 118.11. Replacement effects apply to the payment too.
            let mut payment =
                Proposed::moving(cost_source(&self.source), Zone::Library, MoveCause::Rule);
            if let Proposed::Move { position, .. } = &mut payment {
                *position = LibraryPosition::Bottom;
            }
            events.push(payment);
        }
        if prop.extra.return_this_permanent {
            events.push(Proposed::moving(
                cost_source(&self.source),
                Zone::Hand,
                MoveCause::Rule,
            ));
        }
        if prop.extra.exile_this_permanent || prop.extra.exiles_dying_source() {
            // CR 400.7j, 702.167a. Craft returns only the new exile
            // object of the source, never the other payment objects.
            let cause = if prop.extra.craft_materials().is_some() {
                MoveCause::ExileForActivation(self.object.expect("craft activation"))
            } else {
                MoveCause::Rule
            };
            events.push(Proposed::moving(
                cost_source(&self.source),
                Zone::Exile,
                cause,
            ));
        }
        // "Discard this card" / "exile this card from your graveyard": the card the
        // ability is on, where the ability works from.
        if let CastSource::Ability { source, ability } = &self.source
            && prop.extra.discard_self
            && st.objects.get(source).is_some_and(|o| o.zone == Zone::Hand)
        {
            // CR 702.29c: discarding it for its cycling ability is cycling it.
            let cycling = matches!(
                st.catalog.ability(*ability),
                AbilityDef::Activated { cycling: true, .. }
            );
            let cause = if cycling {
                MoveCause::Cycle
            } else {
                MoveCause::Discard
            };
            events.push(Proposed::moving(*source, Zone::Graveyard, cause));
        }
        // CR 400.7j. Remember the object produced by the move
        // itself. Neither a card name nor a later exile is a link.
        if let CastSource::Ability { source, ability } = self.source
            && prop.extra.exile_self
            && matches!(
                st.catalog.ability(ability),
                AbilityDef::Activated {
                    from: card_model::ActivationZone::Hand,
                    ..
                }
            )
        {
            events.push(Proposed::moving(
                source,
                Zone::Exile,
                MoveCause::ExileForActivation(self.object.expect("announced hand activation")),
            ));
        }
        if let CastSource::Ability { source, .. } | CastSource::Payment { source, .. } =
            &self.source
            && prop.extra.exile_self
            && st
                .objects
                .get(source)
                .is_some_and(|o| o.zone == Zone::Graveyard)
        {
            events.push(Proposed::moving(*source, Zone::Exile, MoveCause::Rule));
        }
        // "Remove N [kind] counters from this" / "put N [kind] counters on this".
        if let CastSource::Ability { source, .. } | CastSource::Payment { source, .. } =
            &self.source
            && st
                .objects
                .get(source)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            if let Some(kind) = prop.extra.remove_all_counters {
                execute(
                    st,
                    GameAction::PayAllCounters {
                        source: *source,
                        kind,
                        ability: self.object.expect("announced activation"),
                    },
                );
            }
            if let Some((kind, n)) = prop.extra.remove_counters
                && n > 0
            {
                execute(
                    st,
                    GameAction::RemoveCounters {
                        object: *source,
                        kind,
                        n,
                    },
                );
            }
            // ("[0]": a loyalty ability that puts no counter.)
            if let Some((kind, count)) = prop.extra.add_counters
                && count > 0
            {
                events.push(Proposed::PutCounters {
                    from_effect: false,
                    by: Some(p),
                    object: *source,
                    kind,
                    count,
                });
            }
        }
        // CR 107.14: paying {E} is removing energy counters from yourself.
        if prop.extra.energy > 0 {
            execute(
                st,
                GameAction::RemovePlayerCounters {
                    player: p,
                    kind: card_model::CounterKind::ENERGY,
                    n: prop.extra.energy,
                },
            );
        }
        if let Some(player) = life_recipient {
            events.push(Proposed::GainLife {
                player,
                amount: prop.extra.opponent_gains_life,
            });
        }
        if life > 0 {
            // CR 119.4, 601.2h. Keep prices separate from one another,
            // even when checked for affordability as a single total.
            let tax = if self.from_command.is_some() {
                let spell = self.object.expect("announced");
                commander_price(st, p, spell, st.object(spell).face).1
            } else {
                0
            };
            let mut remaining = life;
            let mut pay = |price| {
                if price > 0 {
                    events.push(Proposed::pay_life(p, price));
                    remaining -= price;
                }
            };
            // D-2107 and D-863. Each granting ability or prior
            // cast calls for its own independent payment.
            for _ in 0..tax / 2 {
                pay(2);
            }
            for &(_, n) in &self.life_for_color {
                for _ in 0..n {
                    pay(2);
                }
            }
            // CR 107.4f. The chosen Phyrexian symbols of the
            // mana component together constitute one life price.
            pay(self.phyrexian.iter().map(|c| c.life).sum());
            if let Some(n) = self.black_paid {
                pay(2 * n.get());
            }
            if self.target_life_parts.is_empty() {
                pay(self.target_life.unwrap_or(0));
            } else {
                for &price in &self.target_life_parts {
                    pay(price);
                }
            }
            if remaining > 0 {
                events.push(Proposed::pay_life(p, remaining));
            }
        }
        if let Some(payments) = casualty_payments {
            // Only a spell can receive the grant. Leave nonrandom
            // payments ahead of random ones, as for other spells.
            debug_assert!(removal.is_empty());
            self.stage = if prop.extra.discard_random {
                CastStage::RandomDiscard(prop.extra.discard.expect("discard cost").count)
            } else {
                CastStage::Paid
            };
            let mut frames = Vec::new();
            if !events.is_empty() {
                let mut rest = ApplyFrame::new(st, events);
                if let (Some(object), [card]) = (self.object, self.pay_discard.as_slice()) {
                    rest.discard_cost = Some((object, *card));
                }
                frames.push(Frame::Apply(rest));
            }
            frames.insert(0, Frame::Cast(self));
            frames.push(payments);
            return Flow::Continue(frames);
        }
        if !removal.is_empty() {
            // CR 601.2h. One batch for all selected counters. Only a
            // self-sacrifice can also be pending (card-db). Apply it
            // second so it sees the source after removing its counters.
            let counters = counter_removal(st, removal);
            let mut frames = Vec::new();
            if matches!(self.source, CastSource::Ability { .. }) {
                self.stage = CastStage::Paid;
                frames.push(Frame::Cast(self));
            }
            if !events.is_empty() {
                frames.push(Frame::Apply(ApplyFrame::new(st, events)));
            }
            frames.push(counters);
            return Flow::Continue(frames);
        }
        if prop.extra.return_this_permanent && !self.pay_sacrifice.is_empty() {
            // D-952. Only these two zone costs can be combined here.
            debug_assert_eq!(events.len(), 2);
            self.stage = CastStage::PaySourceAndSacrifice { return_next: None };
            return self.ask(
                ChoiceKind::ReturnSourceFirst,
                Primitive::PickN { min: 1, max: 1 },
                vec![OptionDesc::Accept, OptionDesc::Decline],
            );
        }
        if prop.extra.discard_random {
            // CR 601.2h. Complete any replacements for nonrandom costs
            // before touching the RNG, then let the discard be replaced.
            self.stage = CastStage::RandomDiscard(prop.extra.discard.expect("discard cost").count);
            let mut frames = vec![Frame::Cast(self)];
            if !events.is_empty() {
                frames.push(Frame::Apply(ApplyFrame::new(st, events)));
            }
            return Flow::Continue(frames);
        }
        if events.is_empty() {
            return self.becomes_cast(st);
        }
        let mut pay = ApplyFrame::new(st, events);
        if self.forage_food.is_some()
            || matches!(
                self.source,
                CastSource::Card(_) | CastSource::Ability { .. }
            )
        {
            // A replacement may suspend. Resume here only after all costs have been paid.
            if let (Some(object), [card]) = (self.object, self.pay_discard.as_slice()) {
                pay.discard_cost = Some((object, *card));
            }
            self.stage = CastStage::Paid;
            Flow::Continue(vec![Frame::Cast(self), Frame::Apply(pay)])
        } else {
            Flow::then(Frame::Apply(pay))
        }
    }

    /// CR 601.2i (2026-11-06): record the spell and detect its cast triggers after
    /// payment, before priority and state-based actions (CR 117.5).
    pub(super) fn becomes_cast(self, st: &mut GameState) -> Flow {
        if self.forage_food.is_some() {
            triggers::detect_foraged(st, self.player);
        }
        if st.hidden_top.is_some()
            && matches!(
                self.source,
                CastSource::Card(_) | CastSource::Ability { .. }
            )
        {
            execute(st, GameAction::RevealChangedTop);
        }
        let p = self.player;
        if let Some(card) = self.from_command {
            execute(st, GameAction::CommanderCast { player: p, card });
        }
        // CR 602.2b, 605.3. Activations in this frame are
        // nonmana abilities. Mana abilities resolve separately.
        if let CastSource::Ability { ability, .. } = self.source {
            let object = self.object.expect("activated ability");
            if !self.paid_from.is_empty()
                && st
                    .catalog
                    .ability(ability)
                    .activation_dice_source()
                    .is_some()
            {
                execute(
                    st,
                    GameAction::NoteActivationPayment {
                        ability: object,
                        paid_from: self.paid_from,
                    },
                );
            }
            triggers::detect_activation(st, p, object);
        }
        if let CastSource::Card(previous) = self.source {
            let spell = self.object.unwrap();
            for (source, ability, units) in self.mana_haste {
                for _ in 0..units {
                    execute(
                        st,
                        GameAction::ManaHaste {
                            spell,
                            source,
                            ability,
                        },
                    );
                }
            }
            // Which face, for what alternative cost, and how much commander tax.
            let (face, alt) = st
                .stack_object(spell)
                .map_or((0, None), |so| (st.object(spell).face, so.alt));
            // D-469, D-867. Bind only a successful cast, even if
            // the source left while the spell's costs were paid.
            if let Some((source, ability)) = self.zone_permission
                && let AbilityDef::PlayerRule {
                    rule: card_model::PlayerRule::ZoneSpell(scope),
                    ..
                } = st.catalog.ability(ability)
            {
                use card_model::{ContinuousEffect, ZoneSpell};
                let bonus = match scope {
                    ZoneSpell::TopCreatureHaste { .. } => Some((
                        ContinuousEffect::AddKeywords(vec![card_model::Keyword::Haste]),
                        true,
                    )),
                    ZoneSpell::GraveyardPermanent { grant, .. } => {
                        Some((ContinuousEffect::GrantAbilities(vec![*grant]), false))
                    }
                    // CR 601.2i, 400.7a. Apply as the spell becomes
                    // cast, after costs but before cast triggers.
                    ZoneSpell::GraveyardCreatureFinality { kind, .. } => Some((
                        ContinuousEffect::AddTypes {
                            card_types: Vec::new(),
                            subtypes: vec![kind.name().into()],
                            land_types: Vec::new(),
                        },
                        false,
                    )),
                    _ => None,
                };
                if let Some((effect, until_end_of_turn)) = bonus {
                    execute(
                        st,
                        GameAction::GrantSpell {
                            spell,
                            source,
                            controller: p,
                            card: ability.card,
                            until_end_of_turn,
                            effects: vec![effect],
                        },
                    );
                }
            }
            let permission = self.zone_permission.or_else(|| {
                let crate::stack::StackKind::Ability {
                    source, ability, ..
                } = &st.stack_object(self.while_resolving?)?.kind
                else {
                    return None;
                };
                Some((*source, *ability))
            });
            // D-1292. A successful cast from a private look uses
            // the same allowance as other instances of this trigger.
            if let Some((source, ability)) = permission
                && st.catalog.ability(ability).action_once_each_turn()
                && matches!(st.catalog.ability(ability),AbilityDef::Triggered{body:card_model::Body::Effect(mode),..} if matches!(mode.effect,card_model::Effect::LibraryCast(card_model::LibraryCast::LookTop)))
            {
                execute(
                    st,
                    GameAction::NoteActionTaken {
                        source,
                        ability,
                        player: p,
                    },
                );
            }
            if let Some((source, ability)) = permission
                && let Some(index) = st
                    .catalog
                    .ability(ability)
                    .recast_exile()
                    .or_else(|| st.catalog.ability(ability).zone_entry_replacement())
            {
                if st.catalog.ability(ability).action_once_each_turn() {
                    // CR 601.2i, 603.2h. Only a completed cast counts.
                    execute(
                        st,
                        GameAction::NoteActionTaken {
                            source,
                            ability,
                            player: p,
                        },
                    );
                }
                let redirect = AbilityId::granted(ability.card, index);
                execute(
                    st,
                    GameAction::AddLasting {
                        fixed_count: None,
                        affected_player: None,
                        spell_name: None,
                        source,
                        controller: p,
                        abilities: vec![redirect],
                        about: Some(spell),
                        // D-1530. The loyalty recast expires this turn.
                        // It gives no flexible mana permission.
                        until_end_of_turn: st.catalog.ability(ability).cast_exiled_this_turn()
                            || matches!(
                                st.catalog.ability(ability),
                                AbilityDef::Spell(card_model::Body::Effect(card_model::Mode {
                                    effect: card_model::Effect::PlayNow {
                                        from: card_model::PlaySource::GraveyardPair { .. },
                                        ..
                                    },
                                    ..
                                }))
                            )
                            || matches!(st.catalog.ability(ability),AbilityDef::Activated{body:card_model::Body::Effect(mode),..} if mode.paid_loyalty_recast()==Some(index)),
                        while_source: false,
                        objects: Vec::new(),
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                        until_end_of_combat: false,
                        while_controlled: false,
                        while_counter: None,
                    },
                );
            }
            if let Some(by) = self.while_resolving {
                // CR 702.62a. Only a creature spell actually cast
                // through the last-counter trigger gets haste.
                if let Some(crate::stack::StackKind::Ability { ability, .. }) =
                    st.stack_object(by).map(|so| &so.kind)
                    && matches!(
                        st.catalog.ability(*ability),
                        AbilityDef::Triggered {
                            when: card_model::Trigger::Suspend { last: true },
                            ..
                        }
                    )
                    && chars(st, spell).is(CardType::Creature)
                {
                    execute(st, GameAction::SuspendHaste { spell });
                }
                st.emit(Event::CastWhileResolving {
                    spell,
                    by,
                    free: self.free,
                });
            }
            st.emit(Event::SpellCast {
                player: p,
                spell,
                face,
                alt,
                tax: self.commander_component.unwrap_or(self.tax),
            });
            execute(
                st,
                GameAction::NoteCast {
                    previous,
                    player: p,
                    jump_start: self.jump_start,
                    spell,
                    paid_from: self.paid_from,
                    phyrexian_life: self.phyrexian.iter().map(|c| c.life).sum(),
                },
            );
            // CR 307.5a, 603.7g. This spell itself is already
            // on the stack. Check for any other object, and for
            // casting without priority, even with other permissions.
            if self.while_resolving.is_some()
                || st.turn.active != p
                || !st.turn.step.is_main_phase()
                || st.stack.len() > 1
            {
                let card = st.face_card(spell);
                if let Some(cleanup) = st.catalog.get(card).abilities.iter().find_map(|a| match a {
                    AbilityDef::FlashWithSacrifice { cleanup } => Some(*cleanup),
                    _ => None,
                }) {
                    let delayed = crate::effects::Delayed {
                        subject_lki: None,
                        until_your_turn: false,
                        through_next_turn_of: None,
                        until_end_of_combat: false,
                        id: 0,
                        ability: card_model::AbilityId::granted(card, cleanup),
                        source: spell,
                        source_card: card,
                        source_lki: Some(chars(st, spell)),
                        controller: p,
                        facts: Default::default(),
                        from_turn: st.turn.turn_number,
                        until_turn: None,
                        objects: vec![spell],
                        every_time: false,
                    };
                    execute(st, GameAction::AddDelayed { delayed });
                }
            }
            // CR 601.2i: "whenever ... casts" abilities trigger now.
            triggers::detect_cast(st, p, spell, self.paid_from, &self.paid_sources);
            if let Some((source, ability)) = self.zone_permission
                && st.catalog.ability(ability).shared_exile()
            {
                triggers::detect_linked_play(st, source, ability, p);
            }
        }
        // CR 700.13, 603.3d. This also covers a triggered
        // ability after all targets and divisions are complete.
        if self.crime {
            triggers::detect_crime(st, p);
        }
        Flow::done()
    }
}
