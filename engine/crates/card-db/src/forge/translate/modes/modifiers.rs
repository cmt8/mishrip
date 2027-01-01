//! Targeted modifiers and damage.

use super::super::{Named, Tx};
use super::{ModeInput, ModeMatch};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_modifiers(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("SP", "Pump"))
            && first.get("ValidTgts") == Some("Creature")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, r)| {
                    key == name
                        && r.head() == Some(("DB", "Repeat"))
                        && r.get("RepeatCheckSVar").is_some()
                })
            })
        {
            let mode = self.coin_streak(first);
            if mode.is_none() {
                self.block("Repeat:unsupported flip loop, counters or rewards");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("SP", "Pump"))
            && first.get("ValidTgts") == Some("Instant.YouOwn+cmcLEX")
            && first.get("RememberObjects") == Some("Targeted")
        {
            let mode = self.graveyard_pair(first);
            if mode.is_none() {
                self.block("Play:unsupported graveyard pair");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.trig.named("TriggeredTarget") == Some(Named::It)
            && first.head() == Some(("DB", "Pump"))
            && first.get("RememberObjects") == Some("TriggeredTargetLKICopy")
        {
            let mode = self.remembered_damage(first);
            if mode.is_none() {
                self.block("damage:unsupported remembered dealer");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_modifiers(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "AB"
            && self.permanent()
            && self.granting == 0
            && !self.in_delayed
            && !self.in_effect
            && !self.has_x_cost
            && first.head() == Some(("AB", "Pump"))
            && first.get("ValidTgts").is_some()
            && first.get("SubAbility").is_some_and(|s| {
                self.records.iter().any(|(name, r)| {
                    name == s
                        && r.head() == Some(("DB", "RollDice"))
                        && r.get("ResultSVar").is_some()
                })
            })
            && let Some(mode) = self.rolled_library_depth(first)
        {
            return Break(Some(mode));
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "Pump"))
            && first.get("TargetType") == Some("SpellAbility.numTargets GE1")
        {
            let m = self.retarget_roll(first);
            if m.is_none() {
                self.block("RollDice:unrecognized retargeting chain");
            }
            return Break(m);
        }
        self.remembered_group_mode(input)?;
        if !priced_mode
            && !triggered
            && ((self.in_spell && root == "SP")
                || (root == "AB"
                    && self.permanent()
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && !self.has_x_cost
                    && first.get("TgtZone") == Some("Graveyard")))
            && first.head() == Some((root, "Pump"))
            && first.get("SubAbility").is_some_and(|n| {
                self.records.iter().any(|(key, r)| {
                    key == n
                        && matches!(r.head(), Some(("DB", "DestroyAll" | "ChangeZoneAll")))
                        && r.get("ValidCards")
                            .or(r.get("ChangeType"))
                            .is_some_and(|v| {
                                v.ends_with("+sharesNameWith Targeted")
                                    || v.ends_with(
                                        "+sharesNameWith Targeted+ControlledBy TargetedController",
                                    )
                            })
                })
            })
        {
            let result = self.remove_same_name(first);
            if result.is_none() {
                self.block("Pump:unsupported same-name group");
            }
            return Break(result);
        }
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "SP"
            && (first.head() == Some(("SP", "DealDamage")) && first.get("ExcessSVar").is_some()
                || first.head() == Some(("SP", "Pump"))
                    && first.get("SubAbility").is_some_and(|name| {
                        self.records
                            .iter()
                            .any(|(n, r)| n == name && r.get("ExcessSVar").is_some())
                    }))
        {
            let mode = self.excess_damage(first);
            if mode.is_none() {
                self.block("damage:unsupported excess damage follow-up");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_modifiers(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "Pump"))
            && first.get("TargetType") == Some("Spell")
            && first.get("ImprintCards") == Some("TargetedSource")
        {
            let mode = self.targeted_spell_exchange(first);
            if mode.is_none() {
                self.block("ControlSpell:unsupported targeted exchange");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Pump"))
            && first.get("ValidTgts").is_some()
            && first.get("SubAbility").is_some_and(|sub| {
                self.records.iter().any(|(key, r)| {
                    key == sub
                        && r.head() == Some(("DB", "Branch"))
                        && r.get("BranchConditionSVar").is_some_and(|n| {
                            self.face
                                .svars
                                .get(n)
                                .is_some_and(|s| s == "Count$AltCost.1.0")
                        })
                })
            })
        {
            let mode = self.alternative_draw(first);
            if mode.is_none() {
                self.block("Branch:unsupported alternative cost draw");
            }
            return Break(mode);
        }

        if triggered
            && !priced_mode
            && self.permanent()
            && !self.in_delayed
            && !self.in_effect
            && first.head() == Some(("DB", "DealDamage"))
            && first.get("RememberAmount") == Some("True")
        {
            let mode = self.gain_damage_dealt(first);
            if mode.is_none() {
                self.block("DealDamage:unsupported remembered damage");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "DealDamage"))
            && first.get("DamageMap") == Some("True")
            && first.get("DamageSource") == Some("ThisTargetedCard")
        {
            let mode = self.power_damage_pair(first);
            if mode.is_none() {
                self.block("DamageMap:unsupported self-damage and second target");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "DealDamage"))
            && first.get("DamageMap") == Some("True")
            && first.get("SubAbility").is_some_and(|n| {
                self.records
                    .iter()
                    .any(|(key, r)| key == n && r.get("TargetUnique") == Some("True"))
            })
        {
            let mode = self.damage_to_others(first);
            if mode.is_none() {
                self.block("DamageMap:unsupported primary and other targets");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "Pump"))
            && first.get("TargetsForEachPlayer").is_some()
            && first.get("SubAbility").is_some()
        {
            let mode = self.offer_target_exile(first);
            if mode.is_none() {
                self.block("Pump:unsupported per-opponent exile offer");
            }
            return Break(mode);
        }
        self.private_piles_mode(input)?;
        if !triggered
            && !priced_mode
            && matches!(root, "SP" | "AB")
            && first.head() == Some((root, "Pump"))
            && matches!(
                first.get("ValidTgts"),
                Some("Player" | "Opponent" | "Player.Opponent")
            )
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, r)| {
                    key == name
                        && r.head() == Some(("DB", "GainControl"))
                        && r.get("NewController") == Some("ParentTarget")
                })
            })
        {
            let mode = self.give_target_permanent(first, root);
            if mode.is_none() {
                self.block("GainControl:unsupported recipient, permanent or duration");
            }
            return Break(mode);
        }
        self.staged_search_mode(input)?;
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "Pump"))
            && first.get("ValidTgts") == Some("Player")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "GenericChoice"))
                        && r.get("FallbackAbility").is_some()
                })
            })
        {
            let mode = self.targeted_payment(first);
            if mode.is_none() {
                self.block("GenericChoice:unsupported alternative payments");
            }
            return Break(mode);
        }
        Continue(())
    }
}
