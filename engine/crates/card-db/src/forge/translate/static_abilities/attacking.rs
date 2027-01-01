//! Attack and block restrictions, requirements and exceptions.

use super::super::{Rd, Tx, cost_kind, enchanted_by_your_aura, mana_cost, static_countable};
use card_model::{AbilityDef, Affected, Amount, CombatRule, PlayerRule, Taxed, Who};

impl<'a> Tx<'a> {
    pub(super) fn goad_matching_names(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        self.rule_works_here(rd, "Goad")?;
        rd.get("Affected");
        rd.get("Goad");
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature.Other")?,
            rule: CombatRule::GoadSameName,
        })
    }

    pub(super) fn goad_smaller_creatures(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        self.rule_works_here(rd, "Goad")?;
        rd.get("Affected");
        rd.get("Goad");
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature.OppCtrl")?,
            rule: CombatRule::GoadLowerPower,
        })
    }

    pub(super) fn assign_as_unblocked(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let while_attacking = match rd.get("IsPresent") {
            None => false,
            Some("Card.Self+attacking") if self.granting == 0 => true,
            _ => {
                self.block("static:as unblocked condition");
                return None;
            }
        };
        let valid = rd.get("ValidCard").unwrap_or("");
        if rd.get("Optional") != Some("True")
            || while_attacking && valid != "Creature.YouCtrl"
            || !matches!(
                valid,
                "Card.Self"
                    | "Creature.Self"
                    | "Creature.YouCtrl"
                    | "Creature.YouCtrl+nonHuman"
                    | "Creature.EnchantedBy"
                    | "Creature.NoAbilities+YouCtrl"
            )
        {
            self.block("static:as unblocked subject or choice");
            return None;
        }
        Some(AbilityDef::CombatRule {
            affected: self.affected(valid)?,
            rule: CombatRule::AsUnblocked { while_attacking },
        })
    }

    pub(super) fn forbid_repeat_attacks(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let affected = match rd.get("ValidCard") {
            Some("Creature.attackedLastTurn") => self.affected("Creature")?,
            _ => Affected::This,
        };
        Some(AbilityDef::CombatRule {
            affected,
            rule: CombatRule::CantAttackAfterAttackingLastTurn,
        })
    }

    pub(super) fn attack_after_casting(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature.OppCtrl")?,
            rule: CombatRule::CantAttackAfterCasting,
        })
    }

    pub(super) fn attacker_hand_limit(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        if !matches!(
            self.svar("X"),
            Some("Count$ValidHand Card.YouOwn" | "Count$CardsInYourHand")
        ) {
            self.block("static:CantAttack unsupported power threshold");
            return None;
        }
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature")?,
            rule: CombatRule::CantAttackAboveHandSize,
        })
    }

    pub(super) fn prohibit_attack_on_source(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        rd.get("Target");
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature")?,
            rule: CombatRule::Conditional {
                test: Box::new(card_model::attached_to_creature()),
                rule: Box::new(CombatRule::CantAttackSource),
            },
        })
    }

    pub(super) fn prohibit_goaded_blocks(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature.OppCtrl")?,
            rule: CombatRule::CantBlockIfGoaded,
        })
    }

    pub(super) fn restrict_combatants(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        let affected = match rd.get("ValidCard") {
            // CR 303.4e. Test both the attachment and who
            // controls that host at the declaration.
            Some("Creature.EnchantedBy+ControlledBy Player.Other")
                if self.enchant == Some("Creature")
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent() =>
            {
                self.count_selector("Creature.OppCtrl+EnchantedBy")
                    .map(Affected::All)
            }
            Some("Creature.EnchantedBy Aura.YouCtrl")
                if mode == "CantAttack"
                    && !self.in_effect
                    && self.granting == 0
                    && self.permanent() =>
            {
                Some(Affected::All(enchanted_by_your_aura()))
            }
            Some(f) => self.affected(f),
            None => None,
        };
        let affected = affected.or_else(|| {
            self.block(format!("static:{mode}-who"));
            None
        })?;
        let compare = if mode == "CantBlock" && affected == Affected::This {
            self.block_against_active(rd)
        } else {
            None
        };
        let test = if compare.is_none() {
            self.combat_condition(rd)?
        } else {
            None
        };
        let conditional = |rule: CombatRule| match &test {
            Some(test) => CombatRule::Conditional {
                test: Box::new(test.clone()),
                rule: Box::new(rule),
            },
            None => rule,
        };
        let rule = if let Some(rule) = compare {
            rule
        } else if mode == "CantAttack"
            && (rd.rec.get("Target").is_some() || rd.rec.get("UnlessDefender").is_some())
        {
            if affected == Affected::This
                && !self.in_effect
                && rd.rec.get("Target")
                    == Some("Player.CardOwner,Planeswalker.ControlledBy Player.CardOwner")
            {
                rd.get("Target");
                CombatRule::CantAttackOwnerOrWalkers
            } else if affected == Affected::This
                && !self.in_effect
                && rd.rec.get("Target") == Some("Player.CardOwner")
            {
                rd.get("Target");
                CombatRule::CantAttackOwner
            } else if affected == Affected::This
                && !self.in_effect
                && rd.rec.get("Target") == Some("Player.attackedBySourceThisTurn")
            {
                rd.get("Target");
                CombatRule::CantRepeatPlayer
            } else {
                let on = self.attack_destination(rd, mode)?;
                let unless = match rd.get("UnlessDefender") {
                    None => None,
                    Some(test) => Some(self.defender_test(test)?),
                };
                CombatRule::CantAttackAt { on, unless }
            }
        } else if mode == "CantBlock" {
            CombatRule::CantBlock
        } else {
            if mode == "CantAttack,CantBlock" {
                self.additional.push(AbilityDef::CombatRule {
                    affected: affected.clone(),
                    rule: conditional(CombatRule::CantBlock),
                });
            }
            CombatRule::CantAttack
        };
        Some(AbilityDef::CombatRule {
            affected,
            rule: conditional(rule),
        })
    }

    pub(super) fn restrict_combat_groups(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        let test = self.combat_condition(rd)?;
        let key = if mode == "AttackRestrict" {
            "MaxAttackers"
        } else {
            "MaxBlockers"
        };
        let Some(max) = rd.get(key).and_then(|n| n.parse::<u32>().ok()) else {
            self.block(format!("static:{mode} needs a fixed maximum"));
            return None;
        };
        let rule = match (mode, rd.get("ValidDefender")) {
            ("AttackRestrict", None) => CombatRule::MaxAttackers { max, you: false },
            ("AttackRestrict", Some("You")) => CombatRule::MaxAttackers { max, you: true },
            ("AttackRestrict", Some("Card.Self"))
                if !self.in_effect
                    && self.granting == 0
                    && self.face.types.iter().any(|t| t == "Planeswalker") =>
            {
                CombatRule::MaxAttackingSource(max)
            }
            ("BlockRestrict", None) => CombatRule::MaxBlockers(max),
            ("BlockRestrict", Some("Opponent")) if self.in_effect => {
                CombatRule::MaxOpponentBlockers(max)
            }
            _ => {
                self.block(format!("static:{mode} unsupported defender"));
                return None;
            }
        };
        let rule = match test {
            Some(test) => CombatRule::Conditional {
                test: Box::new(test),
                rule: Box::new(rule),
            },
            None => rule,
        };
        Some(AbilityDef::CombatRule {
            affected: Affected::This,
            rule,
        })
    }

    pub(super) fn require_companions(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidAttacker");
        Some(AbilityDef::CombatRule {
            affected: self.affected(rd.get("ValidCard")?)?,
            rule: CombatRule::MustJoinAttack,
        })
    }

    pub(super) fn require_attack_or_block(
        &mut self,
        rd: &Rd<'a>,
        mode: &str,
    ) -> Option<AbilityDef> {
        let test = self.combat_condition(rd)?;
        let affected = rd.get("ValidCreature").and_then(|f| self.affected(f));
        let affected = affected.or_else(|| {
            self.block(format!("static:{mode}-who"));
            None
        })?;
        let rule = match (mode, rd.rec.get("MustAttack")) {
            ("MustAttack", Some(dest))
                if affected == Affected::This
                    && !self.in_effect
                    && let Some(name) = dest.strip_prefix("Opponent.lifeEQ")
                    && self
                        .face
                        .svars
                        .get(name)
                        .is_some_and(|s| s == "Count$OppGreatestLifeTotal") =>
            {
                rd.get("MustAttack");
                self.svar(name)?;
                CombatRule::MustAttackHighestLifeOpponent
            }
            ("MustAttack", Some("Player.Other")) => {
                rd.get("MustAttack");
                CombatRule::MustAttackOtherPlayer
            }
            ("MustAttack", Some("You")) => {
                rd.get("MustAttack");
                CombatRule::MustAttackYou
            }
            // Leave unsupported parameter values unread for rd.finish.
            ("MustAttack", _) => CombatRule::MustAttack,
            _ => CombatRule::MustBlock,
        };
        let rule = match test {
            Some(test) => CombatRule::Conditional {
                test: Box::new(test),
                rule: Box::new(rule),
            },
            None => rule,
        };
        Some(AbilityDef::CombatRule { affected, rule })
    }

    pub(super) fn attack_requirement_cost(
        &mut self,
        rd: &Rd<'a>,
        mode: &str,
        animated: bool,
    ) -> Option<AbilityDef> {
        let affected = rd.get("ValidCard").and_then(|f| self.affected(f));
        let affected = affected.or_else(|| {
            self.block("static:CantAttackUnless-who");
            None
        })?;
        let on = self.attack_destination(rd, mode)?;
        let cost = rd.get("Cost").unwrap_or("?");
        let rule = if rd.rec.get("RememberingAttacker") == Some("True")
            && rd.rec.get("ValidCard") == Some("Creature.HasCounters")
            && cost == "X"
            && self.svar(cost) == Some("Remembered$CardCounters.ALL")
        {
            rd.get("RememberingAttacker");
            CombatRule::AttackCounterTax { on }
        } else if let Ok(Some(mana)) = mana_cost(cost)
            && let [card_model::ManaSymbol::Phyrexian(color)] = mana.symbols.as_slice()
        {
            CombatRule::AttackPhyrexian { on, color: *color }
        } else {
            let amount = if let Ok(n) = cost.parse::<u32>() {
                Some(Amount::Fixed(n))
            } else if cost.chars().all(|c| c.is_ascii_alphanumeric())
                && cost.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && self.svar(cost).is_some()
            {
                let a = self.expr(cost)?;
                // Counted as a static ability counts (`layers::count_amount`): nothing
                // that only means something while a spell or ability resolves.
                if static_countable(&a) {
                    Some(a)
                } else {
                    self.block("static:CantAttackUnless cost counted while resolving");
                    None
                }
            } else {
                self.block(format!("static:CantAttackUnless cost {}", cost_kind(cost)));
                None
            }?;
            CombatRule::AttackTax { on, amount }
        };
        // CR 508.1f,h. A defending permanent isn't tapped as an
        // attacker between legality and pricing. A condition on
        // a possible attacker itself would need a later check.
        let rule = if on != Taxed::Anyone
            && (rd.rec.get("IsPresent") == Some("Card.Self+untapped")
                || rd.rec.get("Condition") == Some("EnduringStory")
                    && rd.rec.get("IsPresent").is_none()
                    && rd.rec.get("CheckSVar").is_none())
            && !animated
            && !self.in_effect
            && self.permanent()
        {
            let test = self.combat_condition(rd)??;
            CombatRule::Conditional {
                test: Box::new(test),
                rule: Box::new(rule),
            }
        } else {
            rule
        };
        Some(AbilityDef::CombatRule { affected, rule })
    }

    pub(super) fn block_requirement_cost(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        let Some(amount) = rd.get("Cost").and_then(|s| s.parse::<u32>().ok()) else {
            self.block("static:CantBlockUnless cost");
            return None;
        };
        let rule = CombatRule::BlockTax(amount);
        let rule = match self.combat_condition(rd)? {
            Some(test) => CombatRule::Conditional {
                test: Box::new(test),
                rule: Box::new(rule),
            },
            None => rule,
        };
        Some(AbilityDef::CombatRule {
            affected: self.affected("Creature")?,
            rule,
        })
    }

    pub(super) fn attack_with_haste(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let (affected, opponents_only) = match (rd.get("ValidCard"), rd.get("ValidTarget")) {
            (Some("Creature.EnchantedBy"), None) if self.enchant == Some("Creature") => {
                (Affected::Enchanted, false)
            }
            (None, Some("Opponent,Planeswalker.OppCtrl")) => (self.affected("Creature")?, true),
            _ => {
                self.block("static:unsupported attack as though with haste");
                return None;
            }
        };
        Some(AbilityDef::CombatRule {
            affected,
            rule: CombatRule::AttackAsThoughHaste { opponents_only },
        })
    }

    pub(super) fn activate_with_haste(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let other = match rd.get("ValidCard") {
            Some("Creature.YouCtrl" | "Creature.YouCtrl+inZoneBattlefield") => false,
            Some("Creature.Other+YouCtrl" | "Creature.Other+YouCtrl+inZoneBattlefield") => true,
            _ => {
                self.block("static:activation as though with haste on other objects");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::ActivateAsThoughHaste { other },
            only_if: None,
        })
    }

    pub(super) fn tap_power_bonus(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::CrewPower;
        let both = match rd.get("ValidSA") {
            Some("Activated.Crew+Vehicle") => false,
            Some(
                "Activated.Saddle+Mount,Activated.Crew+Vehicle"
                | "Activated.Crew+Vehicle,Activated.Saddle+Mount",
            ) => true,
            _ => {
                self.block("static:TapPowerValue scope");
                return None;
            }
        };
        let value = match rd.get("Value") {
            Some("Toughness") if both => CrewPower::CrewAndSaddleToughness,
            Some("Toughness") => CrewPower::Toughness,
            value => {
                let Some(n) = value.and_then(|s| s.parse::<u8>().ok()).filter(|n| *n > 0) else {
                    self.block("static:TapPowerValue needs toughness or a fixed bonus");
                    return None;
                };
                if both {
                    CrewPower::CrewAndSaddleBonus(n)
                } else {
                    CrewPower::Bonus(n)
                }
            }
        };
        Some(AbilityDef::CrewPower(value))
    }
}
