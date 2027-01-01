//! Auras, Equipment and attachment changes.

use super::super::{Chain, Record, Tx, require_fields};
use card_model::{AbilityDef, Body, Effect, Mode, ObjFilter, ObjRef, TargetFilter, Trigger, Who};

impl<'a> Tx<'a> {
    /// CR 603.6a. The first record supplies the exact host. Separate
    /// instructions return Equipment before trying to attach it,
    /// whereas an Aura must enter attached (CR 303.4i, 701.3b).
    pub(super) fn graveyard_attachment(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if (!self.equipment && self.enchant != Some("Creature"))
            || self.granting != 0
            || self.in_effect
            || self.in_delayed
            || rec.get("TriggerZones") != Some("Graveyard")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        let entrant = rec.get("ValidCard")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", entrant),
                ("Execute", exec),
                ("TriggerZones", "Graveyard"),
                ("OptionalDecider", "You"),
            ],
        )?;
        let action = self.sub(exec)?;
        let effect = if self.equipment {
            let attach = action.get("SubAbility")?;
            require_fields(
                action,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Self"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("SubAbility", attach),
                ],
            )?;
            require_fields(
                self.sub(attach)?,
                &[("DB", "Attach"), ("Defined", "TriggeredCardLKICopy")],
            )?;
            if !self.oracle_says("then attach it to that creature") {
                return None;
            }
            Effect::return_equipment_to_entrant()
        } else {
            require_fields(
                action,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Self"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("AttachedTo", "TriggeredCardLKICopy"),
                ],
            )?;
            if !self.oracle_says("attached to that creature") {
                return None;
            }
            Effect::ReturnAuraOnEntrant
        };
        let filter = self.selector(entrant)?;
        if filter.controller != Who::You
            || filter.chosen.is_some()
            || !self.oracle_says("you may return ")
            || !self.oracle_says("from your graveyard to the battlefield")
        {
            return None;
        }
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::EntersWhileInGraveyard(ObjFilter::Matching(filter)),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::May(Box::new(effect)),
                }),
            },
        ))
    }

    /// D-793. One instruction targets any number of cards
    /// defined by the same restriction as its maximum count.
    pub(super) fn return_attachments(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if !matches!(self.enchant, Some("Creature" | "Creature.YouCtrl"))
            || self.granting != 0
            || self.in_delayed
            || self.in_effect
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", exec),
            ],
        )?;
        if !self
            .records
            .iter()
            .any(|(n, r)| n == exec && r.get("AttachedTo") == Some("Valid Creature.EnchantedBy"))
        {
            return None;
        }
        let action = self.sub(exec)?;
        let max = action.get("TargetMax")?;
        require_fields(
            action,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                (
                    "ValidTgts",
                    "Aura.CanEnchantEquippedBy+YouOwn,Equipment.CanEnchantEquippedBy+YouOwn",
                ),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("TgtZone", "Graveyard"),
                ("TargetUnique", "True"),
                ("AttachedTo", "Valid Creature.EnchantedBy"),
            ],
        )?;
        if self.svar(max)?
            != "Count$ValidGraveyard Aura.CanEnchantEquippedBy,Equipment.CanEnchantEquippedBy"
        {
            return None;
        }
        let mut chain = Chain::default();
        self.append_targets(&mut chain, TargetFilter::AttachableInGraveyard, 0, 1)?;
        chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: chain.targets,
                    groups: chain.groups,
                    effect: Effect::ReturnAttachedToHost,
                }),
            },
        ))
    }

    /// D-903. TriggeredObjectLKICopy is the former host. The
    /// current attachment can be completely different by resolution.
    pub(super) fn unattached(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if !self.equipment || self.granting != 0 || self.in_effect || self.in_delayed {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "Unattached"),
                ("ValidAttachment", "Card.Self"),
                ("ValidObject", "Permanent"),
                ("Execute", exec),
            ],
        )?;
        let action = self.sub(exec)?;
        let what = ObjRef::Triggering;
        let effect = match action.get("DB")? {
            "SacrificeAll" => {
                require_fields(
                    action,
                    &[
                        ("DB", "SacrificeAll"),
                        ("Defined", "TriggeredObjectLKICopy"),
                        ("Controller", "You"),
                    ],
                )?;
                Effect::SacrificeIt { what }
            }
            "Destroy" => {
                require_fields(
                    action,
                    &[("DB", "Destroy"), ("Defined", "TriggeredObjectLKICopy")],
                )?;
                Effect::Destroy { what }
            }
            _ => return None,
        };
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::BecomesUnattached,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect,
                }),
            },
        ))
    }
}
