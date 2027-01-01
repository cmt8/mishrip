//! Players, counters, marked damage and life totals.

use super::super::{Rd, Tx, player_counter_kind};
use card_model::{AbilityDef, PlayerRule, Who};

impl<'a> Tx<'a> {
    pub(super) fn additional_surveil(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        self.rule_works_here(rd, mode)?;
        let (Some("You"), Some("True"), Some(n @ 1..)) = (
            rd.get("ValidPlayer"),
            rd.get("Optional"),
            rd.get("Num").and_then(|n| n.parse::<u32>().ok()),
        ) else {
            self.block("static:SurveilNum needs a fixed optional increase for you");
            return None;
        };
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: PlayerRule::AdditionalSurveil(n),
        })
    }

    pub(super) fn player_draw_limit(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        let max = rd.get("DrawLimit").unwrap_or("0");
        let Ok(max) = max.parse::<u32>() else {
            self.block("static:CantDraw needs a fixed limit");
            return None;
        };
        self.rule_works_here(rd, mode)?;
        Some(AbilityDef::PlayerRule {
            who: self.rule_players(rd, "ValidPlayer")?,
            only_if: self.static_condition(rd)?,
            rule: PlayerRule::DrawLimit(max),
        })
    }

    pub(super) fn permanent_counter_limit(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let ability = self.permanent_counter_prohibition(rd);
        if ability.is_none() {
            self.block("static:CantPutCounter unsupported permanent scope");
        }
        ability
    }

    pub(super) fn player_counter_limit(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        self.rule_works_here(rd, mode)?;
        let who = self.rule_players(rd, "ValidPlayer")?;
        let kind = match rd.get("CounterType") {
            None => None,
            name => Some(player_counter_kind(name).or_else(|| {
                self.block("static:CantPutCounter needs a player counter kind");
                None
            })?),
        };
        Some(AbilityDef::PlayerRule {
            who,
            only_if: None,
            rule: PlayerRule::CantGetCounters(kind),
        })
    }

    pub(super) fn keep_damage_marked(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let creatures = match rd.get("ValidCard") {
            Some("Card.Self") if self.face.types.iter().any(|t| t == "Creature") => None,
            Some("Creature") => Some(Who::Any),
            Some("Creature.YouCtrl") => Some(Who::You),
            Some("Creature.OppCtrl") => Some(Who::Opponent),
            _ => {
                self.block("static:NoCleanupDamage scope");
                return None;
            }
        };
        Some(AbilityDef::KeepMarkedDamage { creatures })
    }

    pub(super) fn prohibit_damage_prevention(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::Unpreventable;
        let scope = match (rd.get("IsCombat"), rd.get("ValidSource")) {
            (None, None) => Unpreventable::All,
            (Some("True"), None) => Unpreventable::Combat,
            (Some("True"), Some("Creature.YouCtrl")) => Unpreventable::YourCreaturesCombat,
            (None, Some("Card.Self")) => Unpreventable::ByThis,
            _ => {
                self.block("static:CantPreventDamage scope");
                return None;
            }
        };
        Some(AbilityDef::CantPreventDamage(scope))
    }

    pub(super) fn nonpositive_infect(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if rd.get("ValidTarget") == Some("You")
            && rd.get("SVarCompare") == Some("LE0")
            && rd.get("CheckSVar").and_then(|key| self.svar(key)) == Some("Count$YourLifeTotal")
        {
            Some(AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::InfectDamageAtNonpositiveLife,
                only_if: None,
            })
        } else {
            self.block("static:InfectDamage target or condition");
            None
        }
    }
}
