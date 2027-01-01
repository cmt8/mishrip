//! Types and characteristics across zones, including attachments.

use super::super::{Rd, Record, SourceCheck, Tx, require_fields};
use card_model::{AbilityDef, Affected, Amount, ContinuousEffect, Signed, Who};
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn static_characteristics(
        &mut self,
        rec: &'a Record,
        animated: bool,
    ) -> Option<ControlFlow<AbilityDef>> {
        if rec.get("SetName") == Some("ChosenName")
            && self.equipment
            && !animated
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
        {
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("AffectedDefined", "Equipped"),
                    ("Affected", "Creature"),
                    ("SetName", "ChosenName"),
                    ("RemoveCreatureTypes", "True"),
                    ("AddType", "ChosenType"),
                    ("AddKeyword", "Ward:1"),
                ],
            )?;
            let ward = self.ward("1")?;
            let index = self.granted.len() as u16;
            self.granted.push(ward);
            return Some(Break(AbilityDef::Static {
                affected: Affected::Enchanted,
                only_if: None,
                effects: vec![
                    ContinuousEffect::SetAttachedName,
                    ContinuousEffect::SetAttachedCreatureType,
                    ContinuousEffect::GrantAbilities(vec![index]),
                ],
            }));
        }
        // CR 702.167c. The linked exiled cards, not other cards
        // exiled by this permanent, supply these characteristics.
        if !animated
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && self.permanent()
            && rec.get("Mode") == Some("Continuous")
        {
            if rec.get("CharacteristicDefining") == Some("True")
                && let Some(key) = rec.get("SetPower")
                && self
                    .face
                    .pt
                    .as_ref()
                    .is_some_and(|(p, t)| p == "*" && t == "*")
                && self.oracle_says("total power of the exiled cards used to craft it")
                && self.svar(key) == Some("ExiledWith$CardPower")
                && require_fields(
                    rec,
                    &[
                        ("Mode", "Continuous"),
                        ("CharacteristicDefining", "True"),
                        ("SetPower", key),
                        ("SetToughness", key),
                    ],
                )
                .is_some()
            {
                return Some(Break(AbilityDef::Static {
                    affected: Affected::This,
                    effects: vec![ContinuousEffect::SetCraftPower],
                    only_if: None,
                }));
            }
            if rec.get("SharedKeywordsZone") == Some("Exile")
                && let Some(words) = rec.get("AddKeyword")
                && self.oracle_says("an exiled card used to craft it has ")
                && require_fields(
                    rec,
                    &[
                        ("Mode", "Continuous"),
                        ("EffectZone", "Battlefield"),
                        ("AffectedDefined", "Self"),
                        ("SharedKeywordsZone", "Exile"),
                        ("SharedRestrictions", "Card.ExiledWithSource"),
                        ("AddKeyword", words),
                    ],
                )
                .is_some()
            {
                return Some(Break(AbilityDef::Static {
                    affected: Affected::This,
                    effects: vec![ContinuousEffect::GainCraftKeywords(
                        self.shared_keyword_list(words)?,
                    )],
                    only_if: None,
                }));
            }
        }
        // CR 702.167c. Craft links have their own origin. Other cards
        // exiled by this permanent cannot supply abilities.
        if !animated && self.permanent() && !self.in_effect && !self.in_delayed
            && self.granting == 0 && rec.get("GainsAbilitiesOfDefined") == Some("ExiledWith")
            && self.oracle_says("has each activated ability of the exiled cards used to craft it. you may activate each of those abilities only once each turn.")
            && require_fields(rec,&[
                ("Mode","Continuous"),
                ("AffectedDefined","Self"),
                ("EffectZone","Battlefield"),
                ("GainsAbilitiesOfDefined","ExiledWith"),
                ("GainsAbilitiesLimitPerTurn","1"),
            ]).is_some() {
            return Some(Break(AbilityDef::Static {
                affected: Affected::This,
                effects: vec![ContinuousEffect::GainCraftActivated],
                only_if: None,
            }));
        }
        // D-2410. A printed token condition belongs to this
        // permanent's own type-changing ability.
        if !animated
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && let Some(filter @ ("Card.token+Self" | "Card.Self+token")) = rec.get("Affected")
            && require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", filter),
                    ("RemoveType", "Legendary"),
                ],
            )
            .is_some()
        {
            return Some(Break(AbilityDef::nonlegendary_if_token()));
        }
        Some(Continue(()))
    }

    pub(super) fn creature_type_outside_play(
        &mut self,
        rd: &Rd<'a>,
        animated: bool,
    ) -> Option<AbilityDef> {
        let creature = rd
            .get("AddType")
            .and_then(|s| s.split_once('&'))
            .filter(|(kind, _)| kind.trim() == "Creature")
            .and_then(|(_, subtype)| card_model::CreatureType::named(subtype.trim()));
        let power = rd.get("SetPower").and_then(|n| n.parse::<i32>().ok());
        let toughness = rd.get("SetToughness").and_then(|n| n.parse::<i32>().ok());
        rd.get("ExcludeZone");
        if !animated
            && !self.in_effect
            && self.granting == 0
            && self.face.types.iter().any(|t| t == "Planeswalker")
            && rd.get("CharacteristicDefining") == Some("True")
            && rd.get("Affected") == Some("Card.Self")
            && let (Some(subtype), Some(power), Some(toughness)) = (creature, power, toughness)
        {
            Some(AbilityDef::CreatureOutsideBattlefield {
                subtype,
                power,
                toughness,
            })
        } else {
            self.block("static:unsupported characteristics outside battlefield");
            None
        }
    }

    pub(super) fn additional_creature_types(
        &mut self,
        rd: &Rd<'a>,
        animated: bool,
    ) -> Option<AbilityDef> {
        if animated
            || self.in_effect
            || self.granting != 0
            || rd.get("Affected") != Some("Card.Self")
            || !matches!(rd.get("EffectZone"), None | Some("All"))
        {
            self.block("static:additional subtypes outside a printed definition");
            return None;
        }
        rd.get("CharacteristicDefining");
        let added = rd.get("AddType")?;
        if added == "AllNonBasicLandType" {
            if !self.face.types.iter().any(|t| t == "Land") {
                self.block("static:land subtype definition requires a land");
                return None;
            }
            Some(AbilityDef::AllNonbasicLandTypes)
        } else {
            if !self.face.types.iter().any(|t| t == "Creature") {
                self.block("static:creature subtype definition requires a creature");
                return None;
            }
            let Some(names) = added
                .split('&')
                .map(str::trim)
                .map(card_model::CreatureType::named)
                .collect::<Option<Vec<_>>>()
            else {
                self.block("static:unknown creature type definition");
                return None;
            };
            Some(AbilityDef::AdditionalCreatureTypes(names))
        }
    }

    pub(super) fn untap_out_of_turn(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::UntapSubject;
        if self.in_effect
            || !self.permanent()
            || !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || !matches!(
                rd.get("ValidPlayer"),
                None | Some("Opponent" | "Player.Opponent")
            )
        {
            self.block("static:UntapOtherPlayer outside another player's step");
            return None;
        }
        let what = match rd.get("ValidCard") {
            Some("Card.Self") => UntapSubject::This,
            Some(text) if self.granting == 0 => {
                let what = self.permanent_selector(text)?;
                if what.controller != Who::You || what.noted.is_some() {
                    self.block("static:UntapOtherPlayer needs permanents you control");
                    return None;
                }
                UntapSubject::Matching(Box::new(what))
            }
            _ => {
                self.block("static:UntapOtherPlayer missing subject");
                return None;
            }
        };
        let only_if = self.live_condition(rd, SourceCheck::Static)?.map(Box::new);
        Some(AbilityDef::UntapOtherPlayer { what, only_if })
    }

    pub(super) fn paired_aura_bonus(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Affected");
        let name = rd.get("AddPower")?;
        if rd.get("AddToughness") != Some(name) {
            self.block("static:unequal self and host adjustment");
            return None;
        }
        let counts = if self.svar(name)? == "Count$Valid Creature.YouCtrl,Aura.YouCtrl"
            && self.oracle_says("for each creature you control and +1/+1 for each aura you control")
        {
            // These are two independent bonuses.
            vec![
                Amount::Count(self.selector("Creature.YouCtrl")?),
                Amount::Count(self.selector("Aura.YouCtrl")?),
            ]
        } else {
            let amount = self.expr(name)?;
            if !amount.countable_in_7c() {
                self.block("static:self and host amount");
                return None;
            }
            vec![amount]
        };
        let effects: Vec<_> = counts
            .into_iter()
            .map(|amount| {
                let n = Box::new(Signed {
                    negative: false,
                    amount,
                });
                ContinuousEffect::ModifyPTBy {
                    power: n.clone(),
                    toughness: n,
                }
            })
            .collect();
        self.additional.push(AbilityDef::Static {
            affected: Affected::Enchanted,
            effects: effects.clone(),
            only_if: None,
        });
        Some(AbilityDef::Static {
            affected: Affected::This,
            effects,
            only_if: None,
        })
    }

    /// Who a static rule is about: the card itself, what it is attached to, or everything
    /// matching a filter.
    pub(in super::super) fn affected(&mut self, text: &str) -> Option<Affected> {
        if self.in_effect {
            match text.split_once('.') {
                Some(("Card" | "Creature" | "Permanent", "IsRemembered")) => {
                    return Some(Affected::Remembered);
                }
                Some(("Card" | "Creature" | "Permanent", "EffectSource")) => {
                    return Some(Affected::This);
                }
                _ => {}
            }
        }
        match text {
            "Card.Self" | "Creature.Self" => Some(Affected::This),
            "Creature.EquippedBy" | "Card.EquippedBy" if self.equipment => {
                Some(Affected::Enchanted)
            }
            "Creature.EnchantedBy" | "Card.EnchantedBy" | "Permanent.EnchantedBy" => {
                // CR 303.4b, 702.5. The enchant restriction already
                // determines the legal permanent. Do not discard a
                // narrower condition on that host.
                match (self.enchant, text) {
                    (
                        None
                        | Some(
                            "Player" | "Opponent" | "Player.Opponent" | "Creature.inZoneGraveyard",
                        ),
                        _,
                    ) => {}
                    (Some(_), "Card.EnchantedBy" | "Permanent.EnchantedBy") => {
                        return Some(Affected::Enchanted);
                    }
                    (Some(filter), "Creature.EnchantedBy")
                        if filter
                            .split(',')
                            .all(|f| f == "Creature" || f.starts_with("Creature.")) =>
                    {
                        return Some(Affected::Enchanted);
                    }
                    _ => {}
                }
                self.block("static:EnchantedBy");
                None
            }
            _ => self.permanent_selector(text).map(Affected::All),
        }
    }
}
