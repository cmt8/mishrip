//! Placing and moving counters.

use super::super::{Chain, Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{ActivationZone, Amount, Effect, Mode, ObjRef, PlayerRef};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_counters(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "AB"
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.from_zone == ActivationZone::Battlefield
            && first.head() == Some(("AB", "PutCounter"))
            && first.get("Defined") == Some("ExiledCards")
        {
            let result = self.suspend_payment(first);
            if result.is_none() {
                self.block("PutCounter:unsupported exiled payment");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "PutCounter"))
            && first.get("Defined") == Some("You")
            && first.get("CounterType") == Some("ENERGY")
            && first.get("TgtZone") == Some("Graveyard")
            && first.get("ValidTgts").is_some()
        {
            let mode = self.energy_return(first);
            if mode.is_none() {
                self.block("PutCounter:unsupported targeted energy payment");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && self.from_zone == ActivationZone::Battlefield
            && first.head() == Some(("AB", "MoveCounter"))
            && (first.get("CounterType") == Some("EachNotOn") || first.get("NonZero").is_some())
        {
            let mode = self.transfer_counter_kinds(first);
            if mode.is_none() {
                self.block("MoveCounter:unsupported counter kinds or positive transfer");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_counters(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;

        if triggered
            && !priced_mode
            && self.permanent()
            && !self.in_delayed
            && !self.in_effect
            && first.head() == Some(("DB", "PutCounter"))
            && first.get("RememberAmount") == Some("True")
            && root == "DB"
        {
            let mode = self.counter_reflexive(first);
            if mode.is_none() {
                self.block("PutCounter:unsupported remembered placement");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "PutCounter"))
            && first.get("RememberPut").is_some()
        {
            let mode = self.counter_recipients(first, false);
            if mode.is_none() {
                self.block("PutCounter:unsupported subsequent effect on recipients");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && first.head() == Some(("DB", "PutCounter"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "Repeat")))
            })
            && let Some(mode) = self.counter_payments(first)
        {
            return Break(Some(mode));
        }
        if root == "SP"
            && !triggered
            && !priced_mode
            && first.head() == Some(("SP", "PutCounter"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "PutCounter"))
                        && r.get("TargetUnique").is_some()
                })
            })
        {
            let mode = self.counters_on_distinct_targets(first);
            if mode.is_none() {
                self.block("PutCounter:unsupported distinct placements");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// CR 122.5. A single permanent supplies the other endpoint.
    /// The conditional draw is part of the positive transfer only.
    fn transfer_counter_kinds(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{CounterRoute, MoveCount};
        let cost = first.get("Cost")?;
        let target = first.get("ValidTgts")?;
        if target != "Permanent.YouCtrl+Other" {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots_of(target, 1, 1, &mut chain, false, false)?;
        let effect = if first.get("CounterType") == Some("EachNotOn") {
            require_fields(
                first,
                &[
                    ("AB", "MoveCounter"),
                    ("Cost", cost),
                    ("Defined", "Self"),
                    ("ValidTgts", target),
                    ("CounterNum", "1"),
                    ("CounterType", "EachNotOn"),
                ],
            )?;
            Effect::MoveCounters {
                route: CounterRoute::Between {
                    from: ObjRef::Target(0),
                    to: ObjRef::This,
                },
                kind: None,
                count: MoveCount::EachMissing,
            }
        } else {
            let next = first.get("SubAbility")?;
            require_fields(
                first,
                &[
                    ("AB", "MoveCounter"),
                    ("Cost", cost),
                    ("Source", "Self"),
                    ("ValidTgts", target),
                    ("CounterNum", "Any"),
                    ("CounterType", "Any"),
                    ("NonZero", "True"),
                    ("RememberPut", "True"),
                    ("SubAbility", next),
                ],
            )?;
            let draw = self.sub(next)?;
            let test = draw.get("ConditionCheckSVar")?;
            let end = draw.get("SubAbility")?;
            require_fields(
                draw,
                &[
                    ("DB", "Draw"),
                    ("ConditionCheckSVar", test),
                    ("SubAbility", end),
                ],
            )?;
            require_fields(
                self.sub(end)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            if self.svar(test)? != "Remembered$Amount" {
                return None;
            }
            Effect::IfDone {
                first: Box::new(Effect::MoveCounters {
                    route: CounterRoute::Between {
                        from: ObjRef::This,
                        to: ObjRef::Target(0),
                    },
                    kind: None,
                    count: MoveCount::OneOrMore,
                }),
                then: Box::new(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                }),
            }
        };
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect,
        })
    }
}
