//! Permissions to cast with flash and changes to loyalty, equip and boast.

use super::super::{Rd, Tx};
use card_model::{AbilityDef, Condition, PlayerRule, Who};

impl<'a> Tx<'a> {
    pub(super) fn flash_targeting_permanent(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSA");
        if rd.get("Caster") != Some("You")
            || rd.get("ValidCard") != Some("Card.Self")
            || rd.get("EffectZone") != Some("All")
        {
            self.block("static:controlled target timing");
            return None;
        }
        Some(AbilityDef::FlashTargetingControlledPermanent)
    }

    pub(super) fn flash_targeting_commander(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSA");
        if rd.get("Caster") != Some("You")
            || rd.get("ValidCard") != Some("Card.Self")
            || rd.get("EffectZone") != Some("All")
        {
            self.block("static:commander target timing");
            return None;
        }
        Some(AbilityDef::FlashTargetingCommander)
    }

    pub(super) fn loyalty_surcharge(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSpell");
        if rd.get("ValidCard") != Some("Planeswalker.YouCtrl")
            || rd.get("Cost") != Some("AddCounter<1/LOYALTY>")
        {
            self.block(
                "static:loyalty increase requires one loyalty counter on your planeswalkers",
            );
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::RaiseLoyaltyCost,
            only_if: None,
        })
    }

    pub(super) fn loyalty_activations_this_turn(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let rule = match (rd.get("ValidCard"), rd.get("Twice"), rd.get("Additional")) {
            (Some("Planeswalker.YouCtrl"), Some("True"), None) => {
                PlayerRule::LoyaltyTwice { this: false }
            }
            (Some("Card.EffectSource"), Some("True"), None)
                if self.face.types.iter().any(|t| t == "Planeswalker") =>
            {
                PlayerRule::LoyaltyTwice { this: true }
            }
            (Some("Planeswalker.YouCtrl"), None, Some(value))
                if let Ok(n @ 1..) = value.parse::<u32>() =>
            {
                PlayerRule::AdditionalLoyalty(n)
            }
            _ => {
                self.block("Effect:loyalty activation amount or scope");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule,
            only_if: None,
        })
    }

    pub(super) fn loyalty_subtype_timing(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSA");
        let Some(kind) = rd
            .get("ValidCard")
            .and_then(|s| s.strip_prefix("Planeswalker."))
            .and_then(|s| s.strip_suffix("+YouCtrl"))
            .filter(|&s| self.known.subtypes.contains(s))
        else {
            self.block("static:loyalty timing needs a controlled planeswalker subtype");
            return None;
        };
        if rd.get("Caster") != Some("You") {
            self.block("static:loyalty timing for another player");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::LoyaltyInstantForSubtype(kind.into()),
            only_if: None,
        })
    }

    pub(super) fn keep_zero_loyalty(&mut self) -> Option<AbilityDef> {
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::KeepZeroLoyalty,
            only_if: None,
        })
    }

    pub(super) fn double_loyalty_activation(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let this = match rd.get("ValidCard") {
            Some("Planeswalker.YouCtrl") => false,
            Some("Card.Self") if self.face.types.iter().any(|t| t == "Planeswalker") => true,
            _ => {
                self.block("static:loyalty limit scope");
                return None;
            }
        };
        if rd.get("Twice") != Some("True") {
            self.block("static:loyalty limit amount");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::LoyaltyTwice { this },
            only_if: None,
        })
    }

    pub(super) fn loyalty_at_instant_speed(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSA");
        let only_if = match rd.get("ValidCard") {
            Some("Card.Self") => None,
            Some("Card.Self+ThisTurnEntered") => Some(card_model::entered_this_turn()),
            _ => {
                self.block("static:loyalty source");
                return None;
            }
        };
        if rd.get("Caster") != Some("You")
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
        {
            self.block("static:loyalty timing");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::LoyaltyInstant,
            only_if,
        })
    }

    pub(super) fn equip_permissions(&mut self, rd: &Rd<'a>, mode: &str) -> Option<AbilityDef> {
        rd.get("ValidSA");
        let (your_turn, only_if) = match rd.get("Condition") {
            None => (false, None),
            Some("PlayerTurn") => (true, None),
            Some("EnduringStory") => (false, Some(Condition::enduring_story())),
            _ => {
                self.block("static:equip timing condition");
                return None;
            }
        };
        let rule = match mode {
            "CastWithFlash" if rd.get("Caster") == Some("You") => {
                PlayerRule::EquipInstant { your_turn }
            }
            "AlternativeCost"
                if rd.get("ValidPlayer") == Some("You")
                    && rd.get("Cost") == Some("0")
                    && matches!(rd.get("SVarCompare"), Some("LT1" | "EQ0"))
                    && rd.get("CheckSVar").and_then(|n| self.svar(n))
                        == Some("Count$ThisTurnActivated_Activated.Equip+YouCtrl") =>
            {
                PlayerRule::FirstEquipZero { your_turn }
            }
            _ => {
                self.block("static:equip permission");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule,
            only_if,
        })
    }

    pub(super) fn boast_twice(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSA");
        if self.in_effect
            || self.granting != 0
            || !self.permanent()
            || rd.get("ValidCard") != Some("Creature.YouCtrl")
            || rd.get("ValidPlayer") != Some("You")
            || rd.get("MinLimit") != Some("2")
            || rd.get("PlayerTurn") != Some("You")
        {
            self.block("static:Boast limit");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::BoastTwice,
            only_if: None,
        })
    }
}
