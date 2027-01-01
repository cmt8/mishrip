//! Blocking limits, attack destinations, combat assignment and restrictions
//! on the next untap step.

use super::{Rd, SourceCheck, TrigCtx, Tx, shape};
use card_model::{
    AbilityDef, Affected, Amount, CardType, Cmp, CombatRule, Condition, Selector, Taxed, Trigger,
    Who,
};

impl<'a> Tx<'a> {
    // CR 701.43d, 607.2h. A watcher (Mode$ Exerted) is separate
    // from an ability linked to this payment (Trigger$).
    pub(super) fn exert_cost(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if self.in_effect
            || self.granting != 0
            || !self.face.types.iter().any(|t| t == "Creature")
            || rd.get("ValidCard") != Some("Card.Self")
            || rd.get("Cost") != Some("Exert<1/CARDNAME>")
        {
            self.block("static:OptionalAttackCost cost or subject");
            return None;
        }
        let first_only = match rd.get("IsPresent") {
            None => false,
            Some("Creature.Self+notExertedThisTurn") => true,
            _ => {
                self.block("static:OptionalAttackCost condition");
                return None;
            }
        };
        let trigger = if let Some(exec) = rd.get("Trigger") {
            let when = Trigger::ExertedByThisCost;
            let ctx = TrigCtx::of(&when);
            Some(self.linked_trigger(exec, when, ctx)?)
        } else {
            None
        };
        Some(AbilityDef::Exert {
            first_only,
            trigger,
        })
    }

    pub(super) fn blocker_limit(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::BlockerLimit;
        let Some(valid) = rd.get("ValidCard") else {
            self.block("static:MinMaxBlocker-who");
            return None;
        };
        if self.in_effect && matches!(valid, "Card.Self" | "Creature.Self") {
            self.block("static:MinMaxBlocker effect itself");
            return None;
        }
        // The host must be a creature to attack. A narrower
        // enchant restriction (such as control) remains in force.
        let affected = if valid == "Creature.EnchantedBy"
            && self.enchant.is_some_and(|filter| {
                filter
                    .split(',')
                    .all(|branch| branch.split('.').next() == Some("Creature"))
            }) {
            Affected::Enchanted
        } else {
            self.affected(valid)?
        };
        let limit = match (rd.get("Min"), rd.get("Max")) {
            (Some("All"), None) if affected == Affected::This => BlockerLimit::All,
            (Some(low), None)
                if let Ok(n) = low.parse::<u32>()
                    && n >= 2 =>
            {
                BlockerLimit::AtLeast(n)
            }
            (None, Some(high))
                if let Ok(n) = high.parse::<u32>()
                    && n >= 1 =>
            {
                BlockerLimit::AtMost(n)
            }
            _ => {
                self.block("static:MinMaxBlocker bounds");
                return None;
            }
        };
        let rule = CombatRule::BlockerLimit(limit);
        Some(AbilityDef::CombatRule {
            affected,
            rule: match self.combat_condition(rd)? {
                Some(test) => CombatRule::Conditional {
                    test: Box::new(test),
                    rule: Box::new(rule),
                },
                None => rule,
            },
        })
    }

    pub(super) fn combat_assignment(&mut self, rd: &Rd<'a>, none: bool) -> Option<AbilityDef> {
        use card_model::CombatAssignment as How;
        let Some(valid) = rd.get("ValidCard") else {
            self.block("static:combat assignment without a subject");
            return None;
        };
        if !matches!(rd.get("Secondary"), None | Some("True" | "False"))
            || self.in_effect && matches!(valid, "Card.Self" | "Creature.Self")
        {
            self.block("static:combat assignment qualifier");
            return None;
        }
        // Check the comparison at assignment, alongside other live
        // characteristics. It also works on an attachment's host.
        let (valid, how) = match (none, valid) {
            (true, v) => (v, How::NoDamage),
            (_, "Creature.powerLTtoughness+YouCtrl" | "Creature.YouCtrl+powerLTtoughness") => {
                ("Creature.YouCtrl", How::ToughnessIfGreater)
            }
            (_, "Creature.EquippedBy+powerLTtoughness") => {
                ("Creature.EquippedBy", How::ToughnessIfGreater)
            }
            (_, "Creature.EnchantedBy+withVigilance") => {
                ("Creature.EnchantedBy", How::ToughnessIfVigilant)
            }
            (_, v) => (v, How::Toughness),
        };
        let rule = CombatRule::Assignment(how);
        let rule = if !none && !self.in_effect && rd.rec.get("Condition") == Some("PlayerTurn") {
            rd.get("Condition");
            CombatRule::Conditional {
                test: Box::new(Condition::YourTurn),
                rule: Box::new(rule),
            }
        } else {
            rule
        };
        Some(AbilityDef::CombatRule {
            affected: self.affected(valid)?,
            rule,
        })
    }

