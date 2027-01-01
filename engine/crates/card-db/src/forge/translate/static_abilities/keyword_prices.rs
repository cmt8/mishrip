//! Cycling, warp, miracle, evoke and offspring.

use super::super::{Record, Tx, card_type, color, mana_cost, require_fields};
use card_model::{
    AbilityDef, AffectZone, Affected, AltCost, AltKind, CardType, ContinuousEffect, Cost,
    PlayerRule, Selector, Who,
};
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn printed_keyword_prices(
        &mut self,
        rec: &'a Record,
        animated: bool,
    ) -> Option<ControlFlow<AbilityDef>> {
        // CR 702.29. The keyword grants an activation from the
        // hand. The receiving card pays and is discarded, not the
        // permanent supplying the ability.
        if let Some(keyword) = rec.get("AddKeyword")
            && (keyword.starts_with("Cycling:") || keyword.starts_with("TypeCycling:"))
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            let mut fields = vec![
                ("Mode", "Continuous"),
                ("Affected", affected),
                ("AffectedZone", "Hand"),
                ("AddKeyword", keyword),
            ];
            if rec.get("EffectZone").is_some() {
                fields.push(("EffectZone", "Battlefield"));
            }
            require_fields(rec, &fields)?;
            let (cards, kind, price) = if let Some(price) = keyword.strip_prefix("Cycling:") {
                let mut cards = Selector {
                    controller: Who::You,
                    ..Default::default()
                };
                if affected == "Card.Historic+YouOwn" {
                    cards.historic = Some(true);
                } else {
                    cards
                        .types
                        .push(card_type(affected.strip_suffix(".YouOwn")?)?);
                }
                (cards, None, price)
            } else {
                let (name, price) = keyword.strip_prefix("TypeCycling:")?.split_once(':')?;
                if affected != name {
                    return None;
                }
                let kind = card_model::CreatureType::named(name)?;
                (
                    Selector {
                        subtypes: vec![name.to_string()],
                        ..Default::default()
                    },
                    Some(kind),
                    price,
                )
            };
            let mana = mana_cost(price).ok()??;
            if mana.has_x() || mana.symbols.is_empty() {
                return None;
            }
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::hand_cycling(mana, kind));
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Hand],
                    cards,
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // D-1599. Each qualifying card in hand gets the same warp
        // ability. Keep alternatives together so a card qualifying
        // twice has one copy of the ability.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(text) = keyword.strip_prefix("Warp:")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("EffectZone", "Battlefield"),
                    ("AffectedZone", "Hand"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let mana = mana_cost(text).ok()??;
            if mana.has_x() || mana.symbols.is_empty() {
                return None;
            }
            let mut one_of = Vec::new();
            for part in affected.split(',') {
                let (ty, properties) = part.trim().split_once('.')?;
                let types = vec![card_type(ty)?];
                let colors = match properties {
                    "YouOwn" => Vec::new(),
                    rest => vec![color(rest.strip_suffix("+YouOwn")?)?],
                };
                one_of.push(Selector {
                    types,
                    colors,
                    ..Selector::default()
                });
            }
            let permission = u16::try_from(self.granted.len()).ok()?;
            let end = permission.checked_add(1)?;
            let index = end.checked_add(1)?;
            let grant = AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Hand],
                    cards: Selector {
                        controller: Who::You,
                        one_of,
                        ..Selector::default()
                    },
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            };
            grant.hand_warp_grant()?;
            self.granted.push(card_model::warp_permission());
            self.granted.push(card_model::warp_end(permission));
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Warp { end, permission },
                cost: Cost {
                    mana: Some(mana),
                    ..Cost::default()
                },
                only_if: None,
                own_mana: false,
            }));
            return Some(Break(grant));
        }
        // D-1856. The hand ability and its linked trigger use the
        // same definition even if the grantor leaves before casting.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(n) = keyword.strip_prefix("Miracle:ManaCost:")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            let kind = card_type(affected.strip_prefix("Card.")?.strip_suffix("+YouOwn")?)?;
            let reduction = n.parse::<u32>().ok().filter(|&n| n > 0)?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("AffectedZone", "Hand"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let index = u16::try_from(self.granted.len()).ok()?;
            let trigger = index.checked_add(1)?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::ReducedMiracle { trigger, reduction },
                cost: Cost::default(),
                only_if: None,
                own_mana: true,
            }));
            self.granted.push(card_model::miracle_trigger());
            return Some(Break(AbilityDef::hand_miracle(kind, index)));
        }
        // D-2155. The grant supplies a price even on cards that
        // lack mana costs. Each instance links its own reveal trigger.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(text) = keyword.strip_prefix("Miracle:")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            let (types, not_types) = match affected {
                "Card.nonLand+YouOwn" => (Vec::new(), vec![CardType::Land]),
                "Card.Instant+YouOwn,Card.Sorcery+YouOwn"
                | "Card.Sorcery+YouOwn,Card.Instant+YouOwn" => {
                    (vec![CardType::Instant, CardType::Sorcery], Vec::new())
                }
                _ => return None,
            };
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("AffectedZone", "Hand"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let mana = mana_cost(text).ok()??;
            if mana.has_x() || mana.symbols.is_empty() {
                return None;
            }
            let index = u16::try_from(self.granted.len()).ok()?;
            let trigger = index.checked_add(1)?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Miracle { trigger },
                cost: Cost {
                    mana: Some(mana),
                    ..Cost::default()
                },
                only_if: None,
                own_mana: false,
            }));
            self.granted.push(card_model::miracle_trigger());
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Hand],
                    cards: Selector {
                        controller: Who::You,
                        types,
                        not_types,
                        ..Selector::default()
                    },
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // D-1839. The hand selector identifies which prospective spells
        // gain evoke as they are cast. Retain both parts on the stack.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(text) = keyword.strip_prefix("Evoke:")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            let kind = card_model::CreatureType::named(
                affected
                    .strip_prefix("Permanent.")?
                    .strip_suffix("+YouOwn")?,
            )?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("AffectedZone", "Hand"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let mana = mana_cost(text).ok()??;
            let prefix = format!(
                "{} permanent spells you cast from your hand",
                kind.name().to_lowercase()
            );
            let price = mana.to_text().to_lowercase();
            if mana.has_x()
                || mana.symbols.is_empty()
                || !(self.oracle_says(&format!("{prefix} have evoke {price}."))
                    || self.oracle_says(&format!("{prefix} gain evoke {price} as you cast them.")))
            {
                self.block("kw:Evoke grant form");
                return None;
            }
            let index = u16::try_from(self.granted.len()).ok()?;
            index.checked_add(1)?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Evoke,
                cost: Cost {
                    mana: Some(mana),
                    ..Cost::default()
                },
                only_if: None,
                own_mana: false,
            }));
            self.granted.push(card_model::evoke_trigger());
            return Some(Break(AbilityDef::hand_evoke(kind, index)));
        }
        // D-2387. The older wording was updated to a one-shot
        // grant at the start of casting (CR 610.5).
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(text) = keyword.strip_prefix("Offspring:")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Creature.wasCastByYou"),
                    ("AffectedZone", "Stack"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let cost = mana_cost(text).ok()??;
            let price = cost.to_text().to_lowercase();
            if cost.has_x()
                || cost.symbols.is_empty()
                || !(self.oracle_says(&format!("creature spells you cast have offspring {price}."))
                    || self.oracle_says(&format!(
                        "creature spells you cast gain offspring {price} as you cast them."
                    )))
            {
                self.block("kw:Offspring grant form");
                return None;
            }
            let trigger = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(card_model::offspring_trigger());
            return Some(Break(AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::CreatureOffspring { cost, trigger },
                only_if: None,
            }));
        }
        Some(Continue(()))
    }
}
