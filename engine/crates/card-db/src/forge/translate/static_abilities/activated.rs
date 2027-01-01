//! Activated abilities gained from other cards and linked objects.

use super::super::{Rd, TEXT_ONLY, Tx, card_type};
use card_model::{AbilityDef, Affected, ContinuousEffect, Selector, Who};

impl<'a> Tx<'a> {
    pub(super) fn gain_library_activations(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        self.rule_works_here(rd, "GainsAbilitiesOf")?;
        rd.get("GainsAbilitiesOfZones");
        rd.get("AffectedDefined");
        let kinds = rd.get("TopCardOfLibraryIs").unwrap_or("");
        let donors = kinds
            .split(',')
            .map(|kind| format!("{kind}.TopLibrary+YouCtrl"))
            .collect::<Vec<_>>()
            .join(",");
        let revealed = self.face.statics.iter().any(|s| {
            s.get("Mode") == Some("Continuous")
                && s.get("Affected") == Some("Card.TopLibrary+YouCtrl")
                && s.get("AffectedZone") == Some("Library")
                && s.get("MayLookAt") == Some("Player")
                && s.params.iter().all(|(k, _)| {
                    matches!(
                        k.as_str(),
                        "Mode" | "Affected" | "AffectedZone" | "MayLookAt" | "EffectZone"
                    ) || TEXT_ONLY.contains(&k.as_str())
                })
        });
        if !revealed
            || kinds
                .split(',')
                .any(|k| k.is_empty() || !k.chars().all(char::is_alphabetic))
            || rd.get("GainsAbilitiesOf") != Some(donors.as_str())
        {
            self.block("static:need matching revealed library top");
            return None;
        }
        let from = self.card_selector(kinds)?;
        Some(AbilityDef::Static {
            affected: Affected::This,
            effects: vec![ContinuousEffect::GainTopActivated(Box::new(from))],
            only_if: None,
        })
    }

    pub(super) fn gain_imprint_activations(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        self.rule_works_here(rd, "GainsAbilitiesOf")?;
        rd.get("AffectedDefined");
        rd.get("GainsAbilitiesOf");
        rd.get("GainsAbilitiesOfZones");
        Some(AbilityDef::Static {
            affected: Affected::This,
            effects: vec![ContinuousEffect::GainLinkedActivated(Box::new(
                self.card_selector("Card")?,
            ))],
            only_if: None,
        })
    }

    pub(super) fn gain_graveyard_activations(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        self.rule_works_here(rd, "GainsAbilitiesOf")?;
        rd.get("GainsAbilitiesOfZones");
        let kind = rd
            .get("GainsAbilitiesOf")?
            .strip_suffix(".ExiledWithSource")?;
        let affected = self.affected(rd.get("Affected")?)?;
        if !matches!(affected, Affected::All(_))
            || card_type(kind).is_none()
            || self
                .face
                .abilities
                .iter()
                .chain(self.records.iter().map(|(_, r)| r))
                .filter(|r| {
                    r.get("Destination") == Some("Exile")
                        && r.get("Origin") == Some("Graveyard")
                        && r.get("ValidTgts").is_some()
                        && r.head().is_some_and(|(_, api)| api == "ChangeZone")
                })
                .count()
                != 1
        {
            self.block("static:need one linked graveyard exile");
            return None;
        }
        let from = self.card_selector(kind)?;
        Some(AbilityDef::Static {
            affected,
            effects: vec![ContinuousEffect::GainLinkedActivated(Box::new(from))],
            only_if: None,
        })
    }

    /// CR 113.2c. Read activated abilities from matching permanents
    /// or public graveyards. All tests use values settled by layer 5.
    pub(super) fn gain_activated(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("AffectedDefined");
        self.rule_works_here(rd, "GainsAbilitiesOf")?;
        let graveyards = rd.get("GainsAbilitiesOfZones") == Some("Graveyard");
        let (nonmana, loyalty_only) = match rd.get("GainsValidAbilities") {
            None | Some("Activated") => (false, false),
            Some("Activated.!ManaAbility") => (true, false),
            Some("Activated.Loyalty") if !graveyards => (false, true),
            _ => {
                self.block("static:GainsValidAbilities");
                return None;
            }
        };
        let any_color = match rd.get("ManaConversion") {
            None => false,
            Some("AnyType->AnyColor") if !graveyards && !nonmana && !loyalty_only => true,
            _ => {
                self.block("static:GainsAbilitiesOf mana conversion");
                return None;
            }
        };
        let text = rd.get("GainsAbilitiesOf")?;
        let other = text.strip_suffix("+!sharesNameWith Self");
        let different_name = other.is_some();
        let from = if graveyards {
            self.card_selector(text)?
        } else {
            self.selector(other.unwrap_or(text))?
        };
        if from
            != (Selector {
                types: from.types.clone(),
                supertypes: from.supertypes.clone(),
                subtypes: from.subtypes.clone(),
                controller: from.controller,
                owner: from.owner,
                other: from.other,
                counters: from.counters.clone(),
                ..Selector::default()
            })
            || (graveyards
                && (!matches!(from.controller, Who::Any | Who::You)
                    || from.owner != Who::Any
                    || from.other
                    || !from.counters.is_empty()))
        {
            self.block("static:GainsAbilitiesOf filter");
            return None;
        }
        Some(AbilityDef::Static {
            affected: Affected::This,
            effects: vec![ContinuousEffect::GainActivated {
                from: Box::new(from),
                different_name,
                nonmana,
                loyalty_only,
                graveyards,
                any_color,
            }],
            only_if: None,
        })
    }
}