    pub(super) fn can_attack_defender(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let Some(valid) = rd.get("ValidCard") else {
            self.block("static:CanAttackDefender-who");
            return None;
        };
        let (affected, test) = match valid {
            // The attacker must already have defender for this rule
            // to matter, even without an explicit keyword check.
            "Card.EquippedBy+withDefender" if self.equipment => (Affected::Enchanted, None),
            "Card.EnchantedBy" if self.enchant.is_some() => (Affected::Enchanted, None),
            "Card.Self+IsMonstrous"
                if !self.in_effect && self.granting == 0 && self.permanent() =>
            {
                (Affected::This, Some(Condition::SourceMonstrous))
            }
            _ if !self.in_effect && valid.starts_with("Card.Self+") => {
                let properties: Option<Vec<_>> = valid
                    .split(',')
                    .map(|s| {
                        s.strip_prefix("Card.Self+")
                            .filter(|p| !p.is_empty())
                            .map(|p| format!("Card.{p}"))
                    })
                    .collect();
                let Some(properties) = properties else {
                    self.block("static:CanAttackDefender mixed self filters");
                    return None;
                };
                let what = self.permanent_selector(&properties.join(","))?;
                if what == Selector::default() || what.other || what.noted.is_some() {
                    self.block("static:CanAttackDefender unsupported self filter");
                    return None;
                }
                (
                    Affected::This,
                    Some(Condition::SourceMatches {
                        what,
                        or_control: None,
                    }),
                )
            }
            _ => (self.affected(valid)?, None),
        };
        let condition = match (test, self.combat_condition(rd)?) {
            (Some(_), Some(_)) => {
                self.block("static:CanAttackDefender multiple conditions");
                return None;
            }
            (a, b) => a.or(b),
        };
        let rule = match rd.get("ValidAttacked") {
            None => CombatRule::CanAttackWithDefender,
            Some("Player.attackedYouTheirLastTurn")
                if valid == "Card.Self" && !self.in_effect && condition.is_none() =>
            {
                CombatRule::CanAttackLastAttackersWithDefender
            }
            Some(other) => {
                self.block(format!(
                    "static:CanAttackDefender.ValidAttacked {}",
                    shape(other)
                ));
                return None;
            }
        };
        Some(AbilityDef::CombatRule {
            affected,
            rule: match condition {
                Some(test) => CombatRule::Conditional {
                    test: Box::new(test),
                    rule: Box::new(rule),
                },
                None => rule,
            },
        })
    }

    pub(super) fn power_is_source(&mut self, variable: &str) -> bool {
        !self.in_effect && self.granting == 0 && self.svar(variable) == Some("Count$CardPower")
    }

    // "This creature can't block unless you control more [things]
    // than attacking player." Only this exact comparison.
    pub(super) fn block_against_active(&mut self, rd: &Rd<'a>) -> Option<CombatRule> {
        if self.in_effect || rd.rec.get("Condition") != Some("NotPlayerTurn") {
            return None;
        }
        let left = rd.rec.get("CheckSVar")?;
        let right = rd.rec.get("SVarCompare")?.strip_prefix("GE")?;
        let kind = match (self.svar(left)?, self.svar(right)?) {
            ("Count$Valid Creature.ActivePlayerCtrl", "Count$Valid Creature.YouCtrl") => {
                CardType::Creature
            }
            ("Count$Valid Land.ActivePlayerCtrl", "Count$Valid Land.YouCtrl") => CardType::Land,
            _ => return None,
        };
        rd.get("Condition");
        rd.get("CheckSVar");
        rd.get("SVarCompare");
        Some(CombatRule::CantBlockUnlessYouControlMore(kind))
    }

    /// CR 508.5, 509.1b. The defending player can differ between
    /// attackers. Bind that controller only at the proposed block.
    pub(super) fn defender_controls(
        &mut self,
        rd: &Rd<'a>,
        filter: &str,
        by: Option<Selector>,
    ) -> Option<CombatRule> {
        let Some((kind, props)) = filter.split_once('.') else {
            self.block("static:DefenderCtrl property");
            return None;
        };
        let other: Vec<_> = props.split('+').filter(|p| *p != "DefenderCtrl").collect();
        let (cmp, at_least) = self.compare(rd.get("PresentCompare").unwrap_or("GE1"))?;
        if cmp != Cmp::AtLeast
            || filter.contains(',')
            || other.len() + 1 != props.split('+').count()
        {
            self.block("static:DefenderCtrl comparison");
            return None;
        }
        rd.get("IsPresent");
        let text = if other.is_empty() {
            kind.to_string()
        } else {
            format!("{kind}.{}", other.join("+"))
        };
        let what = self.selector(&text)?;
        if !what.simple_branch() || what.controller != Who::Any || what.other {
            self.block("static:DefenderCtrl scoped selector");
            return None;
        }
        Some(CombatRule::CantBeBlockedIfDefenderControls {
            by,
            what: Box::new(what),
            at_least,
        })
    }

