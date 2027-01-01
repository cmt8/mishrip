//! Abilities granted to spells, including alternative costs and keyword abilities.

use super::super::{Rd, Tx, card_type, spell_cast_test};
use card_model::{
    AbilityDef, AffectZone, Affected, Amount, CardType, ContinuousEffect, Keyword, Selector, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn stack_ripple(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        let count = rd
            .get("AddKeyword")?
            .strip_prefix("Ripple:")?
            .parse::<u32>()
            .ok();
        let Some(n) =
            count.filter(|n| *n > 0 && rd.get("Affected") == Some("Card.YouCtrl+wasCast"))
        else {
            self.block("static:unsupported ripple grant");
            return None;
        };
        let index = self.granted.len() as u16;
        self.granted.push(card_model::ripple(n));
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards: Selector::spells_cast_by_you(Vec::new()),
                zones: vec![AffectZone::Stack],
            },
            effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
            only_if: None,
        })
    }

    pub(super) fn stack_affinity(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        let kind = rd.get("AddKeyword")?.strip_prefix("Affinity:")?;
        let mut count = self.selector(kind)?;
        if (count.types.is_empty() && count.subtypes.is_empty())
            || count
                != (Selector {
                    types: count.types.clone(),
                    subtypes: count.subtypes.clone(),
                    ..Default::default()
                })
        {
            self.block("static:unsupported affinity count");
            return None;
        }
        count.controller = Who::You;
        let mut kinds = Vec::new();
        for word in rd.get("Affected").unwrap_or("").split(',') {
            let Some(base) = word
                .strip_suffix("+YouCtrl+wasCast")
                .or_else(|| word.strip_suffix(".YouCtrl+wasCast"))
                .or_else(|| word.strip_suffix(".wasCastByYou"))
                .or_else(|| word.strip_suffix("+wasCastByYou"))
            else {
                self.block("static:affinity without a cast by this controller");
                return None;
            };
            kinds.push(
                base.strip_prefix("Card.")
                    .filter(|name| card_type(name).is_some())
                    .unwrap_or(base),
            );
        }
        let mut cards = self.selector(&kinds.join(","))?;
        if cards
            != (Selector {
                types: cards.types.clone(),
                all_types: cards.all_types.clone(),
                ..Default::default()
            })
        {
            self.block("static:affinity spell filter");
            return None;
        }
        cards.cast = Selector::spells_cast_by_you(Vec::new()).cast;
        let index = self.granted.len() as u16;
        self.granted
            .push(AbilityDef::SelfCostReduction(Amount::Count(count)));
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards,
                zones: vec![AffectZone::Stack],
            },
            effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
            only_if: None,
        })
    }

    pub(super) fn stack_rebound(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        rd.get("AddKeyword");
        rd.get("Affected");
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards: Selector {
                    controller: Who::You,
                    types: vec![CardType::Instant, CardType::Sorcery],
                    ..Selector::default()
                },
                zones: vec![AffectZone::Stack],
            },
            effects: vec![self.grant_rebound()?],
            only_if: None,
        })
    }

    pub(super) fn stack_storm(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        rd.get("AddKeyword");
        if !matches!(
            rd.get("Affected"),
            Some("Instant.YouCtrl,Sorcery.YouCtrl" | "Instant.wasCastByYou,Sorcery.wasCastByYou")
        ) {
            self.block("static:unsupported storm grant");
            return None;
        }
        let index = self.granted.len() as u16;
        self.granted.push(card_model::storm());
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards: Selector::spells_cast_by_you(vec![CardType::Instant, CardType::Sorcery]),
                zones: vec![AffectZone::Stack],
            },
            effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
            only_if: None,
        })
    }

    pub(super) fn stack_split_second(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        rd.get("Affected");
        rd.get("AddKeyword");
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards: Selector::artifact_paid_spells(),
                zones: vec![AffectZone::Stack],
            },
            effects: vec![ContinuousEffect::AddKeywords(vec![Keyword::SplitSecond])],
            only_if: None,
        })
    }

    pub(super) fn stack_payment_keywords(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        let affected = rd.get("Affected").unwrap_or("");
        let Some((base, origin)) = affected.rsplit_once('+') else {
            self.block("static:spell payment grant without cast filter");
            return None;
        };
        if !matches!(rd.get("EffectZone"), None | Some("Battlefield"))
            || !base.starts_with("Card.")
            || base.contains(',')
            || !matches!(
                origin,
                "wasCast" | "wasCastFromExile" | "wasCastFromHand" | "wasCastFromGraveyard"
            )
        {
            self.block("static:spell payment grant source or zone");
            return None;
        }
        let mut cards = self.selector(base)?;
        if cards
            != (Selector {
                controller: Who::You,
                types: cards.types.clone(),
                not_types: cards.not_types.clone(),
                supertypes: cards.supertypes.clone(),
                color_count: cards.color_count,
                ..Default::default()
            })
        {
            self.block("static:spell payment grant filter");
            return None;
        }
        cards.cast = spell_cast_test(origin);
        let k = match rd.get("AddKeyword") {
            Some("Convoke") => Keyword::Convoke,
            Some("Improvise") => Keyword::Improvise,
            _ => unreachable!("grant checked above"),
        };
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards,
                zones: vec![AffectZone::Stack],
            },
            effects: vec![ContinuousEffect::AddKeywords(vec![k])],
            only_if: None,
        })
    }

    // CR 601.2i. The current cast has not yet entered the
    // history. The count and the candidate must test the same spell set.
    fn first_cast_history(&mut self, rd: &Rd<'a>, filter: &str) -> bool {
        rd.get("SVarCompare") == Some("EQ0")
            && rd
                .get("CheckSVar")
                .and_then(|n| self.svar(n))
                .and_then(|s| s.strip_prefix("Count$ThisTurnCast_"))
                == Some(filter)
    }

    pub(super) fn cast_keyword_grant(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedZone");
        let keyword = rd.get("AddKeyword");
        let filter = rd.get("Affected").unwrap_or("");
        let (cards, abilities) = if keyword == Some("Demonstrate") {
            let Some(origin) = Self::origin_filter(filter, "Card.YouCtrl+")
                .filter(|_| self.first_cast_history(rd, filter))
            else {
                self.block("static:unsupported demonstrate grant");
                return None;
            };
            (
                Selector::first_cast_from(origin),
                vec![card_model::demonstrate()],
            )
        } else {
            let twice = keyword == Some("Cascade & Cascade");
            use card_model::CascadeGrant::*;
            let grant = match filter {
                "Card.YouCtrl"
                | "Card.YouCtrl+CastSa Spell.ManaFromTreasure"
                | "Card.YouCtrl+wasCastFromExile" => {
                    if !self.first_cast_history(rd, filter) {
                        self.block("static:unsupported cascade grant history");
                        return None;
                    }
                    if filter == "Card.YouCtrl" {
                        FirstSpell
                    } else if filter.ends_with("wasCastFromExile") {
                        FirstExile
                    } else {
                        FirstTreasure
                    }
                }
                "Enchantment.YouCtrl+YouOwn+wasCastFromHand" => EnchantmentFromHand,
                "Instant.wasCastByYou+wasCastFromYourHand,Sorcery.wasCastByYou+wasCastFromYourHand" => {
                    InstantOrSorceryFromHand
                }
                text if let Some(value) = text
                    .strip_prefix("Card.Colorless+YouCtrl+YouOwn+wasCastFromHand+cmcGE")
                    .and_then(|n| n.parse::<u32>().ok()) =>
                {
                    ColorlessFromHandAtLeast(value)
                }
                text if let Some(value) = text
                    .strip_prefix("Card.YouCtrl+cmcGE")
                    .and_then(|tail| tail.strip_suffix("+wasCast"))
                    .and_then(|n| n.parse::<u32>().ok()) =>
                {
                    AtLeast(value)
                }
                text if let Some(kind) = text
                    .strip_prefix("Card.")
                    .and_then(|tail| tail.strip_suffix("+YouCtrl+wasCast"))
                    .filter(|t| card_model::is_creature_type(t)) =>
                {
                    Subtype(kind)
                }
                _ => {
                    self.block("static:unsupported cascade grant");
                    return None;
                }
            };
            if twice != matches!(grant, ColorlessFromHandAtLeast(_)) {
                self.block("static:unsupported cascade instance count");
                return None;
            }
            (
                Selector::cascade_spell(grant),
                vec![card_model::cascade(); if twice { 2 } else { 1 }],
            )
        };
        Some(AbilityDef::Static {
            affected: Affected::InZones {
                cards,
                zones: vec![AffectZone::Stack],
            },
            effects: vec![ContinuousEffect::GrantAbilities(self.give(abilities))],
            only_if: None,
        })
    }
}
