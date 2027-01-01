//! Countering, controlling, copying or suspending spells.

use super::super::Tx;
use super::{ModeInput, ModeMatch};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn linked_stack(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("SP", "Counter"))
            && first.get("ConditionCheckSVar").is_some()
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "Counter"))
                        && r.get("Destination") == Some("Battlefield")
                })
            })
        {
            let mode = self.counter_into_play(first);
            if mode.is_none() {
                self.block("Counter:unsupported conditional battlefield destination");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("SP", "Counter"))
            && first.get("TargetType") == Some("Activated,Triggered")
            && first.get("RememberCountered").is_some()
        {
            let result = self.counter_and_prevent_activations(first);
            if result.is_none() {
                self.block("Counter:unsupported activation restriction");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.entered
            && self.trig.it_is_this
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("DB", "Counter"))
            && first.get("RememberCountered").is_some()
        {
            if first.get("TargetType") == Some("Spell") && first.get("Destination") == Some("Exile")
            {
                let mode = self.counter_then_cast(first);
                if mode.is_none() {
                    self.block("Counter:unsupported immediate cast");
                }
                return Break(mode);
            }
            let result = self.counter_and_suppress(first);
            if result.is_none() {
                self.block("Counter:unsupported ability loss");
            }
            return Break(result);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.in_trigger
            && self.trig.spell
            && self.permanent()
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && first.head() == Some(("DB", "CopySpellAbility"))
            && first.get("RememberNewCard") == Some("True")
        {
            let result = self.grant_permanent_copy(first);
            if result.is_none() {
                self.block("CopySpellAbility:unsupported permanent copy grant");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn remaining_stack(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.spell
            && self.optional_trigger
            && first.head() == Some(("DB", "ControlSpell"))
            && first.get("Mode") == Some("Exchange")
        {
            let mode = self.exchange_spell(first);
            if mode.is_none() {
                self.block("ControlSpell:expected retarget only after complete exchange");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && (first.head() == Some(("SP", "ControlSpell"))
                || (first.head() == Some(("SP", "FlipCoin"))
                    && first.get("WinSubAbility").is_some_and(|key| {
                        self.records
                            .iter()
                            .any(|(n, r)| n == key && r.head() == Some(("DB", "ControlSpell")))
                    })))
        {
            let mode = self.gain_spell(first);
            if mode.is_none() {
                self.block("ControlSpell:unsupported control and targeting chain");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && !self.has_x_cost
            && first.head() == Some(("SP", "Counter"))
            && first
                .get("Defined")
                .is_some_and(|v| v.starts_with("ValidStack "))
            && (first.get("RememberCountered").is_some()
                || first.get("RememberCounteredSA").is_some())
        {
            let mode = self.counted_stack_counters(first);
            if mode.is_none() {
                self.block("Counter:unsupported group count follow-up");
            }
            return Break(mode);
        }
        self.suspend_mode(input)?;
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Counter"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "Scry"))
                        && r.get("ConditionCheckSVar").is_some()
                })
            })
        {
            let result = self.counter_with_commander_bonus(first);
            if result.is_none() {
                self.block("Counter:unsupported conditional scry");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Counter"))
            && first.get("RememberForCounter").is_some()
        {
            let mode = if first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "DelayedTrigger")))
            }) {
                self.counter_spent_mana(first)
            } else {
                self.counter_different(first)
            };
            if mode.is_none() {
                self.block("Counter:unsupported use of remembered spell");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn suspend_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.get("Destination") == Some("Exile")
            && ((first.head() == Some(("SP", "Counter"))
                && first.get("RememberCountered").is_some())
                || (first.head() == Some(("SP", "ChangeZone"))
                    && first.get("WithCountersType") == Some("TIME")
                    && first.get("RememberChanged").is_some()))
        {
            let mode = self.suspend_target(first);
            if mode.is_none() {
                self.block("exile:unsupported time counters or suspend grant");
            }
            return Break(mode);
        }
        Continue(())
    }
}
