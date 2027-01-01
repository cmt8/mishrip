//! Optional costs and reductions for specific costs, modes and objects.

use super::super::{Rd, Tx, color, mana_cost};
use card_model::{AbilityDef, AltKindName, Amount, CardType, Condition, ManaType, Selector, Who};

impl<'a> Tx<'a> {
    pub(super) fn plot_or_unlock_reduction(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let unlock = rd.get("ValidSpell") == Some("Static.Unlock");
        self.rule_works_here(rd, "ReduceCost")?;
        if (unlock || rd.get("AffectedZone") == Some("Hand"))
            && rd.get("Activator") == Some("You")
            && let Some(amount @ 1..) = rd.get("Amount").and_then(|n| n.parse::<u32>().ok())
        {
            Some(if unlock {
                AbilityDef::UnlockReduction(amount)
            } else {
                AbilityDef::PlotReduction(amount)
            })
        } else {
            self.block(if unlock {
                "static:ReduceCost unsupported unlock cost"
            } else {
                "static:ReduceCost unsupported plotting cost"
            });
            None
        }
    }

    pub(super) fn imprinted_price(&mut self, rd: &Rd<'a>, animated: bool) -> Option<AbilityDef> {
        if !self.in_effect
            && !animated
            && self.granting == 0
            && self.permanent()
            && rd.get("ValidCard") == Some("Card.sharesCardTypeWith Imprinted")
            && rd.get("Activator") == Some("You")
            && rd.get("Type") == Some("Spell")
            && let Some(n @ 1..) = rd.get("Amount").and_then(|s| s.parse::<u32>().ok())
        {
            Some(AbilityDef::ImprintReduction(n))
        } else {
            self.block("static:ReduceCost imprinted card scope");
            None
        }
    }

    pub(super) fn face_down_reduction(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidSpell");
        if !matches!(rd.get("Type"), None | Some("Spell"))
            || rd.get("ValidCard") != Some("Creature")
            || rd.get("Activator") != Some("You")
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || self.in_effect
            || !self.permanent()
        {
            self.block("static:ReduceCost-face-down");
            return None;
        }
        let Ok(amount) = rd.get("Amount").unwrap_or("1").parse::<u32>() else {
            self.block("static:ReduceCost-face-down-amount");
            return None;
        };
        Some(AbilityDef::CostReduction {
            spells: Selector {
                types: vec![CardType::Creature],
                face_down: Some(true),
                ..Default::default()
            },
            amount,
            anyone: false,
        })
    }

    pub(super) fn reduce_activations(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let result = self.activation_reduction(rd);
        if result.is_none() {
            self.block("static:ReduceCost-ability");
        }
        result
    }

    pub(super) fn printed_optional_price(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let (mut kind, cost) = rd.get("Cost").and_then(Self::printed_optional_cost)?;
        if kind == card_model::OptionalCostKind::Blight
            && self
                .face
                .abilities
                .iter()
                .any(|rec| self.blight_all_modes(rec))
        {
            kind = card_model::OptionalCostKind::BlightAllModes;
        }
        if self.permanent()
            || self.in_effect
            || self.granting != 0
            || rd.get("EffectZone") != Some("All")
            || rd.get("ValidCard") != Some("Card.Self")
            || rd.get("ValidSA") != Some("Spell")
        {
            self.block("static:OptionalCost unsupported printed scope");
            return None;
        }
        Some(AbilityDef::OptionalCost { kind, cost })
    }

    pub(super) fn life_for_color_cost(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let Some(c) = rd
            .get("ValidCard")
            .and_then(|s| s.strip_prefix("Permanent."))
            .and_then(color)
        else {
            self.block("static:OptionalCost expected a permanent of one color");
            return None;
        };
        if !self.permanent()
            || self.in_effect
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || rd.get("ValidSA") != Some("Spell")
            || rd.get("Activator") != Some("You")
            || rd.get("Cost") != Some("PayLife<2>")
            || rd.get("ReduceColor")
                != Some(ManaType::from_color(c).symbol().trim_matches(['{', '}']))
        {
            self.block("static:OptionalCost unsupported colored reduction");
            return None;
        }
        Some(AbilityDef::LifeForColor(c))
    }