    /// CR 508.1b. Target here denotes the proposed destination,
    /// not a spell or ability target.
    pub(super) fn attack_destination(&mut self, rd: &Rd<'a>, mode: &str) -> Option<Taxed> {
        match rd.get("Target") {
            None => Some(Taxed::Anyone),
            Some("You") => Some(Taxed::You),
            Some("You,Planeswalker.YouCtrl") => Some(Taxed::YouOrYourPlaneswalkers),
            Some("Planeswalker.YouCtrl") => Some(Taxed::YourPlaneswalkers),
            Some(other) => {
                self.block(format!("static:{mode} target {}", shape(other)));
                None
            }
        }
    }

    pub(super) fn defender_test(&mut self, text: &str) -> Option<card_model::DefenderTest> {
        use card_model::DefenderTest;
        match text {
            "IsPoisoned" => return Some(DefenderTest::Poisoned),
            "isMonarch" => return Some(DefenderTest::Monarch),
            "hasFewerCreaturesInPlayThanYou" => {
                return Some(DefenderTest::FewerThanYou(CardType::Creature));
            }
            "hasFewerLandsInPlayThanYou" => {
                return Some(DefenderTest::FewerThanYou(CardType::Land));
            }
            _ => {}
        }
        if let Some(text) = text.strip_prefix("HasCardsInGraveyard_Card_GE")
            && let Ok(n) = text.parse::<u32>()
        {
            return Some(DefenderTest::GraveyardAtLeast(n));
        }
        let (present, test) = text
            .strip_prefix('!')
            .map_or((true, text), |test| (false, test));
        if let Some(filter) = test.strip_prefix("controls")
            && !filter.is_empty()
        {
            let what = self.permanent_selector(filter)?;
            let local = |s: &Selector| s.simple_branch() && s.controller == Who::Any && !s.other;
            if local(&what)
                || (!what.one_of.is_empty()
                    && what.controller == Who::Any
                    && what.one_of.iter().all(local))
            {
                return Some(DefenderTest::Controls {
                    what: Box::new(what),
                    present,
                });
            }
        }
        self.block(format!("static:CantAttack UnlessDefender {}", shape(text)));
        None
    }

    /// D-179. In this Forge event "You" is the controller of the
    /// permanent that would untap, not the controller of the Aura.
    /// Without this step test even an unrelated untap would be barred.
    pub(super) fn untap_restriction(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::UntapSubject;
        if self.in_effect
            || self.granting != 0
            || !self.permanent()
            || !matches!(rd.get("ActiveZones"), None | Some("Battlefield"))
            || rd.get("Layer") != Some("CantHappen")
            || rd.get("ValidStepTurnToController") != Some("You")
            || !matches!(rd.get("Secondary"), None | Some("True"))
        {
            self.block("repl:Untap outside a controller's untap step");
            return None;
        }
        let what = match rd.get("ValidCard") {
            Some("Card.Self") => UntapSubject::This,
            Some("Card.Self+attackedLastTurn") => {
                UntapSubject::AttackedLastTurn(card_model::PriorAttacker::This)
            }
            Some("Creature.attackedLastTurn") => {
                UntapSubject::AttackedLastTurn(card_model::PriorAttacker::Creature)
            }
            Some(
                "Creature.AttachedBy+attackedLastTurn" | "Creature.EnchantedBy+attackedLastTurn",
            ) if self.enchant == Some("Creature") => {
                UntapSubject::AttackedLastTurn(card_model::PriorAttacker::Enchanted)
            }
            Some("Creature.EquippedBy" | "Card.EquippedBy" | "Creature.AttachedBy")
                if self.equipment =>
            {
                UntapSubject::Equipped
            }
            Some("Creature.EnchantedBy+ControlledBy EnchantedController.!isMonarch")
                if self.enchant == Some("Creature") =>
            {
                UntapSubject::Enchanted {
                    unless_monarch: true,
                }
            }
            Some(text)
                if let Some((kind, "EnchantedBy" | "AttachedBy")) = text.split_once('.')
                    && let Some(enchant) = self.enchant
                    && (matches!(kind, "Card" | "Permanent")
                        || kind == "Creature"
                            && enchant
                                .split(',')
                                .all(|f| f.split('.').next() == Some("Creature"))) =>
            {
                UntapSubject::Enchanted {
                    unless_monarch: false,
                }
            }
            Some(text) => UntapSubject::Matching(Box::new(self.permanent_selector(text)?)),
            None => {
                self.block("repl:Untap missing affected permanent");
                return None;
            }
        };
        let only_if = match (
            rd.get("EnduringStory"),
            self.live_condition(rd, SourceCheck::Static)?,
        ) {
            (None, test) => test,
            (Some("True"), None) => Some(Condition::enduring_story()),
            (Some("False"), None) => Some(Condition::Compare {
                amount: Amount::EnduringStory,
                cmp: Cmp::Exactly,
                n: 0,
            }),
            _ => {
                self.block("repl:Untap enduring story test");
                return None;
            }
        }
        .map(Box::new);
        Some(AbilityDef::DoesntUntap { what, only_if })
    }
}
