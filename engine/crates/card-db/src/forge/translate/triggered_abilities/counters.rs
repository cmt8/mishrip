//! Counter placement, removal, cast costs and threshold events.

use super::super::{Rd, Record, Tx, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Amount, Body, ContinuousEffect, Effect, Keyword, Mode, ObjFilter, ObjRef,
    PlayerRef, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// D-1271. The mana symbol belongs to the spell or activation itself,
    /// independently of which mana cost was paid and the value chosen for X.
    pub(super) fn x_cost_trigger(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if !self.permanent() || self.granting != 0 || self.in_effect || self.in_delayed {
            return None;
        }
        let exec = rec.get("Execute")?;
        let sub = self.sub(exec)?;
        let mut fields = vec![
            ("ValidActivatingPlayer", "You"),
            ("Execute", exec),
            ("TriggerZones", "Battlefield"),
            ("HasXManaCost", "True"),
        ];
        let (when, effect) = match rec.get("Mode")? {
            "SpellCast" => {
                fields.extend([("Mode", "SpellCast"), ("ValidCard", "Permanent")]);
                require_fields(
                    sub,
                    &[
                        ("DB", "ChangeX"),
                        ("Defined", "TriggeredSpellAbility"),
                        ("Value", "TriggeredSpellAbility>Count$xPaid/Twice"),
                    ],
                )?;
                (Trigger::CastPermanentWithX, Effect::DoubleSpellX)
            }
            "SpellAbilityCast" => {
                fields.extend([
                    ("Mode", "SpellAbilityCast"),
                    ("ValidSA", "Instant,Sorcery,Activated"),
                ]);
                (
                    Trigger::CastOrActivateWithX,
                    Self::copy_triggering_action(sub)?,
                )
            }
            _ => return None,
        };
        require_fields(rec, &fields)?;
        Some((
            exec,
            AbilityDef::Triggered {
                when,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect,
                }),
            },
        ))
    }

    // D-1338. Remember the recipients of a single placement, not
    // the number of colors chosen or the number of counters.
    pub(super) fn dragon_counters_by_color(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Mode") != Some("Phase")
            || rec.get("Phase") != Some("Upkeep")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let put = self.sub(exec)?;
        let win = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Choices", "Dragon.ChosenColor+YouCtrl"),
                ("ChoiceTitle", put.get("ChoiceTitle")?),
                ("CounterType", "P1P1"),
                ("CounterNum", "1"),
                ("RememberPut", "True"),
                ("ForColor", "True"),
                ("SubAbility", win),
            ],
        )?;
        let condition = self.sub(win)?;
        let count = condition.get("ConditionCheckSVar")?;
        let cleanup = condition.get("SubAbility")?;
        require_fields(
            condition,
            &[
                ("DB", "WinsGame"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ5"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(count)? != "Count$RememberedSize" {
            return None;
        }
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::BeginningOf {
                    step: TriggerStep::Upkeep,
                    whose: Who::You,
                },
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::DragonCountersByColor,
                }),
            },
        ))
    }

    /// D-1763. Only the suspended card watches, and only its
    /// own time counters are involved.
    pub(super) fn suspended_counter(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        use card_model::SuspendedEvent::*;
        if self.granting != 0 || self.in_effect || self.in_delayed {
            return None;
        }
        let exec = rec.get("Execute")?;
        let present = rec.get("IsPresent")?;
        let mut fields = vec![
            ("TriggerZones", "Exile"),
            ("PresentZone", "Exile"),
            ("IsPresent", present),
            ("Execute", exec),
        ];
        let event = match (rec.get("Mode")?, rec.get("OptionalDecider")) {
            ("SpellCast", who) => {
                fields.extend([
                    ("Mode", "SpellCast"),
                    ("ValidCard", "Card"),
                    ("ValidActivatingPlayer", "Opponent"),
                ]);
                match who {
                    None => OpponentCastRemove,
                    Some("TriggeredActivator") => {
                        fields.push(("OptionalDecider", "TriggeredActivator"));
                        OpponentCastMayAdd
                    }
                    _ => return None,
                }
            }
            ("ChangesZone", Some("You")) => {
                fields.extend([
                    ("Mode", "ChangesZone"),
                    ("ValidCard", "Card.!token+OppOwn"),
                    ("Origin", "Any"),
                    ("Destination", "Graveyard"),
                    ("OptionalDecider", "You"),
                ]);
                OpponentGraveyardMayRemove
            }
            _ => return None,
        };
        require_fields(rec, &fields)?;
        let op = if event == OpponentCastMayAdd {
            "PutCounter"
        } else {
            "RemoveCounter"
        };
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", op),
                ("Defined", "Self"),
                ("CounterType", "TIME"),
                ("CounterNum", "1"),
            ],
        )?;
        Some((exec, event.trigger()))
    }

    /// D-1130. CR 603.8. The count belongs to the trigger, not
    /// to an intervening condition that would be checked again.
    pub(in super::super) fn state_threshold(&mut self, rd: &Rd<'a>) -> Option<Trigger> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let filter = rd.get("IsPresent")?;
        // D-1125. Compare the number of matching permanents,
        // independent of how many counters any of them have.
        if let Some(compare) = rd.get("PresentCompare") {
            require_fields(
                rd.rec,
                &[
                    ("Mode", "Always"),
                    ("TriggerZones", "Battlefield"),
                    ("IsPresent", filter),
                    ("PresentCompare", compare),
                    ("Execute", rd.rec.get("Execute")?),
                ],
            )?;
            let at_least = positive_keyword_number(compare.strip_prefix("GE")?)?;
            let what = self.selector(filter)?;
            if what.controller != Who::You
                || !what.asks_only_characteristics()
                || what.chosen.is_some()
            {
                return None;
            }
            return Some(Trigger::ControlThreshold { what, at_least });
        }
        require_fields(
            rd.rec,
            &[
                ("Mode", "Always"),
                ("TriggerZones", "Battlefield"),
                ("IsPresent", filter),
                ("Execute", rd.rec.get("Execute")?),
            ],
        )?;
        let spec = filter.strip_suffix("+YouCtrl").unwrap_or(filter);
        let (n, kind) = spec
            .strip_prefix("Card.Self+counters_GE")?
            .split_once('_')?;
        let n = if n == "X" {
            self.svar(n)?.strip_prefix("Number$")?
        } else {
            n
        };
        let at_least = positive_keyword_number(n)?;
        Some(Trigger::CounterThreshold {
            kind: self.counter_kind(Some(kind))?,
            at_least,
        })
    }

    /// D-612. CR 603.8. The zero count is the trigger itself.
    /// Mandatory sacrifice is the cost of the follow-up action
    /// at resolution, not a choice while announcing the trigger.
    pub(super) fn no_counters(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Mode") != Some("Always")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        let filter = rec.get("IsPresent")?;
        require_fields(
            rec,
            &[
                ("Mode", "Always"),
                ("TriggerZones", "Battlefield"),
                ("IsPresent", filter),
                ("Execute", exec),
            ],
        )?;
        let kind = self.counter_kind(Some(filter.strip_prefix("Card.Self+counters_EQ0_")?))?;
        let make = self.sub(exec)?;
        let token = make.get("TokenScript")?;
        require_fields(
            make,
            &[
                ("AB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("Cost", "Mandatory Sac<1/CARDNAME>"),
            ],
        )?;
        if !self.oracle_says(&format!(
            "has no {} counters on it, sacrifice it. if you do, create ",
            card_model::describe::counter(kind)
        )) {
            return None;
        }
        self.ordinary_token(token);
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::NoCounters(kind),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::IfDone {
                        first: Box::new(Effect::SacrificeThis),
                        then: Box::new(Effect::CreateToken {
                            who: PlayerRef::You,
                            token: token.into(),
                            count: Amount::Fixed(1),
                        }),
                    },
                }),
            },
        ))
    }

    /// CR 603.5, 701.4a. The AB cost is offered on resolution.
    pub(super) fn behold_for_token(&mut self, rec: &'a Record, exec: &str) -> Option<AbilityDef> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let body = self.sub(exec)?;
        let cost = body.get("Cost")?;
        let token = body.get("TokenScript")?;
        require_fields(
            body,
            &[("AB", "Token"), ("Cost", cost), ("TokenScript", token)],
        )?;
        let kind =
            card_model::CreatureType::named(cost.strip_prefix("Behold<1/")?.strip_suffix('>')?)?;
        self.ordinary_token(token);
        Some(AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::BeholdForToken {
                    kind,
                    token: token.into(),
                },
            }),
            intervening_if: None,
            once_each_turn: false,
        })
    }

    /// D-2013. One resolving trigger chooses a linked card. Its
    /// resulting permanent receives haste, then a delayed sacrifice.
    pub(super) fn linked_counter_entry(
        &mut self,
        trigger: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if self.granting != 0 || self.in_effect || self.in_delayed || !self.permanent() {
            return None;
        }
        let placed = trigger.get("CounterType")?;
        require_fields(
            trigger,
            &[
                ("Mode", "CounterAddedOnce"),
                ("ValidCard", "Card.Self"),
                ("TriggerZones", "Battlefield"),
                ("CounterType", placed),
                ("Execute", exec),
            ],
        )?;
        let placement = self.counter_kind(Some(placed))?;
        let entry = self.sub(exec)?;
        let counter = entry.get("WithCountersType")?;
        let pump_key = entry.get("SubAbility")?;
        require_fields(
            entry,
            &[
                ("DB", "ChangeZone"),
                ("ChangeType", "Creature.ExiledWithSource"),
                ("GainControl", "True"),
                ("Origin", "Exile"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("RememberChanged", "True"),
                ("Destination", "Battlefield"),
                ("WithCountersType", counter),
                ("SubAbility", pump_key),
            ],
        )?;
        let kind = self.counter_kind(Some(counter))?;
        let pump = self.sub(pump_key)?;
        let clear = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("Defined", "Remembered"),
                ("KW", "Haste"),
                ("AtEOT", "Sacrifice"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(AbilityDef::Triggered {
            when: Trigger::CountersPlaced {
                what: ObjFilter::This,
                kind: Some(placement),
                by_you: false,
                how: card_model::CounterTrigger::OneOrMore,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::PutLinkedCreatureWithCounters {
                        kind,
                        number: 1,
                    })),
                    Effect::Apply {
                        what: ObjRef::Noted,
                        effects: vec![ContinuousEffect::AddKeywords(vec![Keyword::Haste])],
                        until_end_of_turn: false,
                    },
                    self.delayed_ending(
                        "Sacrifice",
                        TriggerStep::EndStep,
                        Who::Any,
                        ObjRef::Noted,
                        true,
                    ),
                ]),
            }),
        })
    }
}