    pub(super) fn flexible_spell_discount(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        let valid = rd.get("ValidCard").unwrap_or("");
        let flexible = rd.get("IgnoreGeneric").is_none();
        if rd.get("Type") != Some("Spell")
            || rd.get("Activator") != Some("You")
            || rd.get("Amount") != Some("1")
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || !matches!(rd.get("Secondary"), None | Some("True"))
            || !(flexible
                || matches!(valid, "Card.ChosenType" | "Legendary")
                || card_model::is_creature_type(valid))
        {
            self.block("static:ReduceCost colored scope");
            return None;
        }
        let Some(price) = rd.get("Color").and_then(|s| mana_cost(s).ok()).flatten() else {
            self.block("static:ReduceCost colored price");
            return None;
        };
        let mut colors = Vec::new();
        for sym in price.symbols {
            if let card_model::ManaSymbol::Colored(c) = sym
                && !colors.contains(&c)
            {
                colors.push(c);
            } else {
                self.block("static:ReduceCost expected distinct colored symbols");
                return None;
            }
        }
        if colors.is_empty() {
            self.block("static:ReduceCost colored price");
            return None;
        }
        if flexible {
            Some(AbilityDef::FlexibleSpellReduction(colors))
        } else {
            Some(AbilityDef::ColoredReduction {
                spells: self.card_selector(valid)?,
                colors,
            })
        }
    }

    pub(super) fn commander_cast_discount(
        &mut self,
        rd: &Rd<'a>,
        animated: bool,
    ) -> Option<AbilityDef> {
        if animated
            || self.in_effect
            || self.granting != 0
            || !self.permanent()
            || rd.get("ValidCard") != Some("Card")
            || rd.get("Activator") != Some("You")
        {
            self.block("static:unsupported commander cast discount");
            return None;
        }
        self.svar(rd.get("Amount")?)?;
        Some(AbilityDef::ReduceByCommanderCasts(
            if rd.get("ValidSpell") == Some("Spell.Blitz") {
                AltKindName::Blitz
            } else {
                AltKindName::Dash
            },
        ))
    }

    pub(super) fn dash_price(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        // CR 118.9d, 601.2f. This restriction tests the
        // alternative cost chosen by this caster.
        rd.get("ValidSpell");
        let amount = rd.get("Amount").unwrap_or("1").parse::<u32>().ok();
        if rd.get("ValidCard") != Some("Card")
            || !matches!(rd.get("Type"), None | Some("Spell"))
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || rd.get("Activator") != Some("You")
            || amount.is_none_or(|n| n == 0)
        {
            self.block("static:ReduceCost-dash");
            return None;
        }
        Some(AbilityDef::ConditionalReduction {
            spells: Some(Selector::default()),
            amount: amount?,
            only_if: Box::new(Condition::CastFor(AltKindName::Dash)),
        })
    }

    pub(super) fn opponent_count_discount(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Type");
        rd.get("Activator");
        self.rule_works_here(rd, "ReduceCost")?;
        let your_turn = match rd.get("Condition") {
            None => false,
            Some("PlayerTurn") => true,
            _ => {
                self.block("static:ReduceCost-condition");
                return None;
            }
        };
        let spells = self.card_selector(rd.get("ValidCard").unwrap_or("Card"))?;
        let name = rd.get("Amount")?;
        let count = if self.equipment && self.svar(name) == Some("Equipped$CardPower") {
            Amount::equipped_power()
        } else {
            match self.expr(name) {
                Some(
                    count @ (Amount::Count(_)
                    | Amount::SourcePower
                    | Amount::OpponentDrawsThisTurn
                    | Amount::LifeThisTurn {
                        players: Who::Opponent,
                        gained: false,
                    }),
                ) => count,
                _ => {
                    self.block("static:ReduceCost-count");
                    return None;
                }
            }
        };
        Some(AbilityDef::CountedReduction {
            spells,
            count: Box::new(count),
            your_turn,
        })
    }

