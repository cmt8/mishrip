//! Which objects are affected and where the source is active.

use super::super::{Rd, TEXT_ONLY, Tx, only_ai_hints, require_fields, shape};
use super::ContinuousScope;
use card_model::{AffectZone, Affected, Selector, Who};

impl<'a> Tx<'a> {
    pub(super) fn continuous_scope(
        &mut self,
        rd: &Rd<'a>,
        animated: bool,
    ) -> Option<ContinuousScope> {
        let rec = rd.rec;
        // D-091: the zones the effect reaches (Forge's `AffectedZone$`, the
        // battlefield by default; `All` is every zone: "the same is true for … cards
        // you own that aren't on the battlefield").
        let zones: Option<Vec<AffectZone>> = match rd.get("AffectedZone") {
            None | Some("Battlefield") => None,
            Some(text) => {
                let mut zones = Vec::new();
                for z in text.split(',').map(str::trim) {
                    let more: &[AffectZone] = match z {
                        "All" => &AffectZone::ALL,
                        "Battlefield" => &[AffectZone::Battlefield],
                        "Stack" => &[AffectZone::Stack],
                        "Hand" => &[AffectZone::Hand],
                        "Graveyard" => &[AffectZone::Graveyard],
                        "Library" => &[AffectZone::Library],
                        "Exile" => &[AffectZone::Exile],
                        "Command" => &[AffectZone::Command],
                        other => {
                            self.block(format!("param:static Continuous.AffectedZone {other}"));
                            return None;
                        }
                    };
                    for z in more {
                        if !zones.contains(z) {
                            zones.push(*z);
                        }
                    }
                }
                zones.sort();
                Some(zones)
            }
        };
        let mut chosen_word = None;
        // D-668. A grant to this Equipment can refer to its own host.
        let attached_grant = self.equipment
            && !animated
            && !self.in_effect
            && self.granting == 0
            && zones.is_none()
            && rd.rec.get("AffectedDefined") == Some("Self")
            && rd.rec.get("Affected") == Some("Card.AttachedTo Creature")
            && rd.rec.get("AddTrigger").is_some();
        let affected = match (rd.get("AffectedDefined"), rd.get("Affected")) {
            (Some("Self"), Some("Card.AttachedTo Creature")) if attached_grant => {
                Some(Affected::This)
            }
            (
                None,
                Some(
                    "Creature.PairedWith,Creature.Self+Paired"
                    | "Creature.PairedWith,Card.Self+Paired",
                ),
            ) if !animated
                && !self.in_effect
                && self.granting == 0
                && zones.is_none()
                && self.face.keywords.iter().any(|k| k == "Soulbond")
                && rec.params.iter().all(|(k, _)| {
                    TEXT_ONLY.contains(&k.as_str())
                        || matches!(
                            k.as_str(),
                            "Mode"
                                | "Affected"
                                | "AddPower"
                                | "AddToughness"
                                | "AddKeyword"
                                | "AddTrigger"
                                | "AddAbility"
                                | "AddSVar"
                        )
                }) =>
            {
                Some(Affected::Pair)
            }
            (Some("Self"), Some(f))
                if zones.is_none()
                    && !self.in_effect
                    && self.granting == 0
                    && let Some(word) = f.strip_prefix("Card.ChosenMode") =>
            {
                let Some(word) = card_model::ChoiceWord::new(word) else {
                    self.block("entry words:invalid reference");
                    return None;
                };
                chosen_word = Some(word);
                Some(Affected::This)
            }
            (None, Some("Card.Self")) | (Some("Self"), None | Some("Card.Self")) => {
                Some(Affected::This)
            }
            (None | Some("Self"), Some(f))
                if !self.in_effect
                    && zones.is_none()
                    && !f.contains(',')
                    && let Some(props) = f.strip_prefix("Card.Self+") =>
            {
                self.qualified(false, &format!("Card.{props}"))
            }
            (Some("Self"), Some("Card.IsMonstrous"))
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && zones.is_none()
                    && self.permanent() =>
            {
                Some(Affected::This)
            }
            (Some("Self"), Some("Card.IsRenowned"))
                if !animated && !self.in_effect && self.granting == 0 && zones.is_none() =>
            {
                self.qualified(false, "Card.IsRenowned")
            }
            (Some("Self"), Some("Card.wasCast"))
                if !animated
                    && !self.in_effect
                    && self.granting == 0
                    && zones.is_none()
                    && rec.get("AddKeyword").is_some()
                    && rec.params.iter().all(|(k, _)| {
                        TEXT_ONLY.contains(&k.as_str())
                            || matches!(
                                k.as_str(),
                                "Mode" | "AffectedDefined" | "Affected" | "AddKeyword"
                            )
                    }) =>
            {
                Some(Affected::Qualified {
                    host: false,
                    filter: Selector::was_cast(),
                    attachment: None,
                })
            }
            (Some("Self"), Some(f)) => self.qualified(false, f),
            // CR 301.5f, 303.4m: "equipped" / "enchanted" mean the host.
            // A filter repeating what the source can attach to adds nothing.
            (Some("AttachedBy Self"), Some("Creature"))
                if self.equipment && only_ai_hints(rec) && rec.get("AddSVar").is_some() =>
            {
                Some(Affected::Enchanted)
            }
            // CR 301.5f. The same host can be named by
            // the Equipment's own attachment relationship.
            (None, Some("Creature.EquippedBy"))
                if self.equipment
                    && !self.in_effect
                    && !animated
                    && self.granting == 0
                    && zones.is_none() =>
            {
                Some(Affected::Enchanted)
            }
            (Some("Equipped"), again) if self.equipment => match again {
                None | Some("Creature") => Some(Affected::Enchanted),
                Some(f) => self.qualified(true, f),
            },
            (Some("Enchanted" | "AttachedBy Self"), again) if self.enchant.is_some() => match again
            {
                None => Some(Affected::Enchanted),
                Some(f) if self.enchant == Some(f) => Some(Affected::Enchanted),
                Some(f) => self.qualified(true, f),
            },
            (Some("Enchanted"), _) => {
                self.block("static:Enchanted-without-Enchant");
                None
            }
            (Some(other), _) => {
                self.block(format!("static:AffectedDefined {other}"));
                None
            }
            // D-207. A final EnchantedBy property identifies
            // the source Aura's own host. Preserve additional
            // restrictions on the rest of that single selector.
            (None, Some(f))
                if zones.is_none()
                    && self.enchant.is_some()
                    && !f.contains(',')
                    && let Some((base, "EnchantedBy")) = f.rsplit_once(['.', '+']) =>
            {
                if self.enchant == Some(base) {
                    Some(Affected::Enchanted)
                } else {
                    self.qualified(true, base)
                }
            }
            (None, Some(f))
                if zones.is_none()
                    && !self.in_effect
                    && let Some(base) = f.strip_suffix(".AttachedTo Permanent.YouCtrl")
                    && !base.contains(',') =>
            {
                let mut sel = self.permanent_selector(base)?;
                if sel.attachment.is_some() {
                    self.block("filter:multiple attachment relationships");
                    return None;
                }
                sel.attachment = Some(card_model::AttachmentFilter::OnPermanent(Who::You));
                Some(Affected::All(sel))
            }
            (None, Some("Creature.attacking EnchantedPlayer"))
                if zones.is_none()
                    && !self.in_effect
                    && !animated
                    && matches!(
                        self.enchant,
                        Some("Player" | "Opponent" | "Player.Opponent")
                    )
                    && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield")) =>
            {
                let mut s = self.selector("Creature")?;
                s.combat_relation = Some(card_model::CombatRelation::AttackingEnchantedPlayer);
                Some(Affected::All(s))
            }
            (None, Some("Creature.attacking Opponent")) if zones.is_none() && !self.in_effect => {
                let mut s = self.selector("Creature")?;
                s.combat_relation = Some(card_model::CombatRelation::AttackingOpponent);
                Some(Affected::All(s))
            }
            (None, Some(f))
                if zones.is_none()
                    && !animated
                    && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
                    && let Some(filter) = self.enchanted_controller(f) =>
            {
                Some(Affected::All(filter))
            }
            // D-2420. A resolving effect can restrict blockers by
            // mana value until end of turn. The selection is live,
            // including creatures that enter later (CR 611.2c).
            (None, Some(parity @ ("Creature.cmcOdd" | "Creature.cmcEven")))
                if self.in_effect
                    && !animated
                    && zones.is_none()
                    && require_fields(
                        rec,
                        &[
                            ("Mode", "Continuous"),
                            ("AffectedZone", "Battlefield"),
                            ("Affected", parity),
                            ("AddHiddenKeyword", "CARDNAME can't block."),
                        ],
                    )
                    .is_some() =>
            {
                let mut sel = self.selector("Creature")?;
                sel.mana_test = Some(if parity == "Creature.cmcOdd" {
                    card_model::ManaTest::OddValue
                } else {
                    card_model::ManaTest::EvenValue
                });
                Some(Affected::All(sel))
            }
            (None, Some("Creature.IsRemembered"))
                if self.in_effect
                    && !animated
                    && zones.is_none()
                    && require_fields(
                        rec,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", "Creature.IsRemembered"),
                            ("Goad", "True"),
                        ],
                    )
                    .is_some() =>
            {
                Some(Affected::Remembered)
            }
            // CR 613.1f–g. Read the ability set only in the
            // power/toughness layer, after grants and losses.
            (None, Some(f))
                if zones.is_none()
                    && !self.in_effect
                    && !animated
                    && self.granting == 0
                    && let Some(filter) = Self::mana_creature_filter(f)
                    && let Some(power) = rec.get("AddPower")
                    && let Some(toughness) = rec.get("AddToughness")
                    && require_fields(
                        rec,
                        &[
                            ("Mode", "Continuous"),
                            ("Affected", f),
                            ("AddPower", power),
                            ("AddToughness", toughness),
                        ],
                    )
                    .is_some() =>
            {
                Some(Affected::All(filter))
            }
            (None, Some(f)) if zones.is_none() => self
                .other_creature_anthem(rec, f)
                .or_else(|| self.affected_permanents(f))
                .map(Affected::All),
            (None, Some(f)) => self.selector(f).map(Affected::All),
            // A characteristic-defining ability is about its own card.
            (None, None) if rd.rec.get("CharacteristicDefining").is_some() => Some(Affected::This),
            (None, None) => {
                self.block("static:no-Affected");
                None
            }
        };
        // Where the ability works: on the battlefield (Forge's default), or — for
        // what an effect object carries — the command zone.
        let mut from_graveyard = false;
        if rd.rec.get("CharacteristicDefining").is_none() {
            match rd.get("EffectZone") {
                None | Some("Battlefield") => {}
                Some("Command") if self.in_effect => {}
                // "As long as this card is in your graveyard, …" (CR 113.6b).
                Some("Graveyard") if !self.in_effect && self.granting == 0 => {
                    from_graveyard = true;
                }
                Some(z) => {
                    self.block(format!("static:works from {}", shape(z)));
                    return None;
                }
            }
        }

