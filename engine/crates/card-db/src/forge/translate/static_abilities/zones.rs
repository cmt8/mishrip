//! Check what can apply in each destination zone and bind the selection to those zones.

use super::super::{Hidden, Rd, Tx};
use super::reaches_other_zones;
use card_model::{
    AbilityDef, ActivationZone, AffectZone, Affected, AltCost, AltKind, CardType, Condition,
    ContinuousEffect, Keyword, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn continuous_zones(
        &mut self,
        rd: &Rd<'a>,
        mut affected: Affected,
        zones: Option<Vec<AffectZone>>,
        effects: &[ContinuousEffect],
        rules: &[Hidden],
        only_if: &Option<Condition>,
    ) -> Option<Affected> {
        let elsewhere = reaches_other_zones(zones.as_deref());
        // D-091: an effect that reaches other zones: what it does there is a type, a
        // color or a keyword, or a graveyard ability (flashback, unearth).
        if let Some(zones) = zones {
            let Affected::All(filter) = &affected else {
                self.block("AffectedZone:about one object");
                return None;
            };
            // Off the battlefield the filter is about cards: `Permanent` is a
            // permanent card (CR 110.4a), not an instant or sorcery.
            // CR 702.61a. A grant to instant/sorcery
            // spells functions only on the stack. Nothing
            // carries over to a permanent or affects the cost.
            // Keep YouCtrl relative to the spell's controller.
            let stack_split = zones == [AffectZone::Stack]
                && !filter.types.is_empty()
                && filter
                    .types
                    .iter()
                    .all(|t| matches!(t, CardType::Instant | CardType::Sorcery))
                && matches!(effects, [ContinuousEffect::AddKeywords(ks)]
                            if ks.as_slice() == [Keyword::SplitSecond]);
            // A card's owner and a spell's controller can differ.
            // Preserve YouOwn through the move to the stack.
            let stack_flash = zones.contains(&AffectZone::Stack)
                && !zones.contains(&AffectZone::Battlefield)
                && matches!(effects, [ContinuousEffect::AddKeywords(ks)]
                            if ks.as_slice() == [Keyword::Flash]);
            let cards = if stack_split || stack_flash {
                filter.clone()
            } else {
                let mut cards = self.card_selector(rd.get("Affected").unwrap_or("Card"))?;
                // D-1765. An explicit all-zone ownership test differs
                // from controlling spells and owning cards elsewhere.
                if AffectZone::all(&zones) && filter.owner != Who::Any {
                    cards.owner = filter.owner;
                    cards.controller = filter.controller;
                }
                cards
            };
            if !rules.is_empty() {
                self.block("AffectedZone:a rule off the battlefield");
                return None;
            }
            // CR 400.7b, 611.3d: a static ability that gives a permanent spell an ability
            // that works on the battlefield keeps giving it to the permanent the spell
            // becomes; that memory isn't built. Flash only
            // functions where casting can begin (CR 702.8a).
            if !stack_split
                && !stack_flash
                && zones.contains(&AffectZone::Stack)
                && !zones.contains(&AffectZone::Battlefield)
                && effects
                    .iter()
                    .any(|e| matches!(e, ContinuousEffect::AddKeywords(_)))
            {
                self.block("AffectedZone:keywords given to spells (CR 400.7b)");
                return None;
            }
            // D-1424. The cast preview applies these additions
            // to the spell on the stack. D-091 still requires
            // matching origin zones for other type changes.
            let permanent_spells = zones.len() == 2
                && zones.contains(&AffectZone::Battlefield)
                && zones.contains(&AffectZone::Stack)
                && matches!(
                    rd.rec.get("Affected"),
                    Some(
                        "Permanent.nonLand"
                            | "Permanent.nonLand+YouCtrl"
                            | "Permanent.nonLand+OppCtrl"
                    )
                )
                && matches!(effects,
                            [ContinuousEffect::AddTypes { card_types, subtypes, land_types }]
                            if matches!(card_types.as_slice(), [CardType::Enchantment | CardType::Artifact])
                                && subtypes.is_empty() && land_types.is_empty());
            if !stack_split
                && !permanent_spells
                && zones.contains(&AffectZone::Stack)
                && [
                    AffectZone::Hand,
                    AffectZone::Graveyard,
                    AffectZone::Library,
                    AffectZone::Exile,
                    AffectZone::Command,
                ]
                .iter()
                .any(|z| !zones.contains(z))
            {
                self.block("AffectedZone:spells but not the cards they are cast from (CR 601.2f)");
                return None;
            }
            if elsewhere {
                for e in effects {
                    let what = match e {
                        ContinuousEffect::AddTypes { .. }
                        | ContinuousEffect::AddChosenType
                        | ContinuousEffect::AddAllCreatureTypes
                        | ContinuousEffect::AddChosenColor
                        | ContinuousEffect::SetColors(_)
                        | ContinuousEffect::AddKeywords(_) => None,
                        // D-1761. The two parts together set creature
                        // types even on a spell or an uncast card.
                        ContinuousEffect::LoseCreatureTypes
                            if effects
                                == [
                                    ContinuousEffect::LoseCreatureTypes,
                                    ContinuousEffect::AddChosenType,
                                ]
                                && cards.types == [CardType::Creature] =>
                        {
                            None
                        }
                        ContinuousEffect::GrantAbilities(idx)
                            if idx.iter().all(|i| {
                                match self.granted.get(*i as usize) {
                                    Some(AbilityDef::AlternativeCost(_)) => true,
                                    Some(grant) if grant.is_ninjutsu() => {
                                        cards.types == [CardType::Creature]
                                            && zones == [AffectZone::Hand]
                                    }
                                    // Limit unearth grants to creature cards. An
                                    // instant or sorcery can't enter as a permanent.
                                    Some(AbilityDef::Activated {
                                        from: ActivationZone::Graveyard,
                                        ..
                                    }) => {
                                        cards.types == [CardType::Creature]
                                            && zones == [AffectZone::Graveyard]
                                    }
                                    _ => false,
                                }
                            }) =>
                        {
                            None
                        }
                        ContinuousEffect::GrantAbilities(_) => Some("abilities"),
                        ContinuousEffect::AddColors(_) => Some("additional colors"),
                        ContinuousEffect::GainControl => Some("control"),
                        ContinuousEffect::LoseAllAbilities
                        | ContinuousEffect::LoseKeywords(_)
                        | ContinuousEffect::LoseLandwalk
                        | ContinuousEffect::CantHaveKeywords(_)
                        | ContinuousEffect::SetTypes { .. }
                        | ContinuousEffect::RemoveSubtypes(_)
                        | ContinuousEffect::SetChosenLandType
                        | ContinuousEffect::SetLandTypes(_)
                        | ContinuousEffect::LoseCreatureTypes
                        | ContinuousEffect::LoseSnow
                        | ContinuousEffect::RemoveTypes(_) => Some("losing"),
                        _ => Some("power and toughness"),
                    };
                    if let Some(what) = what {
                        self.block(format!("AffectedZone:{what} off the battlefield"));
                        return None;
                    }
                }
                // D-377. The active player is a turn fact available
                // during both an ordinary and a proposed-face layer walk.
                // D-1475. Match the actual granted alternative
                // cost. Do not admit other conditional effects.
                let graveyard_turn = matches!(only_if, Some(Condition::YourTurn))
                    && zones == [AffectZone::Graveyard]
                    && match effects {
                        [ContinuousEffect::AddKeywords(ks)] => ks.as_slice() == [Keyword::Retrace],
                        [ContinuousEffect::GrantAbilities(ids)] => {
                            !ids.is_empty()
                                && ids.iter().all(|&i| {
                                    matches!(
                                        self.granted.get(i as usize),
                                        Some(AbilityDef::AlternativeCost(AltCost {
                                            kind: AltKind::Flashback,
                                            ..
                                        }))
                                    )
                                })
                        }
                        _ => false,
                    };
                if only_if.is_some() && !graveyard_turn {
                    self.block("AffectedZone:as long as");
                    return None;
                }
            }
            affected = Affected::InZones { cards, zones };
        }

        Some(affected)
    }
}
