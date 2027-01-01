//! Continuous effects and combat rules sharing an affected group and condition.

use super::super::{Hidden, Rd, Tx, hidden_ability, require_fields};
use super::ContinuousScope;
use card_model::{
    AbilityDef, ActivationZone, Affected, CombatRule, Condition, ContinuousEffect, Selector,
};

impl<'a> Tx<'a> {
    pub(super) fn continuous_rule(&mut self, rd: &Rd<'a>, animated: bool) -> Option<AbilityDef> {
        let rec = rd.rec;
        let scope = self.continuous_scope(rd, animated)?;
        let mut effects = self.continuous_modifiers(rd, animated, &scope)?;
        let mut rules = self.continuous_grants(rd, animated, &scope, &mut effects)?;
        let ContinuousScope {
            zones,
            affected,
            chosen_word,
            attached_grant,
            from_graveyard,
        } = scope;
        // D-1828. This is a count on the equipped creature
        // in the layer view, not a battlefield-wide condition.
        let multiple = self.equipment
            && !animated
            && !self.in_effect
            && self.granting == 0
            && zones.is_none()
            && affected == Some(Affected::Enchanted)
            && rules.is_empty()
            && matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(_)])
            && rd.rec.get("IsPresent") == Some("Equipment.AttachedTo Creature.EquippedBy");
        let mut only_if = if rec.get("Affected") == Some("Card.IsMonstrous")
            && rec.get("AffectedDefined") == Some("Self")
        {
            if affected != Some(Affected::This)
                || !matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(_)])
                || self.static_condition(rd)?.is_some()
            {
                self.block("static:unsupported monstrous condition");
                return None;
            }
            Some(Condition::SourceMonstrous)
        } else if multiple {
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("AffectedDefined", "Equipped"),
                    ("Affected", "Creature"),
                    ("AddKeyword", rec.get("AddKeyword")?),
                    ("IsPresent", rd.get("IsPresent")?),
                    ("PresentCompare", "GE2"),
                ],
            )?;
            rd.get("PresentCompare");
            None
        } else if rd.rec.get("Condition") == Some("MaxSpeed")
            && !self.in_effect
            && self.permanent()
            && affected == Some(Affected::This)
            && rules.is_empty()
            && matches!(effects.as_slice(), [ContinuousEffect::GrantAbilities(_)])
        {
            rd.get("Condition");
            Some(Condition::MaxSpeed(true))
        } else {
            self.static_condition(rd)?
        };
        if attached_grant {
            if rd.rec.get("Secondary") == Some("True") {
                rd.get("Secondary");
            }
            if only_if.is_some()
                || !rules.is_empty()
                || !matches!(effects.as_slice(),[ContinuousEffect::GrantAbilities(ids)] if ids.len()==1)
            {
                self.block("static:unsupported attached grant");
                return None;
            }
            only_if = Some(card_model::attached_to_creature());
        }
        if only_if == Some(Condition::YourTurn) && rd.rec.get("Phases") == Some("End of Turn") {
            rd.get("Phases");
            only_if = Some(Condition::YourEndStep);
        }
        if let Some(word) = chosen_word {
            if !matches!(rd.get("LockInText"), None | Some("True"))
                || only_if.is_some()
                || !rules.is_empty()
                || !matches!(effects.as_slice(),[ContinuousEffect::GrantAbilities(v)] if v.len()==1)
            {
                self.block("entry words:expected a single ability grant");
                return None;
            }
            only_if = Some(Condition::ChosenWord(word));
        }
        let affected = if multiple {
            Affected::Qualified {
                host: true,
                filter: Selector::default(),
                attachment: Some(card_model::AttachmentTest::MultipleEquipment),
            }
        } else {
            affected?
        };

        let mut affected =
            self.continuous_zones(rd, affected, zones, &effects, &rules, &only_if)?;
        // The rules are abilities of their own, about the same permanents.
        let mut out = Vec::new();
        if !effects.is_empty() {
            out.push(AbilityDef::Static {
                affected: affected.clone(),
                effects,
                only_if: only_if.clone(),
            });
        }
        // D-1379. CR 509.1c evaluates "must be blocked"
        // only on attacking creatures. Other effects above
        // (including first strike) keep the full qualifier.
        if !rules.is_empty()
            && rules
                .iter()
                .all(|r| matches!(r,Hidden::Combat(rule) if **rule==CombatRule::MustBeBlocked))
            && matches!(affected, Affected::Qualified { host: true, .. })
            && rd.rec.get("Affected") == Some("Creature.attacking")
        {
            affected = Affected::Enchanted;
        }
        if !rules.is_empty() && matches!(affected, Affected::Qualified { .. }) {
            self.block("static:a rule about one qualifying permanent");
            return None;
        }
        if !rules.is_empty()
            && let Some(test) = only_if
        {
            // CR 509.1a. A conditional grant of extra blocks
            // has the same source test as its keyword grant.
            if test == Condition::SourceMonstrous
                && let [Hidden::Combat(rule)] = rules.as_mut_slice()
                && matches!(**rule, CombatRule::AdditionalBlocks(_))
            {
                **rule = CombatRule::Conditional {
                    test: Box::new(test),
                    rule: rule.clone(),
                };
            } else {
                self.block("static:a rule under a condition");
                return None;
            }
        }
        for rule in rules {
            match hidden_ability(rule, &affected) {
                Some(a) => out.push(a),
                None => {
                    self.block("rule:about several kinds of object");
                    return None;
                }
            }
        }
        // A static ability of a card in a graveyard: about permanents only (its own
        // card isn't one), one ability.
        if from_graveyard {
            let about_permanents = matches!(affected, Affected::All(_));
            if out.len() != 1 || !about_permanents {
                self.block("static:from the graveyard about the card itself");
                return None;
            }
            let a = out.remove(0);
            return Some(AbilityDef::FromZone {
                zone: ActivationZone::Graveyard,
                ability: Box::new(a),
            });
        }
        let first = out.remove(0);
        self.additional.extend(out);
        Some(first)
    }
}