        Some(ContinuousScope {
            zones,
            affected,
            chosen_word,
            attached_grant,
            from_graveyard,
        })
    }
    /// D-125: `AffectedDefined$` names a single permanent. `Affected$` filters just
    /// that permanent. Keep attachment tests local to the layer walk, which can see
    /// the subtypes of the other permanents (CR 301.5a, 303.4b).
    fn qualified(&mut self, host: bool, text: &str) -> Option<Affected> {
        use card_model::AttachmentTest;
        // A trailing property in one alternative. Don't strip a property from a
        // comma-separated list: it would then be tested on *all* the alternatives.
        let (text, attachment) = if text.contains(',') {
            (text, None)
        } else if let Some(base) = text.strip_suffix(".EnchantedBy Aura.Other") {
            (base, Some(AttachmentTest::OtherAura))
        } else {
            match text.rsplit_once(['.', '+']) {
                Some((base, "equipped")) => (base, Some(AttachmentTest::Equipment)),
                Some((base, "enchanted")) => (base, Some(AttachmentTest::Aura)),
                _ => (text, None),
            }
        };
        let filter = self.selector(text)?;
        if attachment.is_some() && filter.attachment.is_some() {
            self.block("filter:multiple attachment relationships");
            return None;
        }
        // The engine uses two positive flags for an OR. A single Forge alternative
        // would require both, so don't weaken it to either role.
        if filter.attacking == Some(true) && filter.blocking == Some(true) {
            self.block("static:attacking and blocking together");
            return None;
        }
        if filter.looks_at_pt() {
            self.block("static:qualified by power or toughness");
            return None;
        }
        Some(Affected::Qualified {
            host,
            filter,
            attachment,
        })
    }
}
