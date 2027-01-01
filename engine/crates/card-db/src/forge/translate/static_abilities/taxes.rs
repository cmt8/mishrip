//! Additional costs, minimum costs and taxes.

use super::super::{Rd, Tx, card_type, spell_blight_x};
use card_model::{AbilityDef, CardType, Cost, ManaCost};

impl<'a> Tx<'a> {
    pub(super) fn spell_minimum(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let n = rd
            .get("Amount")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&n| n != 0);
        if rd.get("Type") != Some("Spell")
            || rd.get("ValidCard") != Some("Card")
            || rd.get("RaiseTo") != Some("True")
            || rd.get("IsPresent") != Some("Card.Self+untapped")
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || n.is_none()
        {
            self.block("static:SetCost expected a positive minimum for all spells while untapped");
            return None;
        }
        n.map(AbilityDef::UntappedSpellMinimum)
    }

    pub(super) fn prior_spell_tax(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Relative");
        if rd.get("Activator") != Some("Player")
            || rd.get("Type") != Some("Spell")
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || rd.get("Amount").and_then(|v| self.svar(v))
                != Some("Count$ThisTurnCast_Card.YouCtrl")
        {
            self.block("static:relative cost increase expected this caster's prior spells");
            return None;
        }
        Some(AbilityDef::PriorSpellTax)
    }

    pub(super) fn taxed_spells(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::{TaxCaster as C, TaxSpells as S};
        let Some(amount @ 1..) = rd.get("Amount").and_then(|s| s.parse::<u32>().ok()) else {
            self.block("static:RaiseCost expected positive fixed amount");
            return None;
        };
        if !matches!(
            (rd.get("Type"), rd.get("ValidSpell")),
            (Some("Spell"), None) | (None, Some("Spell"))
        ) || !matches!(
            (self.in_effect, rd.get("EffectZone")),
            (_, None) | (false, Some("Battlefield")) | (true, Some("Command"))
        ) {
            self.block("static:RaiseCost spell scope");
            return None;
        }
        let caster = match (rd.get("Activator"), rd.get("Condition")) {
            (None | Some("Player"), None) => C::Anyone,
            (Some("You"), None) => C::You,
            (Some("Opponent" | "Player.Opponent"), None) => C::Opponent,
            (Some("Player.!Active"), None) => C::OutsideOwnTurn,
            (Some("Opponent" | "Player.Opponent"), Some("PlayerTurn")) => C::OpponentOnYourTurn,
            _ => {
                self.block("static:RaiseCost caster or turn");
                return None;
            }
        };
        let spells = match rd.get("ValidCard") {
            None | Some("Card") => S::Any,
            Some("Card.NamedCard") if !self.in_effect && self.granting == 0 => S::ChosenName,
            Some("Card.nonCreature") => S::Noncreature,
            Some(s)
                if let Some(kind) = s.strip_prefix("Card.non").and_then(card_type)
                    && CardType::SPELL_TYPES.contains(&kind) =>
            {
                S::WithoutType(kind)
            }
            Some(s)
                if let Some(n @ 1..) = s
                    .strip_prefix("Card.nonCreature+cmcGE")
                    .and_then(|n| n.parse::<u32>().ok()) =>
            {
                S::NoncreatureAtLeast(n)
            }
            Some(
                "Card.wasCastFromGraveyard,Card.wasCastFromExile"
                | "Card.wasCastFromExile,Card.wasCastFromGraveyard",
            ) => S::GraveyardOrExile,
            Some(valid) => {
                let mut types = Vec::new();
                for s in valid.split(',') {
                    if let Some(kind) = card_type(s)
                        && kind != CardType::Land
                        && !types.contains(&kind)
                    {
                        types.push(kind);
                    } else {
                        self.block("static:RaiseCost spell filter");
                        return None;
                    }
                }
                S::Types(types)
            }
        };
        Some(AbilityDef::SpellTax {
            caster,
            spells,
            amount,
        })
    }

    pub(super) fn variable_additional_cost(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        for field in ["ValidCard", "Activator", "Type", "Cost", "EffectZone"] {
            rd.get(field);
        }
        let cost = if spell_blight_x(self.face) {
            Cost {
                choice_x: Some(Box::new(card_model::ActivationChoice::BlightUpToToughness)),
                ..Cost::default()
            }
        } else {
            Cost {
                mana: Some(ManaCost {
                    symbols: vec![card_model::ManaSymbol::X],
                }),
                waterbend: true,
                ..Cost::default()
            }
        };
        Some(AbilityDef::AdditionalCost(cost))
    }

    pub(super) fn sacrifice_half_for_spell(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let cost = rd.get("Cost")?;
        let (name, label) = cost
            .strip_prefix("Sac<X/")?
            .strip_suffix('>')?
            .split_once('/')?;
        if rd.get("Type") != Some("Spell")
            || rd.get("Activator") != Some("You")
            || rd.get("ValidCard") != Some("Card.Self")
            || rd.get("EffectZone") != Some("All")
            || self.has_x_cost
            || self.svar("X")? != format!("Count$Valid {name}.YouCtrl/HalfUp")
            || label != format!("{}(s)", name.to_ascii_lowercase())
        {
            self.block("static:unsupported variable sacrifice price");
            return None;
        }
        Some(AbilityDef::SacrificeHalfOnCast(card_type(name)?))
    }

    pub(super) fn behold_additional_cost(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if rd.get("Type") != Some("Spell")
            || rd.get("Activator") != Some("You")
            || rd.get("ValidCard") != Some("Card.Self")
            || rd.get("EffectZone") != Some("All")
        {
            return None;
        }
        let subtype = rd
            .get("Cost")?
            .strip_prefix("BeholdExile<1/")?
            .strip_suffix('>')?;
        Some(AbilityDef::AdditionalCost(Cost {
            behold_exile: Some(card_model::CreatureType::named(subtype)?),
            ..Cost::default()
        }))
    }

    pub(super) fn mana_life_tax(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSpell");
        if rd.get("Type") == Some("Ability")
            && rd.get("ValidCard") == Some("Card.Self")
            && rd.get("EffectZone") == Some("All")
            && let Some(n) = rd
                .get("Cost")
                .and_then(|s| s.strip_prefix("PayLife<"))
                .and_then(|s| s.strip_suffix('>'))
                .and_then(|s| s.parse::<u32>().ok())
            && n > 0
            && n <= i32::MAX as u32
        {
            Some(AbilityDef::ManaLifeTax(n))
        } else {
            self.block("static:RaiseCost expected life to activate this card's mana abilities");
            None
        }
    }

    pub(super) fn tax_target_types(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::TaxTargets;
        let Some(amount @ 1..) = rd.get("Amount").and_then(|v| v.parse::<u32>().ok()) else {
            self.block("static:RaiseCost expected positive target tax");
            return None;
        };
        let activated = match rd.get("Type") {
            Some("Spell") => false,
            Some("Ability") => true,
            _ => {
                self.block("static:RaiseCost expected spell or activation");
                return None;
            }
        };
        if !matches!(rd.get("Activator"), Some("Opponent" | "Player.Opponent"))
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
        {
            self.block("static:RaiseCost expected opponents only");
            return None;
        }
        let targets = match rd.get("ValidTarget")? {
            "You,Card.YouCtrl+inZoneBattlefield" => TaxTargets::YouOrYourPermanents,
            "Card.Self" => TaxTargets::This,
            "Card.IsCommander+YouCtrl+inZoneBattlefield" => TaxTargets::Commanders,
            "Creature.YouCtrl+inZoneBattlefield,Planeswalker.YouCtrl+inZoneBattlefield" => {
                TaxTargets::CreaturesOrPlaneswalkers
            }
            text if let Some(kind) = text
                .strip_suffix(".YouCtrl+inZoneBattlefield")
                .and_then(card_model::CreatureType::named) =>
            {
                TaxTargets::Subtype(kind)
            }
            _ => {
                self.block("static:RaiseCost unsupported protected targets");
                return None;
            }
        };
        // D-2202. A granted tax can share its description
        // with the entry choice. Secondary suppresses text only.
        if self.granting > 0 && rd.rec.get("Secondary") == Some("True") {
            rd.get("Secondary");
        }
        Some(AbilityDef::TargetTax {
            targets,
            amount,
            activated,
        })
    }

    pub(super) fn life_for_target(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        if rd.get("Type") == Some("Spell")
            && rd.get("ValidTarget") == Some("Card.Self")
            && matches!(rd.get("Activator"), Some("Player.Opponent" | "Opponent"))
            && matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            && let Some(n) = rd
                .get("Cost")
                .and_then(|s| s.strip_prefix("PayLife<"))
                .and_then(|s| s.strip_suffix('>'))
                .and_then(|s| s.parse::<u32>().ok())
            && n > 0
            && n <= i32::MAX as u32
        {
            Some(AbilityDef::TargetLife(n))
        } else {
            self.block("static:RaiseCost expected life to target this permanent");
            None
        }
    }
}
