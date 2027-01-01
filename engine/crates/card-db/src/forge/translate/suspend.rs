//! Translate suspended cards, time counters and the activation that
//! puts a card into exile.

use super::{Record, Tx, positive_keyword_number, require_fields};
use card_model::{Effect, Mode, ObjRef, Selector, TargetFilter};

impl<'a> Tx<'a> {
    /// D-2184. ExiledCards refers to the payment's new exile
    /// object. The cost itself is parsed and validated separately.
    pub(super) fn suspend_payment(&mut self, first: &'a Record) -> Option<Mode> {
        let cost = first.get("Cost")?;
        let next = first.get("SubAbility")?;
        let count = first.get("CounterNum")?;
        require_fields(
            first,
            &[
                ("AB", "PutCounter"),
                ("Cost", cost),
                ("Defined", "ExiledCards"),
                ("CounterType", "TIME"),
                ("CounterNum", count),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "Pump"),
                ("Defined", "ExiledCards.withoutSuspend"),
                ("KW", "Suspend"),
                ("PumpZone", "Exile"),
                ("Duration", "Permanent"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileWithSuspend {
                what: ObjRef::Noted,
                time: positive_keyword_number(count)?,
                counter: false,
            },
        })
    }

    /// D-1001. This grant has no special action in hand. The
    /// condition is about the new card in exile, not the old object.
    fn grant_suspend(&mut self, grant: &'a Record) -> Option<()> {
        let end = grant.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Pump"),
            ("PumpZone", "Exile"),
            ("KW", "Suspend"),
            ("Duration", "Permanent"),
            ("SubAbility", end),
        ];
        if grant.get("Defined") == Some("Remembered.withoutSuspend") {
            fields.push(("Defined", "Remembered.withoutSuspend"));
        } else {
            fields.extend([
                ("Defined", "Remembered"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.withoutSuspend"),
            ]);
        }
        require_fields(grant, &fields)?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )
    }

    pub(super) fn suspend_time(&mut self, put: &'a Record) -> Option<u32> {
        let grant = put.get("SubAbility")?;
        let count = put.get("CounterNum")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Remembered"),
                ("CounterType", "TIME"),
                ("CounterNum", count),
                ("SubAbility", grant),
            ],
        )?;
        let grant = self.sub(grant)?;
        self.grant_suspend(grant)?;
        positive_keyword_number(count)
    }

    /// CR 707.10, 400.7. The original is the object of the cast
    /// event. The newly made copy cannot replace it in this link.
    pub(super) fn suspend_copied(&mut self, exile: &'a Record) -> Option<Effect> {
        let next = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let put = self.sub(next)?;
        Some(Effect::ExileWithSuspend {
            what: ObjRef::Triggering,
            time: self.suspend_time(put)?,
            counter: false,
        })
    }

    pub(super) fn suspend_target(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let valid = first.get("ValidTgts")?;
        let (target, time, counter) = if first.head() == Some(("SP", "Counter")) {
            require_fields(
                first,
                &[
                    ("SP", "Counter"),
                    ("TargetType", "Spell"),
                    ("ValidTgts", valid),
                    ("RememberCountered", "True"),
                    ("Destination", "Exile"),
                    ("SubAbility", next),
                ],
            )?;
            let target = if valid == "Card" {
                TargetFilter::Spell
            } else {
                self.spell_target(valid, "Counter", false)?
            };
            let put = self.sub(next)?;
            (target, self.suspend_time(put)?, true)
        } else {
            let count = first.get("WithCountersAmount")?;
            require_fields(
                first,
                &[
                    ("SP", "ChangeZone"),
                    ("ValidTgts", valid),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("WithCountersType", "TIME"),
                    ("WithCountersAmount", count),
                    ("RememberChanged", "True"),
                    ("SubAbility", next),
                ],
            )?;
            let target = match valid {
                "Creature" => TargetFilter::Creature,
                "Permanent" => TargetFilter::Permanent(vec![Selector::default()]),
                _ => return None,
            };
            let grant = self.sub(next)?;
            self.grant_suspend(grant)?;
            (target, positive_keyword_number(count)?, false)
        };
        Some(Mode {
            targets: vec![target],
            groups: Vec::new(),
            effect: Effect::ExileWithSuspend {
                what: ObjRef::Target(0),
                time,
                counter,
            },
        })
    }
}
