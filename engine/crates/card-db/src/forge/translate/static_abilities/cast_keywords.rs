//! Stack abilities and granted alternative costs that use the recipient’s mana cost.

use super::super::{Record, Tx, mana_cost, require_fields};
use card_model::{
    AbilityDef, AffectZone, Affected, AltCost, AltKind, CardType, ContinuousEffect, Cost,
    ReplaceWith, Replaces, Selector,
};
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn granted_cast_keywords(
        &mut self,
        rec: &'a Record,
        animated: bool,
    ) -> Option<ControlFlow<AbilityDef>> {
        // CR 614.12, 702.155. This grant applies to the prospective
        // Saga and remains live for later chapter triggers.
        if rec.get("AddKeyword") == Some("Read ahead") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Saga.YouCtrl"),
                    ("AddKeyword", "Read ahead"),
                ],
            )?;
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::ReadAhead,
            });
            return Some(Break(AbilityDef::grant_sagas_read_ahead(index)));
        }
        // CR 702.153. Like granted replicate, the trigger's identity
        // binds the choice at announcement to this precise instance.
        if rec.get("AddKeyword") == Some("Casualty:1") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Instant.wasCastByYou,Sorcery.wasCastByYou"),
                    ("AffectedZone", "Stack"),
                    ("AddKeyword", "Casualty:1"),
                ],
            )?;
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(card_model::casualty_trigger());
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Stack],
                    cards: Selector::spells_cast_by_you(vec![CardType::Instant, CardType::Sorcery]),
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // CR 702.56b. The granted trigger also identifies the
        // linked additional price at announcement.
        if rec.get("AddKeyword") == Some("Replicate:CardManaCost") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            let kind = card_model::CreatureType::named(affected.strip_suffix(".YouCtrl+wasCast")?)?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("AffectedZone", "Stack"),
                    ("EffectZone", "Battlefield"),
                    ("AddKeyword", "Replicate:CardManaCost"),
                ],
            )?;
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(card_model::replicate_trigger());
            let cards = Selector::subtype_spells_cast_by_you(kind);
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Stack],
                    cards,
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // CR 601.4, 702.152. The extra filter depends on the
        // spell's mana value after choosing X on the proposed face.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(n) = keyword.strip_prefix("Blitz:CardManaCost:Spell.Creature+cmcGE")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let minimum = super::super::positive_keyword_number(n)?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Creature.YouCtrl+wasCast"),
                    ("AffectedZone", "Stack"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let dies = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(card_model::draw_on_death());
            let battlefield = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(card_model::paid_blitz_grant(dies));
            let end_step = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(card_model::sacrifice_at_end_step());
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::GrantedBlitz {
                    minimum,
                    battlefield,
                    end_step,
                },
                cost: Cost::default(),
                only_if: None,
                own_mana: true,
            }));
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Stack],
                    cards: Selector {
                        mana_value_min: Some(minimum),
                        ..Selector::spells_cast_by_you(vec![CardType::Creature])
                    },
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // CR 702.119a. The price is the recipient's mana cost,
        // including X. The source can have a different printed price.
        if rec.get("AddKeyword") == Some("Emerge:CardManaCost") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Creature.YouCtrl+wasCast"),
                    ("AffectedZone", "Stack"),
                    ("EffectZone", "Battlefield"),
                    ("AddKeyword", "Emerge:CardManaCost"),
                ],
            )?;
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Emerge(CardType::Creature),
                cost: Cost::default(),
                only_if: None,
                own_mana: true,
            }));
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Stack],
                    cards: Selector::spells_cast_by_you(vec![CardType::Creature]),
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // CR 702.173a, 702.188a. A fixed alternative price on the
        // proposed spell. Web-slinging also requires a tapped return.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some((name @ ("Web-slinging" | "Freerunning"), text)) = keyword.split_once(':')
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let (affected, cards, kind, price, return_to_hand) = if name == "Freerunning" {
                let affected = rec.get("Affected")?;
                let subtype = card_model::CreatureType::named(
                    affected
                        .strip_prefix("Card.")?
                        .strip_suffix("+YouCtrl+wasCast")?,
                )?;
                (
                    affected,
                    Selector::subtype_spells_cast_by_you(subtype),
                    AltKind::Freerunning,
                    text,
                    None,
                )
            } else {
                (
                    "Legendary.YouCtrl+wasCast+nonColorless",
                    Selector::colored_legends_cast_by_you(),
                    AltKind::WebSlinging,
                    text.strip_suffix(":Spell.Legendary+nonColorless")?,
                    Some(Cost::return_tapped_creature()),
                )
            };
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("AffectedZone", "Stack"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let mana = mana_cost(price).ok()??;
            if mana.has_x() || mana.symbols.is_empty() {
                return None;
            }
            let index = u16::try_from(self.granted.len()).ok()?;
            self.granted.push(AbilityDef::AlternativeCost(AltCost {
                kind,
                cost: Cost {
                    mana: Some(mana),
                    return_to_hand,
                    ..Cost::default()
                },
                only_if: None,
                own_mana: false,
            }));
            return Some(Break(AbilityDef::Static {
                affected: Affected::InZones {
                    zones: vec![AffectZone::Stack],
                    cards,
                },
                effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                only_if: None,
            }));
        }
        // CR 702.76a. Only the exact, unconditional subtype grant.
        if let Some(keyword) = rec.get("AddKeyword")
            && let Some(text) = keyword.strip_prefix("Prowl:")
        {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let affected = rec.get("Affected")?;
            let kind = card_model::CreatureType::named(affected.strip_suffix(".YouCtrl+wasCast")?)?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", affected),
                    ("AffectedZone", "Stack"),
                    ("AddKeyword", keyword),
                ],
            )?;
            let mana = mana_cost(text).ok()??;
            if mana.has_x() || mana.symbols.is_empty() {
                return None;
            }
            return Some(Break(AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Prowl(Some(kind)),
                cost: Cost {
                    mana: Some(mana),
                    ..Cost::default()
                },
                only_if: None,
                own_mana: false,
            })));
        }
        Some(Continue(()))
    }
}
