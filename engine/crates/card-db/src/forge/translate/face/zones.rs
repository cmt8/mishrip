//! Abilities that change zones or grant permission in another zone.

use super::super::{Tx, mana_cost};
use super::PrintedFace;
use card_model::{AbilityDef, ActivationZone, Body, Effect, Mode, Timing};

impl PrintedFace {
    pub(super) fn zone_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        if k == "Soulbond" {
            if face.types.iter().any(|t| t == "Creature") {
                self.abilities.push((0, card_model::soulbond_trigger(true)));
                self.abilities
                    .push((0, card_model::soulbond_trigger(false)));
            } else {
                tx.block("kw:Soulbond needs a creature");
            }
            return true;
        }
        if k == "Jump-start" {
            if tx.permanent() {
                tx.block("kw:Jump-start needs an instant or sorcery");
            } else {
                self.abilities.push((usize::MAX, AbilityDef::JumpStart));
            }
            return true;
        }
        if k == "Aftermath" {
            self.abilities.push((0, AbilityDef::Aftermath));
            return true;
        }
        if k == "Cipher" {
            if tx.permanent() {
                tx.block("kw:Cipher card type");
            } else {
                let trigger = tx.granted.len() as u16;
                tx.granted.push(card_model::cipher_trigger());
                self.abilities
                    .push((usize::MAX, AbilityDef::Cipher { trigger }));
            }
            return true;
        }
        if k == "Paradigm" {
            if tx.permanent() {
                tx.block("kw:Paradigm card type");
            } else {
                let trigger = tx.granted.len() as u16;
                tx.granted.push(card_model::paradigm_trigger());
                self.abilities.push((0, AbilityDef::Paradigm { trigger }));
            }
            return true;
        }
        if k == "Rebound" {
            if tx.permanent() {
                tx.block("kw:Rebound card type");
            } else {
                let upkeep = tx.granted.len() as u16;
                tx.granted.push(card_model::rebound_upkeep());
                self.abilities.push((0, AbilityDef::Rebound { upkeep }));
            }
            return true;
        }
        // CR 702.128–129, 702.141. Use the printed card's front face as the
        // original, even if its exile as a cost was replaced.
        if let Some((name @ ("Eternalize" | "Embalm"), text)) = k.split_once(':') {
            let mana = text.strip_suffix(" Discard<1/Card>").unwrap_or(text);
            if face.types.iter().any(|t| t == "Creature")
                && let Ok(Some(m)) = mana_cost(mana)
                && !m.symbols.is_empty()
                && !m.has_x()
                && let Some(mut cost) = tx.cost(text)
            {
                cost.exile_self = true;
                let effect = if name == "Embalm" {
                    Effect::Embalm
                } else {
                    Effect::Eternalize
                };
                self.abilities.push((
                    0,
                    AbilityDef::Activated {
                        cost,
                        timing: Timing::Sorcery,
                        only_if: None,
                        body: Body::Effect(Mode {
                            targets: Vec::new(),
                            groups: Vec::new(),
                            effect,
                        }),
                        from: ActivationZone::Graveyard,
                        cycling: false,
                        equip: false,
                        reduce: None,
                        limit: None,
                    },
                ));
            } else {
                tx.block(format!("kw:{name} card type or cost"));
            }
            return true;
        }
        if let Some(text) = k.strip_prefix("Encore:") {
            if face.types.iter().any(|t| t == "Creature")
                && let Ok(Some(mana)) = mana_cost(text)
                && !mana.symbols.is_empty()
                && !mana.has_x()
            {
                self.abilities.push((0, tx.encore(mana)));
            } else {
                tx.block("kw:Encore card type or cost");
            }
            return true;
        }
        if let Some(text) = k.strip_prefix("Unearth:") {
            if !tx.permanent() || face.types.iter().any(|t| t == "Aura") {
                tx.block("kw:Unearth card type");
            } else if let Some(a) = tx.unearth(text) {
                self.abilities.push((0, a));
            }
            return true;
        }
        false
    }
}
