//! Mana conversion, spending and retained mana.

use super::super::{Rd, Tx, color};
use card_model::{AbilityDef, PlayerRule, Who};

impl<'a> Tx<'a> {
    pub(super) fn activation_mana_conversion(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let who = match rd.get("ValidPlayer") {
            None => Who::Any,
            Some("You") => Who::You,
            _ => {
                self.block("static:ManaConvert player");
                return None;
            }
        };
        if who == Who::You
            && rd.rec.get("ValidCard") == Some("Card.Self")
            && rd.rec.get("ValidSA") == Some("Activated")
        {
            use card_model::ActivationMana;
            rd.get("ValidCard");
            rd.get("ValidSA");
            let method = match rd.get("ManaConversion") {
                Some("AnyType->AnyColor") => ActivationMana::AnyColor,
                Some("AnyType->AnyType") => ActivationMana::AnyType,
                Some(text) if let Some(c) = text.strip_suffix("->AnyColor").and_then(color) => {
                    ActivationMana::FromColor(c)
                }
                _ => {
                    self.block("static:ManaConvert activation conversion");
                    return None;
                }
            };
            return Some(AbilityDef::PlayerRule {
                who,
                rule: PlayerRule::SourceActivationMana(method),
                only_if: None,
            });
        }
        let any_type = match rd.get("ManaConversion") {
            Some("AnyType->AnyColor") => false,
            Some("AnyType->AnyType") => true,
            _ => {
                self.block("static:ManaConvert conversion");
                return None;
            }
        };
        let rule = match (rd.get("ValidCard"), rd.get("ValidSA")) {
            (None, None) => PlayerRule::SpendManaAs {
                any_type,
                creature_spells: false,
            },
            (Some("Planeswalker.YouCtrl"), Some("Spell")) if who == Who::You && !any_type => {
                PlayerRule::PlaneswalkerSpellMana
            }
            (Some("Creature.YouCtrl"), Some("Spell")) if who == Who::You => {
                PlayerRule::SpendManaAs {
                    any_type,
                    creature_spells: true,
                }
            }
            (Some("Creature.YouCtrl+inZoneBattlefield"), Some("Activated"))
                if who == Who::You && !any_type =>
            {
                PlayerRule::CreatureActivationMana
            }
            _ => {
                self.block("static:ManaConvert scope");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who,
            rule,
            only_if: None,
        })
    }

    pub(super) fn keep_unspent_rule(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let (who, mana) = match (rd.get("ValidPlayer"), rd.get("ManaType")) {
            (None, None) => (Who::Any, None),
            (Some("You"), Some(kind)) if color(kind).is_some() => (Who::You, color(kind)),
            _ => {
                self.block("static:UnspentMana scope");
                return None;
            }
        };
        Some(AbilityDef::PlayerRule {
            who,
            rule: PlayerRule::KeepUnspent(mana),
            only_if: None,
        })
    }
}
