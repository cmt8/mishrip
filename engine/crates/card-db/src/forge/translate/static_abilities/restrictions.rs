//! Restrictions on casting spells or activating abilities.

use super::super::{Rd, Tx};
use card_model::{AbilityDef, Cmp, PlayerRule, Who};

impl<'a> Tx<'a> {
    pub(super) fn ignore_hexproof_rule(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::HexproofException::*;
        let anyone = match rd.get("Activator") {
            None => true,
            Some("You") => false,
            _ => {
                self.block("static:IgnoreHexproof activator");
                return None;
            }
        };
        let scope = match rd.get("ValidEntity") {
            Some("Creature.OppCtrl") => Creatures,
            Some("Opponent,Creature.OppCtrl") => PlayersAndCreatures,
            Some("Permanent.OppCtrl,Opponent") => PlayersAndPermanents,
            _ => {
                self.block("static:IgnoreHexproof scope");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who: Who::Opponent,
            rule: PlayerRule::IgnoreHexproof { scope, anyone },
            only_if: None,
        })
    }

    pub(super) fn chosen_name_prohibition(
        &mut self,
        rd: &Rd<'a>,
        mode: &str,
    ) -> Option<AbilityDef> {
        rd.get("ValidCard");
        let action = match (mode, rd.get("ValidSA")) {
            ("CantBeCast", None) => card_model::NamedAction::Cast,
            ("CantBeActivated", None | Some("Activated")) => {
                card_model::NamedAction::Activate { except_mana: false }
            }
            ("CantBeActivated", Some("Activated.!ManaAbility")) => {
                card_model::NamedAction::Activate { except_mana: true }
            }
            _ => {
                self.block("static:named prohibition:unsupported actions");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who: Who::Any,
            only_if: None,
            rule: PlayerRule::ChosenNameBan { action, name: None },
        })
    }

    pub(super) fn own_turn_actions(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        self.rule_works_here(rd, mode)?;
        rd.get("ValidCard");
        let cast = mode == "CantBeCast";
        let player = rd.get(if cast { "Caster" } else { "Activator" });
        Some(AbilityDef::PlayerRule {
            who: if player == Some("You.!Active") {
                Who::You
            } else {
                Who::Any
            },
            only_if: None,
            rule: if cast {
                PlayerRule::CastOnlyDuringOwnTurn
            } else {
                PlayerRule::ActivateOnlyDuringOwnTurn
            },
        })
    }

    pub(super) fn require_life_loss_to_cast(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        rd.get("EffectZone");
        rd.get("SVarCompare");
        rd.get("CheckSVar");
        Some(AbilityDef::CastIf(
            card_model::PlayerComparison::LostLifeThisTurn {
                opponent: true,
                at_least: 1,
            },
        ))
    }

    pub(super) fn prohibit_early_turns(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidCard");
        rd.get("EffectZone");
        rd.get("Caster");
        rd.get("CheckSVar");
        let Some((Cmp::AtMost, n @ 1..)) =
            rd.get("SVarCompare").and_then(|bound| self.compare(bound))
        else {
            self.block("static:CantBeCast invalid first turns");
            return None;
        };
        Some(AbilityDef::CantCastIf(
            card_model::PlayerComparison::YourFirstTurns(n),
        ))
    }

    pub(super) fn prohibit_after_attack(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Caster");
        if rd.get("ValidCard") != Some("Card") {
            self.block("static:filtered cast restriction after attacking");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::Opponent,
            rule: PlayerRule::CantCastAfterAttacking,
            only_if: None,
        })
    }
}
