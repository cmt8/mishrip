//! Bind trigger events and read their intervening conditions before translating the body.

use super::super::{
    Rd, SourceCheck, Tx, color, controller_condition, monarch_check, monarch_condition,
    positive_keyword_number, unstated_zone,
};
use super::{EventScope, TriggerPattern};
use card_model::{
    AffectZone, AltKindName, Amount, AttackCheck, CardType, Cmp, Condition, DamagePer, DamageTo,
    ObjFilter, Selector, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    fn trigger_scope(&mut self, rd: &Rd<'a>, command: Option<&Condition>) -> Option<EventScope> {
        let rec = rd.rec;
        // D-443. The Oracle wording makes this a repeated
        // comparison, even though Forge embeds it in ValidCard.
        let more_lands = rec.get("Mode") == Some("ChangesZone")
            && rec.get("ValidCard") == Some("Land.OppCtrl+ControllerControlsMoreLand");
        // D-610. The defending player belongs to the individual
        // attacker, whether it attacks a player or a permanent.
        let defending = rec.get("Mode") == Some("Attacks")
            && rec.get("Attacked") == Some("You,Planeswalker.YouCtrl,Battle.ProtectedBy You");
        let mut event = if defending {
            rd.get("Attacked");
            if self.in_effect || self.in_delayed || self.granting != 0
                || rd.get("ValidCard")!=Some("Creature.OppCtrl")
                || !self.oracle_says("whenever a creature an opponent controls attacks, if you're the defending player,")
            {
                self.block("trig:attacker requires a defending player check");
                return None;
            }
            self.combatant_filter("Creature.OppCtrl")
                .map(Trigger::Attacks)
        } else if more_lands {
            if self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !matches!(rd.get("Origin"), None | Some("Any"))
                || rd.get("Destination") != Some("Battlefield")
                || !self.oracle_says("if that player controls more lands than you")
            {
                self.block("trig:entering land needs intervening controller comparison");
                return None;
            }
            rd.get("ValidCard");
            Some(Trigger::Enters(ObjFilter::Matching(Selector {
                types: vec![CardType::Land],
                controller: Who::Opponent,
                ..Selector::default()
            })))
        } else {
            self.trigger_event(rd)
        };
        // D-584. Identify this trigger by source and ability.
        // The cause is a fact of the entry, fixed at that point.
        if let Some(flag) = rd.get("NotThisAbility") {
            let Some(Trigger::Enters(filter @ ObjFilter::Matching(_))) = event.take() else {
                self.block("trig:NotThisAbility outside a single entry");
                return None;
            };
            if flag != "True"
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || rec.get("Mode") != Some("ChangesZone")
                || rec.get("TriggerZones") != Some("Battlefield")
            {
                self.block("trig:NotThisAbility on an unsupported event");
                return None;
            }
            event = Some(Trigger::EntersNotByThisAbility(filter));
        }
        // CR 603.3a, 603.10a. The last controller of a dying
        // permanent controls its own trigger, including a granted
        // ability. Leave other controller overrides unsupported.
        if matches!(event, Some(Trigger::Dies(ObjFilter::This)))
            && !self.in_effect
            && !self.in_delayed
            && rec.get("TriggerController") == Some("TriggeredCardController")
        {
            rd.get("TriggerController");
        }
        // CR 603.3a. The permanent dealing the damage is
        // already the source of this ordinary triggered ability.
        if !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && rec.get("ValidSource") == Some("Card.Self")
            && matches!(
                event,
                Some(Trigger::Damage {
                    by: Some(ObjFilter::This),
                    to: DamageTo::Player(_),
                    combat: Some(true),
                    per: DamagePer::Each
                })
            )
            && rec.get("TriggerController") == Some("TriggeredSourceController")
        {
            rd.get("TriggerController");
        }
        // D-583. The printed condition is an intervening if,
        // checked on resolution as well as at the event.
        let your_main = rec.get("Mode") == Some("ChangesZone")
            && rec.get("PlayerTurn") == Some("True")
            && rec.get("Phase") == Some("Main1,Main2")
            && self.oracle_says("if it's your main phase");
        // CR 506.1, 603.2. A phase on the event is distinct
        // from an intervening "if" checked on resolution.
        if rec.get("Mode") == Some("ChangesZone")
            && rec.get("Phase") == Some("BeginCombat->EndCombat")
            && matches!(
                event,
                Some(Trigger::Enters(_) | Trigger::Dies(_) | Trigger::Leaves(_))
            )
        {
            rd.get("Phase");
            event = event.map(|t| Trigger::DuringPhase {
                phase: card_model::PhaseWindow::Combat,
                event: Box::new(t),
            });
        }
        if let Some(Some(yours)) = self.turn_limit(rd)
            && !your_main
            // D-151 and D-153 already encode PlayerTurn on these events.
            && !(yours && matches!(event, Some(
                Trigger::FirstLife { who: Who::You, own_turn: true, .. }
                | Trigger::PlayerCountersAdded { own_turn: true, .. }
                | Trigger::YourUntapGroup
            )))
        {
            event = event.map(|event| Trigger::DuringTurn {
                yours,
                event: Box::new(event),
            });
        }
        // Without `TriggerZones$` a Forge trigger works from every zone, except that
        // "this enters", "this attacks" and leaves-the-battlefield triggers default to
        // the battlefield (docs/forge/triggers-statics-replacements-keywords.md).
        // The engine's triggers are battlefield abilities, so anything else must say so.
        let about_itself = matches!(
            event,
            Some(
                Trigger::EntersKicked(_) | Trigger::EntersKicker(_) | Trigger::EntersIfGiftPromised
            )
        ) || rec
            .get("ValidCard")
            .is_some_and(|v| v.split(',').any(|alt| alt.trim() == "Card.Self"));
        let own_event = match (rec.get("Mode"), rec.get("Origin")) {
            // Forge's `correctZones`: leaving the battlefield -> the battlefield; a
            // `ValidCard` that includes the card itself -> the destination zone.
            (Some("ChangesZone"), Some("Battlefield")) => true,
            (Some("ChangesZone"), Some("Stack"))
                if rec.get("ValidCard") == Some("Card.Self+prowled")
                    && matches!(event, Some(Trigger::Enters(ObjFilter::This))) =>
            {
                true
            }
            (Some("ChangesZone"), None | Some("Any")) => {
                about_itself && rec.get("Destination") == Some("Battlefield")
            }
            (Some("Discarded"), _) => matches!(event, Some(Trigger::DiscardedByOpponent)),
            // CR 702.122e. Only a permanent can become crewed.
            (Some("BecomesCrewed"), _) => matches!(
                event,
                Some(Trigger::BecomesCrewed | Trigger::FirstCrewedBy(_))
            ),
            // CR 731.2b. A permanent mutates only on the battlefield.
            (Some("Mutates"), _) => matches!(event, Some(Trigger::Mutates)),
            // CR 709.5h. A door can only become unlocked on the battlefield.
            (Some("UnlockDoor"), _) => matches!(event, Some(Trigger::UnlockThisDoor)),
            // Counter placements on a permanent (including as it enters).
            (Some("CounterAdded" | "CounterAddedOnce"), _) => {
                self.permanent() && rec.get("ValidCard") == Some("Card.Self")
            }
            // An attacking creature is on the battlefield.
            (Some("Attacks"), _) => {
                rec.get("ValidCard") == Some("Card.Self")
                    || self.equipment && rec.get("ValidCard") == Some("Card.AttachedBy")
            }
            // Only a permanent can tap, untap or turn up. A host and its attachment
            // are both on the battlefield then.
            (Some("Taps" | "Untaps" | "TurnFaceUp"), _) => matches!(
                rec.get("ValidCard"),
                Some("Card.Self" | "Card.AttachedBy" | "Creature.AttachedBy")
            ),
            (Some("TapsForMana"), _) => {
                self.permanent() && rec.get("ValidCard") == Some("Card.Self")
            }
            // "When you cycle this card": from wherever the card went.
            (Some("Cycled"), _) => rec.get("ValidCard") == Some("Card.Self"),
            // A creature that blocks or is blocked is on the battlefield.
            (
                Some(
                    "Blocks"
                    | "AttackerBlocked"
                    | "AttackerBlockedByCreature"
                    | "AttackerUnblocked",
                ),
                _,
            ) => ["ValidCard", "ValidBlocker", "ValidBlocked"]
                .iter()
                .any(|k| rec.get(k) == Some("Card.Self")),
            // A permanent that deals or is dealt damage is on the battlefield; so is
            // an Aura or Equipment whose host does. (An instant's own "whenever this
            // deals damage" would be something else.)
            (Some("DamageDone" | "DamageDoneOnce" | "DamageDealtOnce"), _) => {
                let about = |key: &str| {
                    rec.get(key).is_some_and(|v| {
                        v == "Card.Self"
                            || v.ends_with(".EquippedBy")
                            || v.ends_with(".EnchantedBy")
                            || v.ends_with(".AttachedBy")
                    })
                };
                (about("ValidSource") || about("ValidTarget")) && self.permanent()
            }
            _ => false,
        };
        let own_cast = event.as_ref().is_some_and(|e| {
            e.events().iter().any(|t| {
                matches!(
                    t,
                    Trigger::CastThis
                        | Trigger::CastThisSacrificed
                        | Trigger::CastThisKicked(_)
                        | Trigger::CastThisKicker(_)
                )
            })
        });
        match rd.get("TriggerZones") {
            Some("Command") if command.is_some() => {}
            None | Some("Stack") if own_cast => {}
            Some(_) if own_cast => self.block("trig:SpellCast this spell outside stack"),
            Some("Battlefield") => {}
            Some("Exile")
                if matches!(
                    event,
                    Some(Trigger::BecomesPlotted | Trigger::TimeRemovedInExile { .. })
                ) => {}
            Some("Graveyard") if !self.in_effect && !self.in_delayed && self.granting == 0 => {
                event = match event {
                    Some(Trigger::Enters(f @ ObjFilter::Matching(_))) => Some(Trigger::EntersWhileInGraveyard(f)),
                    Some(Trigger::Attacks(f @ ObjFilter::Matching(_))) => Some(Trigger::AttacksWhileInGraveyard(f)),
                    Some(Trigger::Damage { by: Some(ObjFilter::Matching(s)),
                        to: DamageTo::Player(Who::Any), combat: Some(true),
                        per: per @ (DamagePer::Each | DamagePer::Recipient) })
                        if s.controller == Who::You && s.chosen.is_none() =>
                        Some(Trigger::CombatDamageWhileInGraveyard { by: Box::new(s), per }),
                    Some(Trigger::PlayerAttacks { by: Who::Any | Who::You, with: Some(s), at_least: 1 })
                        if s.controller == Who::You && s.chosen.is_none() =>
                        Some(Trigger::PlayerAttacksWhileInGraveyard(Box::new(s))),
                    Some(Trigger::PlayerAttacks{by:Who::You,with:None,at_least:n @ 1..})=>
                        Some(Trigger::AttackCountWhileInGraveyard(n)),
                    Some(Trigger::BeginningOf {
                        step: step @ (TriggerStep::Upkeep | TriggerStep::PrecombatMain | TriggerStep::BeginCombat | TriggerStep::EndStep),
                        whose,
                    }) => Some(Trigger::StepWhileInGraveyard { step, whose }),
                    Some(Trigger::DayNightSwitch) => Some(Trigger::DayNightSwitchWhileInGraveyard),
                    Some(Trigger::TurnedFaceUp(_)) if rec.get("ValidCard")==Some("Permanent.YouCtrl") =>
                        Some(Trigger::TurnedFaceUpWhileInGraveyard),
                    Some(Trigger::CommitsCrime(Who::You))
                        if self.oracle_says("whenever you commit a crime, you may pay ") =>
                    {
                        Some(Trigger::CrimeWhileInGraveyard)
                    }
                    Some(Trigger::Dies(f @ ObjFilter::Matching(_)))
                        if rec.get("ValidCard") == Some("Creature.YouOwn+Other")
                            && self.oracle_says("whenever another creature is put into your graveyard from the battlefield, you may pay ") =>
                    {
                        Some(Trigger::DiesWhileInGraveyard(f))
                    }
                    _ => {
                        self.block("trig:zone Graveyard");
                        None
                    }
                };
            }
            // An emblem's (or effect's) ability works from the command zone (CR 114.4).
            Some("Command") if self.in_effect && self.granting > 0 => {}
            None if own_event => {}
            // D-1693. Only an attached player Aura can match.
            None if matches!(&event,Some(Trigger::Enters(f)) if f.enchanted_player_controls()) => {}
            // An ability something is given works where that thing is given it.
            None if self.granting > 0 => {}
            // "Whenever a creature you control of the chosen type enters": only a
            // permanent has a choice (made as it entered), so it can trigger nowhere else.
            None if rec.get("ValidCard").is_some_and(|v| {
                v.split(['.', '+', ','])
                    .any(|w| w == "ChosenType" || w == "ChosenColor")
            }) => {}
            None if rec.get("Mode") == Some("ChangesZone")
                && self.printed_entry_draw(rec).is_some() =>
            {
                self.zone_defaulted = true
            }
            None => match unstated_zone(rec, self.permanent()) {
                Ok(()) => self.zone_defaulted = true,
                Err(class) => self.block(format!("trig:zone unstated ({class})")),
            },
            Some(z) => self.block(format!("trig:zone {z}")),
        }
        Some(EventScope {
            event,
            more_lands,
            defending,
            your_main,
        })
    }

    pub(super) fn trigger_pattern(
        &mut self,
        rd: &Rd<'a>,
        command: Option<Condition>,
        before: usize,
    ) -> Option<TriggerPattern<'a>> {
        let rec = rd.rec;
        let EventScope {
            mut event,
            more_lands,
            defending,
            your_main,
        } = self.trigger_scope(rd, command.as_ref())?;
        // Who decides whether the ability does anything (decided once its event is
        // known, below).
        let decider = rd.get("OptionalDecider");

        let secondary = match rd.get("Secondary") {
            None => false,
            // A given ability alone in its grant: Forge only hides its text.
            Some(_) if self.granting > 0 && self.lone_grant => false,
            Some("True") => true,
            // Forge only tests that the key is present.
            Some(_) => {
                self.block("trig:Secondary value");
                true
            }
        };
        // D-449. A printed entry watch sees the battlefield
        // after the event. Its source must already be there.
        // Only consume this Forge guard when the source is the
        // sole object of the instruction (checked below).
        let entry_source = rec.get("IsPresent") == Some("Card.Self")
            && rec.get("TriggerZones") == Some("Battlefield")
            && matches!(
                event,
                Some(Trigger::Enters(
                    ObjFilter::Matching(_) | ObjFilter::ThisOr(_)
                ))
            )
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !secondary
            && !self.oracle_says(", if ");
        // D-1380. The source must be attacking at the cast
        // event only (CR 601.2i, 603.2, 603.4).
        let attacking_cast = matches!(&event,Some(Trigger::Cast {
            by:Who::You, types,spells,nth:None,copies:false,
        }) if types.is_empty() && spells.is_empty())
            && rec.get("IsPresent") == Some("Card.Self+attacking")
            && rec.get("NoResolvingCheck") == Some("True")
            && rec.get("TriggerZones") == Some("Battlefield")
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && !secondary;
        let infinity = rec.get("Mode") == Some("Phase")
            && rec.get("IsPresent") == Some("Card.Self+harnessed")
            && rec.get("NoResolvingCheck") == Some("True")
            && rec.get("TriggerZones") == Some("Battlefield")
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && !secondary
            && self.granting == 0;
        // D-2435, D-2436. Forge uses the same source check for an
        // intervening condition and for an ability that simply works
        // from the graveyard. Only the former rechecks on resolution.
        let own_graveyard = !secondary
            && rec.get("IsPresent") == Some("Card.StrictlySelf")
            && rec.get("PresentZone") == Some("Graveyard")
            && matches!(rec.get("PresentPlayer"), None | Some("You"));
        let combat_return = matches!(event, Some(Trigger::CombatDamageWhileInGraveyard { .. }));
        if combat_return
            && (secondary
                || !self.oracle_says("combat damage to a player, ")
                || own_graveyard != self.oracle_says("combat damage to a player, if "))
        {
            self.block("trig:graveyard combat return condition");
            return None;
        }
        let graveyard_source = own_graveyard
            && (combat_return
                || (self.oracle_says("if you do, return ")
                    && matches!(
                        event,
                        Some(Trigger::StepWhileInGraveyard {
                            step: TriggerStep::Upkeep,
                            whose: Who::You,
                        })
                    )
                    && self.oracle_says("your upkeep, if ")))
            && self.oracle_says("is in your graveyard, you may ");
        let discard_return = own_graveyard
            && matches!(
                event,
                Some(Trigger::StepWhileInGraveyard {
                    step: TriggerStep::PrecombatMain,
                    whose: Who::You,
                })
            )
            && self.oracle_says("first main phase, you may discard two cards. if you do, return ")
            && self.oracle_says(" from your graveyard to your hand.");
        let condition = if graveyard_source || discard_return {
            rd.get("IsPresent");
            rd.get("PresentZone");
            rd.get("PresentPlayer");
            Some(graveyard_source.then_some(Condition::SourceInYourGraveyard))
        } else if let Some(command) = command {
            // CR 508.1a. Only the active player's own creatures
            // can be declared. Name that player on this attack.
            if let Some(Trigger::PlayerAttacks {
                by,
                with: Some(group),
                ..
            }) = &mut event
                && group.controller == Who::You
            {
                *by = Who::You;
                group.controller = Who::Any;
            }
            rd.get("IsPresent");
            rd.get("PresentZone");
            Some(Some(command))
        } else if matches!(
            event,
            Some(
                Trigger::CastThisSacrificed
                    | Trigger::CounterThreshold { .. }
                    | Trigger::ControlsNone(_)
                    | Trigger::ControlThreshold { .. }
            )
        ) {
            Some(None)
        } else if matches!(event, Some(Trigger::EntersKicked(true)))
            && self.has_paired_kicker()
            && rec.get("CheckSVar").and_then(|k| self.svar(k)) == Some("Count$TimesKicked")
            && rec.get("SVarCompare") == Some("EQ2")
        {
            // CR 702.33d. Two kicks on a pair means both
            // printed costs, fixed for the entering object.
            rd.get("CheckSVar");
            rd.get("SVarCompare");
            event = Some(Trigger::EntersKicker(card_model::KickerPayment::Both));
            Some(None)
        } else if matches!(event, Some(Trigger::CastThis))
            && !secondary
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && rec.get("ValidCard") == Some("Card.Self")
            && rec.get("SVarCompare").is_none()
            && rec.get("IsPresent").is_none()
            && let Some((kind, branches)) = rec
                .get("CheckSVar")
                .and_then(|k| k.strip_prefix("CastSA>Count$Adamant_1."))
                .and_then(|s| s.split_once('.'))
            && matches!(branches, "1.0" | "0.1")
            && let Some(mana) = if kind == "Colorless" {
                Some(card_model::ManaType::Colorless)
            } else {
                color(kind).map(card_model::ManaType::from_color)
            }
        {
            // D-2152. The default GE1 comparison accepts precisely
            // the branch returning one, including the inverse form.
            rd.get("CheckSVar");
            let (cmp, n) = if branches == "1.0" {
                (Cmp::AtLeast, 1)
            } else {
                (Cmp::Exactly, 0)
            };
            Some(Some(Condition::Compare {
                amount: Amount::CastManaType(mana),
                cmp,
                n,
            }))
        } else if matches!(event, Some(Trigger::CastThis))
            && !secondary
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && rec.get("ValidCard") == Some("Card.Self")
            && rec.get("CheckSVar").and_then(|k| self.svar(k))
                == Some("Count$ThisTurnCast_Card.YouCtrl+!CastSaSource")
            && rec.get("SVarCompare").is_none()
            && rec.get("IsPresent").is_none()
        {
            // D-1499. CR 601.2i, 603.4. This spell is already
            // in the caster's history, even if countered later.
            rd.get("CheckSVar");
            Some(Some(Condition::Compare {
                amount: Amount::CastThisTurn {
                    by: Who::You,
                    spells: Vec::new(),
                    from_your_hand: false,
                    card_types: false,
                },
                cmp: Cmp::AtLeast,
                n: 2,
            }))
        } else if matches!(event, Some(Trigger::Enters(ObjFilter::This)))
            && !secondary
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && let Some(c) = rd
                .rec
                .get("CheckSVar")
                .and_then(|v| v.strip_prefix("CastSA>Count$Adamant_2."))
                .and_then(|v| v.strip_suffix(".2.0"))
                .and_then(color)
            && rd.rec.get("SVarCompare").is_none()
            && rd.rec.get("IsPresent").is_none()
        {
            // D-1492. The two branches yield 2 and 0. With the
            // default >= 1 comparison this tests the cast payment.
            rd.get("CheckSVar");
            Some(Some(Condition::ManaSpent {
                colors: vec![c, c],
                paid: true,
            }))
        } else if rec.get("ValidCard") == Some("Card.Self+prowled")
            && matches!(event, Some(Trigger::Enters(ObjFilter::This)))
        {
            Some(Some(Condition::CastFor(AltKindName::Prowl)))
        } else if matches!(event, Some(Trigger::Attacks(ObjFilter::Host)))
            && self.equipment
            && !self.in_effect
            && self.granting == 0
            && matches!(
                rec.get("ValidCard"),
                Some("Card.EquippedBy" | "Creature.EquippedBy")
            )
            && rec.get("IsPresent") == Some("Creature.attacking+!EquippedBy")
            && rec.get("NoResolvingCheck") == Some("True")
            && !self.oracle_says("attacks, if")
            && !self.oracle_says("attack, if")
        {
            // D-1787. The host is the declared attacker. Exclude
            // it, not the Equipment, from the companion count.
            rd.get("IsPresent");
            rd.get("NoResolvingCheck");
            let Some((Cmp::AtLeast, at_least @ 1..)) =
                self.compare(rd.get("PresentCompare").unwrap_or("GE1"))
            else {
                self.block("trig:equipped attacker needs a positive companion threshold");
                return None;
            };
            event = Some(Trigger::AttacksWhen {
                attacker: ObjFilter::Host,
                check: Box::new(AttackCheck::WithOthers {
                    what: Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    },
                    at_least,
                }),
            });
            Some(None)
        } else if let Some(Trigger::ChangesZone {
            from,
            to,
            one_or_more: true,
            what: what @ ObjFilter::Matching(filter),
        }) = &event
            && from.is_empty()
            && to == &[AffectZone::Graveyard]
            && filter.token == Some(false)
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && rec.get("TriggerZones") == Some("Battlefield")
            && rec.get("NoResolvingCheck") == Some("True")
            && self.oracle_says("graveyard from anywhere while ")
            && let Some((n, kind)) = rec
                .get("IsPresent")
                .and_then(|s| s.strip_prefix("Card.Self+counters_GE"))
                .and_then(|s| s.split_once('_'))
            && let Some(at_least) = positive_keyword_number(n).and_then(core::num::NonZeroU32::new)
            && let Some(kind) = self.counter_kind(Some(kind))
        {
            // CR 603.2c, 603.4. The threshold is part of the event,
            // not a second test when the ability resolves.
            rd.get("IsPresent");
            rd.get("NoResolvingCheck");
            event = Some(Trigger::GraveyardGroupWhileCounters {
                what: what.clone(),
                kind,
                at_least,
            });
            Some(None)
        } else if attacking_cast {
            event = Some(Trigger::CastWhileAttacking);
            rd.get("IsPresent");
            rd.get("NoResolvingCheck");
            Some(None)
        } else if infinity {
            rd.get("IsPresent");
            rd.get("NoResolvingCheck");
            Some(None)
        } else if entry_source {
            rd.get("IsPresent");
            Some(None)
        } else {
            self.live_condition(rd, SourceCheck::Trigger)
        };
        let mut cond = match (condition, monarch_check(rd)) {
            (Some(None), Some(who)) => Some(Some(monarch_condition(who))),
            (Some(Some(_)), Some(_)) => {
                self.block("condition:two");
                None
            }
            (cond, _) => cond,
        };
        if let Some(check) = rd.get("CheckOnTriggeredCard") {
            if let Some((value, comparison)) = check.split_once(' ')
                && matches!(event, Some(Trigger::Dies(ObjFilter::This)))
                && !self.in_effect
                && !self.in_delayed
                && self.granting == 0
                && cond == Some(None)
                && self.svar(value) == Some("Count$TotalDamageReceivedThisTurn")
                && let Some((Cmp::AtLeast, n @ 1..)) = self.compare(comparison)
            {
                cond = Some(Some(Condition::Compare {
                    amount: Amount::SourceDamageReceivedThisTurn,
                    cmp: Cmp::AtLeast,
                    n,
                }));
            } else {
                self.block("trig:unsupported CheckOnTriggeredCard");
                return None;
            }
        }
        if rec.get("CheckDefinedPlayer") == Some("You.hasInitiative")
            && rec.get("Mode") == Some("Phase")
        {
            if secondary || self.in_effect || self.granting != 0 || cond != Some(None) {
                self.block("condition:unsupported initiative check");
                return None;
            }
            rd.get("CheckDefinedPlayer");
            cond = Some(Some(Condition::HasInitiative));
        }
        if rec.get("AttackedTarget") == Some("Player.IsPoisoned") {
            if secondary
                || self.in_effect
                || self.granting != 0
                || cond != Some(None)
                || !matches!(
                    event,
                    Some(Trigger::PlayerAttacks {
                        by: Who::Any,
                        with: None,
                        at_least: 1
                    })
                )
                || !self.oracle_says("if one or more players being attacked are poisoned")
            {
                self.block("trig:unsupported poisoned defenders");
                return None;
            }
            cond = Some(Some(Condition::PoisonedPlayerUnderAttack));
        }
        if rec.get("AttackedTarget") == Some("Opponent.lifeGTX") {
            if secondary
                || self.in_effect
                || self.granting != 0
                || cond != Some(None)
                || !matches!(event, Some(Trigger::OpponentAttacked(_)))
                || self.svar("X") != Some("PlayerCountOpponents$LowestLifeTotal")
            {
                self.block("trig:unsupported attacked opponent life comparison");
                return None;
            }
            cond = Some(Some(Condition::AttackedOpponentMoreLife));
        }
        if rec.get("ValidPlayer") == Some("You.descended") && rec.get("Mode") == Some("Phase") {
            if secondary
                || cond != Some(None)
                || !matches!(
                    event,
                    Some(Trigger::BeginningOf {
                        step: TriggerStep::EndStep,
                        whose: Who::You
                    })
                )
            {
                self.block("trig:unsupported descended phase condition");
                return None;
            }
            cond = Some(Some(Condition::DescendedThisTurn));
        }
        if let Some(flag) = rd.get("Blessing") {
            if secondary || cond != Some(None) || !matches!(flag, "True" | "False") {
                self.block("trig:unsupported blessing condition");
                return None;
            }
            cond = Some(Some(Condition::Compare {
                amount: Amount::CitysBlessing,
                cmp: Cmp::Exactly,
                n: u32::from(flag == "True"),
            }));
        }
        if your_main {
            if secondary || cond != Some(None) || !matches!(event, Some(Trigger::Enters(_))) {
                self.block("trig:combined main phase condition");
                return None;
            }
            rd.get("Phase");
            cond = Some(Some(Condition::YourMainPhase));
        }
        // D-934. A combat role can change after the entry event.
        if rec.get("ValidCard") == Some("Card.Self+attacking")
            && matches!(&event,Some(Trigger::ChangesZone{from,to,what:ObjFilter::ThisMatching(_),..})
                if from==&[AffectZone::Hand] && to==&[AffectZone::Battlefield])
        {
            if secondary
                || cond != Some(None)
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.permanent()
            {
                self.block("trig:combined attacking entry condition");
                return None;
            }
            cond = Some(Some(Condition::SourceMatches {
                what: Selector {
                    attacking: Some(true),
                    ..Default::default()
                },
                or_control: None,
            }));
        }
        if rd.rec.get("CheckDefinedPlayer") == Some("TriggeredDefender.withMostLife") {
            if secondary
                || cond != Some(None)
                || !matches!(event.as_ref(), Some(Trigger::AttacksWhen{attacker:ObjFilter::This,check}) if **check==AttackCheck::FirstAttack)
                || !self.oracle_says(
                    "if it's attacking the player with the most life or tied for most life",
                )
            {
                self.block("trig:unsupported attack at highest life");
                return None;
            }
            rd.get("CheckDefinedPlayer");
            cond = Some(Some(Condition::AttackingHighestLifePlayer));
        }
        if defending {
            if secondary || cond != Some(None) || !matches!(event, Some(Trigger::Attacks(_))) {
                self.block("trig:combined defending player condition");
                return None;
            }
            cond = Some(Some(Condition::DefendingThisAttack));
        }
        if more_lands {
            if secondary || cond != Some(None) || !matches!(event, Some(Trigger::Enters(_))) {
                self.block("trig:combined land controller comparison");
                return None;
            }
            cond = Some(Some(Condition::TriggeringPlayerControlsMore(Selector {
                types: vec![CardType::Land],
                ..Selector::default()
            })));
        }
        // CR 601.2h–i, 603.4. The spell's actual payment is a fact
        // of this cast. ValidSA tests that payment, not mana value.
        if let Some(from) = rec
            .get("ValidSA")
            .and_then(|s| s.strip_prefix("Spell.ManaFrom"))
            && rec.get("Mode") == Some("SpellCast")
            && matches!(
                event,
                Some(Trigger::Cast {
                    by: Who::You,
                    copies: false,
                    nth: None,
                    ..
                })
            )
            && !self.in_effect
        {
            rd.get("ValidSA");
            if secondary || cond != Some(None) {
                self.block(
                    "trig:SpellCast source of mana combined with another event or condition",
                );
                return None;
            }
            let test = if from == "Card.StrictlySelf" && self.permanent() {
                Condition::CastWithManaFromThis
            } else if from == "Treasure" {
                Condition::CastTreasureMana
            } else if let Some(n) = from.strip_prefix("Creature_")
                && n.bytes().all(|c| c.is_ascii_digit())
                && let Ok(n @ 1..) = n.parse::<u32>()
            {
                Condition::CastCreatureMana(n)
            } else {
                self.block("trig:SpellCast source of mana");
                return None;
            };
            cond = Some(Some(test));
        }
        // D-1143. ValidSAonCard reads the cast ability of the spell,
        // so Count$CardManaCost in its test refers to that spell.
        let payment_key = if rec.get("ValidSAonCard").is_some() {
            "ValidSAonCard"
        } else {
            "ValidSA"
        };
        if let Some(payment) = rec
            .get(payment_key)
            .and_then(|s| s.strip_prefix("Spell.ManaSpent "))
            && rec.get("Mode") == Some("SpellCast")
            && matches!(
                event,
                Some(Trigger::Cast {
                    copies: false,
                    nth: None,
                    ..
                })
            )
            && !self.in_effect
        {
            rd.get(payment_key);
            if secondary
                || cond != Some(None)
                || (payment_key == "ValidSAonCard" && rec.get("ValidSA").is_some())
            {
                self.block("trig:SpellCast payment combined with another event or condition");
                return None;
            }
            cond = if payment_key == "ValidSAonCard"
                && payment == "LTX"
                && self.svar("X") == Some("Count$CardManaCost")
            {
                Some(Some(Condition::Compare {
                    amount: Amount::TriggeringSpellManaShortfall,
                    cmp: Cmp::AtLeast,
                    n: 1,
                }))
            } else if payment_key == "ValidSA"
                && payment == "GTX"
                && matches!(event, Some(Trigger::Cast { by: Who::You, .. }))
                && self.svar("X") == Some("Count$CardPower")
                && self
                    .oracle_says("if the amount of mana spent to cast that spell is greater than")
                && rd
                    .rec
                    .get("TriggerDescription")
                    .is_some_and(|s| s.contains("greater than CARDNAME's power"))
            {
                Some(Some(Condition::CastPaymentExceedsPower))
            } else {
                self.compare(payment).map(|(cmp, n)| {
                    Some(Condition::Compare {
                        amount: Amount::TriggeringSpellManaSpent,
                        cmp,
                        n,
                    })
                })
            };
        }
        // CR 603.4 (2026-11-06). Original Werewolf conditions
        // concern all casts last turn. They can also appear on
        // an upkeep ability with an effect other than transform.
        if matches!(
            event,
            Some(Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                ..
            })
        ) {
            for (field, check) in [
                ("WerewolfTransformCondition", Condition::NoSpellsLastTurn),
                (
                    "WerewolfUntransformCondition",
                    Condition::PlayerCastTwoLastTurn,
                ),
            ] {
                if let Some(value) = rd.get(field) {
                    if value != "True" || cond != Some(None) {
                        self.block(format!("trig:{field} combined or negated"));
                    } else {
                        cond = Some(Some(check));
                    }
                }
            }
        }
        // D-391. Some enters triggers use the size check
        // without the keyword and have their own instructions.
        if rec.get("Condition") == Some("Evolve")
            && matches!(event, Some(Trigger::Enters(ObjFilter::Matching(_))))
            && matches!(
                rec.get("ValidCard"),
                Some("Creature.YouCtrl" | "Creature.YouCtrl+Other")
            )
            && cond == Some(None)
        {
            rd.get("Condition");
            cond = Some(Some(Condition::Evolve));
        }
        // Forge trigger fields are controller conditions. Recheck
        // an intervening if when resolving the trigger (CR 603.4).
        for word in ["Delirium", "Metalcraft", "Hellbent", "Threshold", "Revolt"] {
            if let Some(value) = rd.get(word) {
                if value != "True" || cond != Some(None) {
                    self.block(format!("trig:{word} combined or negated"));
                } else {
                    cond = Some(controller_condition(word));
                }
            }
        }
        if rec.get("Mode") == Some("Drawn")
            && rec.get("ValidPlayer") == Some("Player.Opponent+!Active")
        {
            if secondary
                || cond != Some(None)
                || !matches!(
                    event,
                    Some(Trigger::Draws {
                        who: Who::Opponent,
                        nth: Some(1)
                    })
                )
                || !self.oracle_says("if it's not their turn,")
            {
                self.block("trig:expected first draw outside that opponent's turn");
                return None;
            }
            cond = Some(Some(Condition::TriggeringPlayerNotActive));
        }
        if rec.get("Mode") == Some("Drawn")
            && rec.get("ValidCard") == Some("Card.OwnedBy Opponent.!Active")
        {
            if cond != Some(None)
                || secondary
                || !matches!(
                    event,
                    Some(Trigger::Draws {
                        who: Who::Opponent,
                        nth: None
                    })
                )
                || !self.oracle_says(
                    "whenever an opponent draws a card, if it isn't that player's turn,",
                )
            {
                self.block("trig:opponent's draw outside their turn");
                return None;
            }
            cond = Some(Some(Condition::TriggeringPlayerNotActive));
        }
        if rec.get("Mode") == Some("SpellCast")
            && rec.get("ValidActivatingPlayer") == Some("Opponent.!Active")
        {
            if secondary || cond != Some(None) {
                self.block("trig:nonactive opponent with additional condition");
                return None;
            }
            cond = Some(Some(Condition::TriggeringPlayerNotActive));
        }
        let (event, cond) = match event {
            // D-1408. The designation qualifies the attack
            // event, so a later change cannot cancel the trigger.
            Some(Trigger::PlayerAttacksWhen {
                by: Who::Opponent,
                check,
            }) if *check == AttackCheck::Against(card_model::Attacked::Player(Who::You))
                && rd.rec.get("NoResolvingCheck") == Some("True")
                && rd.rec.get("CheckDefinedPlayer") == Some("You.isMonarch")
                && cond == Some(Some(monarch_condition(Who::You))) =>
            {
                rd.get("NoResolvingCheck");
                (
                    Some(Trigger::PlayerAttacksWhen {
                        by: Who::Opponent,
                        check: Box::new(AttackCheck::AgainstYouAsMonarch),
                    }),
                    Some(None),
                )
            }
            // CR 508.1: only the active player declares attackers. A check
            // for having attacked this turn also requires it to be your turn.
            Some(Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::Any,
            }) if matches!(
                cond,
                Some(Some(Condition::Compare {
                    amount: Amount::AttackersDeclared,
                    cmp: Cmp::AtLeast,
                    n: 1..
                }))
            ) =>
            {
                (
                    Some(Trigger::BeginningOf {
                        step: TriggerStep::EndStep,
                        whose: Who::You,
                    }),
                    cond,
                )
            }
            Some(Trigger::PlayerAttacks {
                by: Who::Any | Who::You,
                with: Some(_),
                at_least: 1,
            }) if rd.rec.get("NoResolvingCheck") == Some("True")
                && rd.rec.get("ValidAttackers") == Some("Creature.YouCtrl")
                && rd.rec.get("ValidAttackersAmount").is_none()
                && self.oracle_says("attack with creatures with total power")
                && !self.oracle_says("for the first time each turn") =>
            {
                rd.get("NoResolvingCheck");
                let Some(check @ AttackCheck::WithTotalPower { .. }) =
                    cond.and_then(|c| self.attack_check(c))
                else {
                    self.block("trig:AttackersDeclared total power");
                    return None;
                };
                (
                    Some(Trigger::PlayerAttacksWhen {
                        by: Who::You,
                        check: Box::new(check),
                    }),
                    Some(None),
                )
            }
            Some(Trigger::PlayerAttacks {
                by: Who::You,
                with: None,
                at_least: 1,
            }) if rd.rec.get("NoResolvingCheck") == Some("True")
                && rd.rec.get("ValidAttackers") == Some("Card.Self")
                && rd.rec.get("ValidAttackersAmount").is_none() =>
            {
                rd.get("NoResolvingCheck");
                let Some(AttackCheck::WithOthers { mut what, at_least }) =
                    cond.and_then(|c| self.attack_check(c))
                else {
                    self.block("trig:AttackersDeclared companion requirement");
                    return None;
                };
                if what.controller == Who::Opponent {
                    self.block("trig:opponent cannot attack with this source");
                    return None;
                }
                // CR 508.1a. All creatures in this declaration are yours.
                what.controller = Who::Any;
                (
                    Some(Trigger::PlayerAttacksWhen {
                        by: Who::You,
                        check: Box::new(AttackCheck::WithOthers { what, at_least }),
                    }),
                    Some(None),
                )
            }
            Some(Trigger::PlayerAttacks {
                by: Who::You,
                with: None,
                at_least: 1,
            }) if rd.rec.get("NoResolvingCheck") == Some("True")
                && rd.rec.get("ValidAttackers").is_none()
                && rd.rec.get("ValidAttackersAmount").is_none() =>
            {
                rd.get("NoResolvingCheck");
                let check = cond.and_then(|c| self.attack_check(c));
                if !matches!(check, Some(AttackCheck::While(_))) {
                    self.block("trig:AttackersDeclared NoResolvingCheck condition");
                }
                (
                    check.map(|check| Trigger::PlayerAttacksWhen {
                        by: Who::You,
                        check: Box::new(check),
                    }),
                    Some(None),
                )
            }
            Some(Trigger::Attacks(ObjFilter::This))
                if rd.rec.get("NoResolvingCheck") == Some("True") =>
            {
                rd.get("NoResolvingCheck");
                let check = if cond == Some(None)
                    && rd.rec.get("CheckDefinedPlayer") == Some("You.withMostLife")
                    && !self.oracle_says("attacks, if")
                {
                    // CR 508.1m. The event is qualified by
                    // your life total at declaration only.
                    rd.get("CheckDefinedPlayer");
                    Some(AttackCheck::ControllerHasMostLife)
                } else {
                    cond.and_then(|c| self.attack_check(c))
                };
                (
                    check.map(|check| Trigger::AttacksWhen {
                        attacker: ObjFilter::This,
                        check: Box::new(check),
                    }),
                    Some(None),
                )
            }
            _ => (event, cond),
        };
        Some(TriggerPattern {
            before,
            event,
            cond,
            decider,
            secondary,
            entry_source,
            infinity,
            graveyard_source,
            discard_return,
        })
    }
}
