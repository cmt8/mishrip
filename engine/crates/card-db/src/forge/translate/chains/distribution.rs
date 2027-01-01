//! Dividing counts and damage across targets and players.

use super::super::{ModeInput, ModeMatch, Tx};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn divided_instructions(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "DB"
            && first.head() == Some(("DB", "Pump"))
            && first.get("ValidTgts") == Some("Player")
            && first.get("SubAbility").is_some_and(|n| {
                self.records.iter().any(|(name, r)| {
                    name == n
                        && r.head() == Some(("DB", "Token"))
                        && r.get("TokenAmount")
                            .and_then(|a| self.face.svars.get(a))
                            .is_some_and(|s| s.ends_with(".TargetedPlayerCtrl"))
                })
            })
        {
            let result = self.tokens_for_one_player(first);
            if result.is_none() {
                self.block("Token:unsupported target player count");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Token"))
            && first.get("TargetMin") == Some("0")
            && first.get("TokenOwner") == Some("You")
            && first.get("TokenAmount").is_some_and(|name| {
                self.face
                    .svars
                    .get(name)
                    .is_some_and(|s| s.ends_with(".TargetedPlayerCtrl"))
            })
        {
            let result = self.tokens_for_opponents(first);
            if result.is_none() {
                self.block("Token:expected a combined count for chosen opponents");
            }
            return Break(result);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "DealDamage"))
            && first.get("DividedAsYouChoose").is_some_and(|key| {
                self.face
                    .svars
                    .get(key)
                    .is_some_and(|n| n.starts_with("Count$Valid "))
            })
        {
            let result = self.divided_controlled_count(first);
            if result.is_none() {
                self.block("DealDamage:expected division of a controlled permanent count");
            }
            return Break(result);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "PutCounter"))
            && first.get("DividedUpTo").is_some()
        {
            let result = self.divided_life_counters(first);
            if result.is_none() {
                self.block("PutCounter:expected matching life gained and division limits");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "Pump"))
            && first.get("ValidTgts") == Some("Player")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(k, r)| k == name && r.head() == Some(("DB", "Investigate")))
            })
        {
            let mode = self.investigate_for_players(first);
            if mode.is_none() {
                self.block("Investigate:unsupported creature count across players");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && self.has_x_cost
            && first.head() == Some(("SP", "DealDamage"))
            && first.get("DivideEvenly") == Some("RoundedDown")
        {
            let mode = self.divide_evenly(first);
            if mode.is_none() {
                self.block("division:expected X divided evenly among any number of targets");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.has_x_cost
            && first.head() == Some(("SP", "DealDamage"))
            && first.get("DividedAsYouChoose").is_some_and(|a| {
                self.face
                    .svars
                    .get(a)
                    .is_some_and(|s| s == "Count$Valid Creature.YouCtrl$GreatestCardPower")
            })
        {
            let mode = self.divided_power_damage(first);
            if mode.is_none() {
                self.block("division:unsupported greatest power target group");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.has_x_cost
            && matches!(first.head(), Some(("SP", "DealDamage" | "PutCounter")))
            && first.get("DividedAsYouChoose") == Some("X")
        {
            let mode = self.divided_announced_x(first);
            if mode.is_none() {
                self.block("division:expected announced X and matching target pool");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.has_x_cost
            && first.head() == Some(("SP", "DealDamage"))
            && first.get("DividedAsYouChoose").is_some_and(|name| {
                self.face.svars.contains_key(name)
                    && self
                        .svar(name)
                        .is_some_and(|s| s.starts_with("Count$Compare X LT"))
            })
        {
            let result = self.divided_x_damage(first);
            if result.is_none() {
                self.block("DealDamage:expected matching division of X or twice X");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && matches!(root, "AB" | "SP")
            && first.head() == Some((root, "Poison"))
            && first.get("ConditionCheckSVar").is_some_and(|key| {
                self.face.svars.contains_key(key)
                    && self.svar(key) == Some("TargetedPlayer$Counters.Poison")
            })
        {
            let result = self.poison_gap(first, root);
            if result.is_none() {
                self.block("Poison:expected matching threshold and targeted counter difference");
            }
            return Break(result);
        }
        Continue(())
    }
}
