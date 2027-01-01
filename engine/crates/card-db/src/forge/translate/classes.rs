//! Translate Class level bars, their activation costs and the abilities
//! that become available at each level.

use super::{Given, Tx, mana_cost, require_fields};
use card_model::{
    AbilityDef, ActivationZone, Affected, AltCost, AltKind, Body, Condition, ContinuousEffect,
    Cost, Effect, Mode, Timing, Trigger,
};

impl<'a> Tx<'a> {
    // D-2225. Compile the graveyard keyword and independent casting
    // permission together. The player can also use printed sneak.
    fn class_graveyard_sneak(&mut self, first: &str, second: &str) -> Option<[AbilityDef; 2]> {
        let grant = self.sub(first)?;
        let keyword = grant.get("AddKeyword")?;
        let cost = keyword.strip_prefix("Sneak:")?;
        let mana = mana_cost(cost).ok()??;
        if mana.has_x() || mana.has_hybrid() || mana.has_phyrexian() || mana.symbols.is_empty() {
            return None;
        }
        require_fields(
            grant,
            &[
                ("Mode", "Continuous"),
                ("EffectZone", "Battlefield"),
                ("AffectedZone", "Graveyard"),
                ("Affected", "Creature.YouOwn"),
                ("AddKeyword", keyword),
                ("Secondary", "True"),
            ],
        )?;
        require_fields(
            self.sub(second)?,
            &[
                ("Mode", "Continuous"),
                ("EffectZone", "Battlefield"),
                ("AffectedZone", "Graveyard"),
                ("Affected", "Creature.YouCtrl"),
                ("MayPlay", "True"),
                ("ValidSA", "Spell.Sneak"),
                ("Secondary", "True"),
            ],
        )?;
        let cost_id = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::Sneak,
            cost: Cost {
                mana: Some(mana),
                return_to_hand: Some(Cost::return_unblocked_creature()),
                ..Default::default()
            },
            own_mana: false,
            only_if: None,
        }));
        Some([
            AbilityDef::graveyard_creature_grant(cost_id),
            AbilityDef::graveyard_sneak_permission(),
        ])
    }

    /// CR 717.2a. One activation and a conditional grant. A cross-zone
    /// grant must identify the affected zone before the layer walk.
    pub(super) fn class_bar(&mut self, text: &str, next: u8) -> Option<Vec<AbilityDef>> {
        let mut cross_zone = None;
        let mut parts = text.split(':');
        let (Some(level), Some(cost), Some(grants), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            self.block("kw:Class syntax");
            return None;
        };
        if !matches!((level, next), ("2", 2) | ("3", 3)) {
            self.block("kw:Class level");
            return None;
        }
        let mana = match mana_cost(cost) {
            Ok(Some(mana)) if !cost.trim().is_empty() && !mana.has_x() => mana,
            _ => {
                self.block("kw:Class cost");
                return None;
            }
        };
        let mut seen = Vec::new();
        let mut indices = Vec::new();
        for field in grants.split('|') {
            let Some((param, names)) = field.split_once('$') else {
                self.block("kw:Class grant");
                return None;
            };
            let param = param.trim();
            if seen.contains(&param) || names.split('&').any(|name| name.trim().is_empty()) {
                self.block("kw:Class duplicate or empty grant");
                return None;
            }
            seen.push(param);
            let kind = match param {
                "AddTrigger" => Given::Triggered,
                "AddStaticAbility" => Given::Static,
                "AddReplacementEffect" => Given::Replacement,
                _ => {
                    self.block(format!("kw:Class {param}"));
                    return None;
                }
            };
            if next == 3
                && param == "AddStaticAbility"
                && !grants.contains('|')
                && let Some((first, second)) = names.split_once('&')
                && self.records.iter().any(|(n, r)| {
                    n == first.trim()
                        && r.get("AddKeyword").is_some_and(|k| k.starts_with("Sneak:"))
                })
            {
                let Some(pair) = self.class_graveyard_sneak(first.trim(), second.trim()) else {
                    self.block("kw:Class graveyard sneak grant and permission");
                    return None;
                };
                cross_zone = Some(pair);
                continue;
            }
            for index in self.grant(kind, names, '&')? {
                if matches!(self.granted[index as usize],
                    AbilityDef::Triggered {when: Trigger::ClassLevelReached(n),..} if n != next)
                {
                    self.block("kw:Class mismatched level trigger");
                    return None;
                }
                indices.push(index);
            }
        }
        let mut abilities = vec![AbilityDef::Activated {
            cost: Cost {
                mana: Some(mana),
                ..Default::default()
            },
            timing: Timing::Sorcery,
            only_if: Some(Condition::ClassLevel {
                level: next - 1,
                at_least: false,
            }),
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect: Effect::SetClassLevel(next),
                groups: Vec::new(),
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }];
        if let Some(pair) = cross_zone {
            abilities.extend(pair);
        } else {
            abilities.push(AbilityDef::Static {
                affected: Affected::This,
                only_if: Some(Condition::ClassLevel {
                    level: next,
                    at_least: true,
                }),
                effects: vec![ContinuousEffect::GrantAbilities(indices)],
            });
        }
        Some(abilities)
    }
}