    /// D-232. Keep exact distinctions among cycling, equip and
    /// activated abilities in general (including mana abilities).
    fn activation_reduction(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::{ActivationGroup as G, EquipGroup as E};
        if self.in_effect
            || !self.permanent()
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
        {
            return None;
        }
        let amount = match rd.get("Amount").unwrap_or("1") {
            "X" if self.expr("X") == Some(Amount::SourcePower) => None,
            text => Some(text.parse::<u32>().ok().filter(|n| *n != 0)?),
        };
        let minimum_one = match rd.get("MinMana") {
            Some("1") => true,
            None => false,
            _ => return None,
        };
        let group = match (
            rd.get("Type"),
            rd.get("ValidSpell"),
            rd.get("Activator"),
            rd.get("ValidCard"),
        ) {
            (
                Some("Ability"),
                Some("Activated.YouCtrl"),
                None,
                Some("Artifact.inZoneBattlefield"),
            ) if rd.get("AffectedZone") == Some("Battlefield")
                && rd.get("SVarCompare") == Some("LE1")
                && amount.is_some()
                && !minimum_one
                && self.svar(rd.get("CheckSVar")?)
                    == Some(
                        "Count$ThisTurnActivated_Activated.Artifact+YouCtrl+inZoneBattlefield",
                    ) =>
            {
                G::FirstArtifact
            }
            (Some("Ability"), Some("Activated.YouCtrl"), Some("You.Active"), Some("Card"))
                if amount.is_some()
                    && !minimum_one
                    && rd.get("ValidTarget") == Some("Creature.YouCtrl+inZoneBattlefield")
                    && rd.get("SVarCompare") == Some("LE1")
                    && self.svar(rd.get("CheckSVar")?)
                        == Some(
                            "Count$ThisTurnActivated_Activated.YouCtrl+IsTargeting Valid Creature.YouCtrl~inZoneBattlefield",
                        ) =>
            {
                G::FirstTargetingYourCreature
            }
            (None | Some("Ability"), Some("Activated.!ManaAbility"), Some("You"), Some("Card")) => {
                G::YourNonmana
            }
            (None | Some("Ability"), Some("Activated.Ninjutsu"), Some("You"), Some("Card")) => {
                G::Ninjutsu
            }
            (None | Some("Ability"), Some("Activated.Cycling"), Some("You"), Some("Card")) => {
                G::Cycling
            }
            (None | Some("Ability"), Some("Activated.Equip"), activator, card) => {
                let which = match (activator, card, rd.get("ValidTarget")) {
                    (Some("You"), Some("Card"), None) => E::All,
                    (Some("You"), Some("Equipment.Other"), None) => E::OtherEquipment,
                    (None | Some("You"), Some("Card.Self"), None) => E::ThisEquipment,
                    (Some("You"), None | Some("Card"), Some("Card.Self")) => E::TargetingThis,
                    (Some("You"), None | Some("Card"), Some("Creature.EnchantedBy"))
                        if self.enchant.is_some() && amount.is_some() =>
                    {
                        E::TargetingEnchanted
                    }
                    (None | Some("You"), Some("Card.Self"), Some("Creature.Colorless")) => {
                        E::ThisTargetingColorless
                    }
                    _ => return None,
                };
                let your_turn = match rd.get("Condition") {
                    Some("PlayerTurn") => true,
                    None => false,
                    _ => return None,
                };
                if !matches!(rd.get("Secondary"), None | Some("True" | "False")) {
                    return None;
                }
                G::Equip { which, your_turn }
            }
            (Some("Ability"), None, None, Some(valid)) => match (valid, rd.get("AffectedZone")) {
                ("Creature.YouOwn+inZoneGraveyard", None) => G::YourGraveyard {
                    creatures: true,
                    with_commander: false,
                },
                ("Card.YouOwn" | "Creature.YouOwn", Some("Graveyard")) => {
                    let with_commander = match rd.get("IsPresent") {
                        None => false,
                        Some("Card.IsCommander+YouOwn+YouCtrl") => true,
                        _ => return None,
                    };
                    G::YourGraveyard {
                        creatures: valid == "Creature.YouOwn",
                        with_commander,
                    }
                }
                ("Artifact.EnchantedBy", None) => G::EnchantedArtifact,
                (_, Some("Battlefield")) => G::Permanents(Box::new(self.card_selector(valid)?)),
                _ => return None,
            },
            _ => return None,
        };
        Some(AbilityDef::ActivationReduction {
            group,
            amount,
            minimum_one,
        })
    }
}
