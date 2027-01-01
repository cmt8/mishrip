//! Restrictions on sacrifices, attachment, regeneration and duplicating names.

use super::super::{Rd, Tx, card_type};
use card_model::{AbilityDef, CardType, CounterKind, PlayerRule, Selector, Who};

impl<'a> Tx<'a> {
    pub(super) fn forbid_triggered_moves(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        rd.get("ValidCause");
        let on = self.permanent_selector(rd.get("ValidCard")?)?;
        if on.controller != Who::You
            || rd.get("ForCost") != Some("False")
            || !matches!(rd.get("Secondary"), None | Some("True" | "False"))
            || !matches!(rd.get("ActiveZones"), None | Some("Battlefield"))
        {
            self.block("static:unsupported triggered move prohibition");
            return None;
        }
        Some(AbilityDef::CantMoveFromTrigger {
            on: Box::new(on),
            exile: mode == "CantExile",
        })
    }

    pub(super) fn forbid_action_cost(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        rd.get("ForCost");
        if !matches!(rd.get("ActiveZones"), None | Some("Battlefield"))
            || !matches!(rd.get("Secondary"), None | Some("True" | "False"))
        {
            self.block("static:action payment restriction outside battlefield");
            return None;
        }
        let rule = match (
            mode,
            rd.get("ValidPlayer"),
            rd.get("ValidCard"),
            rd.get("ValidCause"),
        ) {
            (
                "CantPayLife",
                Some("Player"),
                None,
                Some(cause @ ("Spell,Activated" | "Spell,Activated.!ManaAbility")),
            ) => PlayerRule::CantPayLifeForActions {
                mana_abilities: cause == "Spell,Activated",
            },
            (
                "CantSacrifice",
                None,
                Some(what @ ("Creature" | "Permanent.nonLand")),
                Some("Spell,Activated"),
            ) => PlayerRule::CantSacrificeForActions {
                nonland: what == "Permanent.nonLand",
            },
            _ => {
                self.block("static:unsupported casting or activation cost restriction");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who: Who::Any,
            rule,
            only_if: None,
        })
    }

    pub(super) fn forbid_forced_sacrifice(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCause");
        if rd.get("ValidCard") != Some("Card.YouCtrl")
            || rd.get("ForCost") != Some("False")
            || !matches!(rd.get("ActiveZones"), None | Some("Battlefield"))
            || !matches!(rd.get("Secondary"), None | Some("True" | "False"))
        {
            self.block(
                "static:opposing sacrifices need controlled permanents and a resolving effect",
            );
            return None;
        }
        Some(AbilityDef::OpponentsCantCauseSacrifice)
    }

    pub(super) fn equip_minimum_power(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        self.rule_works_here(rd, "CantAttach")?;
        let minimum = rd
            .get("Target")
            .and_then(|t| t.strip_prefix("Creature.powerLT"))
            .and_then(super::super::positive_keyword_number);
        let Some(minimum) = minimum.filter(|n| {
            rd.get("ValidCard") == Some("Card.Self")
                && self.oracle_says(&format!(
                    "can be attached only to a creature with power {n} or greater"
                ))
        }) else {
            self.block("static:CantAttach needs a minimum power on this Equipment");
            return None;
        };
        Some(AbilityDef::EquipMinimumPower(minimum))
    }

    pub(super) fn forbid_equipped_sacrifice(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if !matches!(rd.get("Secondary"), None | Some("True" | "False")) {
            self.block("static:CantSacrifice invalid Secondary");
            return None;
        }
        let equipped = match rd.get("ValidCard") {
            Some("Card.Self") => false,
            Some("Creature.EquippedBy") if self.granting == 0 && self.equipment => true,
            _ => {
                self.block("static:CantSacrifice needs its source or equipped creature");
                return None;
            }
        };
        if !matches!(rd.get("ActiveZones"), None | Some("Battlefield")) {
            self.block("static:CantSacrifice outside battlefield");
            return None;
        }
        Some(AbilityDef::CantSacrifice { equipped })
    }

    pub(super) fn ignore_controlled_legends(&mut self) -> Option<AbilityDef> {
        Some(AbilityDef::IgnoreLegendRule(Box::new(Selector {
            controller: Who::You,
            ..Selector::default()
        })))
    }

    pub(super) fn protect_enchanted_target(&mut self) -> Option<AbilityDef> {
        Some(AbilityDef::OpponentsCantTargetEnchanted)
    }

    pub(super) fn ignore_legend_filter(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let filter = self.permanent_selector(rd.get("ValidCard").unwrap_or("Permanent"))?;
        Some(AbilityDef::IgnoreLegendRule(Box::new(filter)))
    }

    pub(super) fn prohibit_regeneration(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let affected = rd.get("ValidCard").and_then(|f| self.affected(f));
        let affected = affected.or_else(|| {
            self.block("static:CantRegenerate-who");
            None
        })?;
        Some(AbilityDef::CantBeRegenerated(affected))
    }

    /// CR 122.6. These are battlefield restrictions. Off-zone
    /// counters and mixed controller qualifications need separate rules.
    pub(super) fn permanent_counter_prohibition(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if !matches!(rd.get("AffectedZone"), None | Some("Battlefield"))
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
        {
            return None;
        }
        let kind = match rd.get("CounterType") {
            None => None,
            Some("M1M1") => Some(CounterKind::MinusOne),
            Some("P1P1") => Some(CounterKind::PlusOne),
            _ => return None,
        };
        let valid = rd.get("ValidCard")?;
        let on = match valid {
            "Card.Self+inZoneBattlefield" | "Card.Self" => None,
            _ => {
                let mut controller = None;
                let mut types = Vec::new();
                for term in valid.split(',') {
                    let (base, who) = match term.split_once('.') {
                        None => (term, Who::Any),
                        Some((base, "inZoneBattlefield")) => (base, Who::Any),
                        Some((base, "YouCtrl")) => (base, Who::You),
                        Some((base, "OppCtrl")) => (base, Who::Opponent),
                        _ => return None,
                    };
                    if *controller.get_or_insert(who) != who {
                        return None;
                    }
                    let kind = card_type(base)?;
                    if !matches!(
                        kind,
                        CardType::Artifact
                            | CardType::Creature
                            | CardType::Enchantment
                            | CardType::Land
                            | CardType::Planeswalker
                            | CardType::Battle
                    ) || types.contains(&kind)
                    {
                        return None;
                    }
                    types.push(kind);
                }
                Some(Selector {
                    types,
                    controller: controller?,
                    ..Default::default()
                })
            }
        };
        Some(AbilityDef::CantPutCounters { on, kind })
    }
}
