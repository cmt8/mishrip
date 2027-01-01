//! Check Equipment, Aura and recipient restrictions on attachment instructions.

use super::{Alt, Chain, Rd, Tx};
use card_model::{
    AbilityDef, ActivationZone, AttachmentFilter, Body, CardType, Effect, Mode, ObjRef, Selector,
    TargetFilter, Timing, Who,
};

impl<'a> Tx<'a> {
    /// CR 701.3 (D-114): Forge's `AttachEffect` — attach `Object$` (by default the card
    /// itself) to what `Defined$` names or, without it, to the target of `ValidTgts$`
    /// (`Defined$` wins: then the record's own targets are what `Object$ Targeted` names).
    /// `Optional$`: "you may attach" (asked of the ability's controller). D-1034
    /// permits one Equipment chosen as it resolves. Other `Choices$`, player
    /// choices, alternate choosers and remembered attachments remain blockers.
    pub(super) fn attach(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        targets_before: usize,
    ) -> Option<Effect> {
        if let Some(pool @ ("Equipment.Attached" | "Equipment.YouCtrl")) = rd.rec.get("Choices")
            && rd.rec.get("ValidTgts").is_none()
            && rd.rec.get("Object").is_none()
        {
            let from_source = pool == "Equipment.Attached";
            let host = rd.rec.get("Defined");
            if from_source
                && (!self.permanent()
                    || self.in_spell
                    || self.in_effect
                    || self.in_trigger
                    || self.from_zone != ActivationZone::Battlefield
                    || host != Some("Targeted"))
            {
                self.block(
                    "Attach:source Equipment requires a battlefield activation and a target",
                );
                return None;
            }
            let to = match host {
                Some("Targeted" | "ParentTarget" | "Self") => {
                    self.permanent_ref(rd, chain, triggered)?
                }
                Some("Remembered") if chain.noted_at == Some("Battlefield") => {
                    self.object(rd, chain, triggered)?
                }
                _ => {
                    self.block("Attach:unsupported chosen Equipment host");
                    return None;
                }
            };
            let optional = match rd.get("Optional") {
                None => false,
                Some("True") => true,
                _ => {
                    self.block("Attach:unsupported Equipment option");
                    return None;
                }
            };
            rd.get("Choices");
            rd.get("ChoiceTitle");
            return Some(Effect::AttachOneEquipment {
                to,
                from_source,
                optional,
            });
        }
        for k in [
            "Choices",
            "ChoiceZone",
            "ChoiceTitle",
            "Chooser",
            "Move",
            "PlayerChoices",
            "RememberAttached",
        ] {
            if rd.rec.get(k).is_some() {
                self.block(format!("Attach:{k}"));
                return None;
            }
        }
        let own = if rd.rec.get("ValidTgts").is_some() {
            Some(self.target_slots(rd, chain, false)?)
        } else {
            None
        };
        // An "up to one" or a single target: one slot.
        if own.is_some() && chain.targets.len() != targets_before + 1 {
            self.block("targets:several for Attach");
            return None;
        }
        // D-2822. A target of the preceding bonus, or a host
        // chosen by subtype during resolution. Neither targets gear.
        if own.is_none()
            && self.in_spell
            && !triggered
            && rd.rec.get("Object") == Some("Valid Equipment.YouCtrl")
            && rd.rec.get("Optional") == Some("True")
            && rd.rec.get("Defined").is_some()
            && rd.rec.get("SubAbility").is_none()
        {
            let host = rd.get("Defined")?;
            rd.get("Object");
            rd.get("Optional");
            if host == "ParentTarget.attacking"
                && chain.targets == [TargetFilter::Creature]
                && chain.groups.is_empty()
                && chain.target_moved.is_none()
                && matches!(
                    chain.effects.as_slice(),
                    [Effect::Apply {
                        what: ObjRef::Target(0),
                        ..
                    }]
                )
            {
                return Some(Effect::If {
                    test: card_model::Condition::Is {
                        what: ObjRef::Target(0),
                        negated: false,
                        matches: vec![Selector {
                            attacking: Some(true),
                            ..Default::default()
                        }],
                    },
                    then: Box::new(Effect::AttachAny {
                        target: 0,
                        auras: false,
                        equipment: true,
                    }),
                });
            }
            if chain.targets.is_empty()
                && let Some(filter) = host.strip_prefix("Valid ")
                && filter
                    .strip_suffix(".YouCtrl")
                    .is_some_and(card_model::is_creature_type)
            {
                return Some(Effect::AttachEquipmentToChosen(
                    self.permanent_selector(filter)?,
                ));
            }
            self.block("Attach:unsupported prior target or creature type");
            return None;
        }
        // D-573. One target, then a subset chosen on resolution.
        if let Some(objects) = rd.rec.get("Object").and_then(|x| x.strip_prefix("Valid "))
            && rd.rec.get("Defined") == Some("Targeted")
            && rd.rec.get("Optional") == Some("True")
            && matches!(
                rd.rec.get("ValidTgts"),
                Some(
                    "Permanent,Player"
                        | "Player,Permanent"
                        | "Permanent"
                        | "Creature"
                        | "Creature.YouCtrl"
                )
            )
            && rd.rec.get("TargetMin").unwrap_or("1") == "1"
            && targets_before == 0
            && let Some(target) = own
        {
            let (mut auras, mut equipment) = (false, false);
            for kind in objects.split(',').map(str::trim) {
                match kind {
                    "Aura.YouCtrl" if !auras => auras = true,
                    "Equipment.YouCtrl" if !equipment => equipment = true,
                    _ => {
                        self.block("Attach:unsupported attachment group");
                        return None;
                    }
                }
            }
            rd.get("Defined");
            rd.get("Object");
            rd.get("Optional");
            return Some(Effect::AttachAny {
                target,
                auras,
                equipment,
            });
        }
        let defined = rd.rec.get("Defined").is_some();
        let to = match own {
            _ if defined => self.attach_ref(rd, "Defined", chain, triggered, own)?,
            Some(slot) => ObjRef::Target(slot),
            None => {
                self.block("Attach:nothing to attach to");
                return None;
            }
        };
        let what = match rd.rec.get("Object") {
            None | Some("Self") => {
                rd.get("Object");
                ObjRef::This
            }
            Some(_) => self.attach_ref(rd, "Object", chain, triggered, own)?,
        };
        // The event's object of "when this enters" is this permanent.
        let this = |r: ObjRef| match r {
            ObjRef::Triggering if triggered && self.trig.it_is_this => ObjRef::This,
            r => r,
        };
        let (what, to) = (this(what), this(to));
        // Each target is what is attached or what it is attached to.
        if let Some(slot) = own
            && what != ObjRef::Target(slot)
            && to != ObjRef::Target(slot)
        {
            self.block("Attach:a target neither attached nor attached to");
            return None;
        }
        if what == to {
            self.block("Attach:to itself");
            return None;
        }
        let e = if what == ObjRef::This {
            Effect::AttachThis { to }
        } else {
            Effect::Attach { what, to }
        };
        // Forge tests `Optional$` for presence (the chooser may decline).
        Some(if rd.get("Optional").is_some() {
            Effect::May(Box::new(e))
        } else {
            e
        })
    }

    /// CR 702.6. Printed and granted equip activations use the
    /// same target, timing and attachment constraints.
    pub(super) fn equip_ability(
        &mut self,
        cost_text: &str,
        valid: Option<&str>,
    ) -> Option<AbilityDef> {
        let walker = valid == Some("Planeswalker.YouCtrl");
        let target = match valid {
            None | Some("Planeswalker.YouCtrl") => TargetFilter::Permanent(vec![Selector {
                types: vec![if walker {
                    CardType::Planeswalker
                } else {
                    CardType::Creature
                }],
                controller: Who::You,
                ..Selector::default()
            }]),
            Some(v) => self.equip_target(v)?,
        };
        Some(AbilityDef::Activated {
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: true,
            reduce: None,
            limit: None,
            cost: self.cost(cost_text)?,
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: vec![target],
                effect: if walker {
                    Effect::EquipPlaneswalker
                } else {
                    Effect::AttachThis {
                        to: ObjRef::Target(0),
                    }
                },
                groups: Vec::new(),
            }),
        })
    }

    /// The target of "equip [quality] creature" (CR 702.6c): a creature *you control* with the
    /// quality — Forge's `Wizard.YouCtrl` is a Wizard creature. Equip planeswalker
    /// has its own instruction (CR 702.6e). No other card type is a quality here.
    fn equip_target(&mut self, valid: &str) -> Option<TargetFilter> {
        let before = self.blockers.len();
        let alts = self.alts(valid);
        let Some(alts) = alts else {
            self.explained(before, "kw:Equip quality");
            return None;
        };
        let mut sels = Vec::new();
        for a in alts {
            let Alt::Sel(mut s) = a else {
                self.block("kw:Equip quality");
                return None;
            };
            if s.types.contains(&CardType::Planeswalker) {
                self.block("kw:Equip planeswalker");
                return None;
            }
            if s.controller != Who::You || s.types.iter().any(|t| *t != CardType::Creature) {
                self.block("kw:Equip quality");
                return None;
            }
            s.types = vec![CardType::Creature];
            sels.push(s);
        }
        Some(TargetFilter::Permanent(sels))
    }

    /// One side of an attach (`Defined$` or `Object$`): the record's own target
    /// (`Targeted` while it is the chain's only one, `ThisTargetedCard`), the previous link's
    /// one target (`ParentTarget`), or any other named object ([`Tx::object_at`]).
    fn attach_ref(
        &mut self,
        rd: &Rd<'a>,
        key: &'a str,
        chain: &Chain,
        triggered: bool,
        own: Option<u8>,
    ) -> Option<ObjRef> {
        let moved = chain.target_moved.is_some();
        match (rd.rec.get(key), own) {
            // Forge's `Targeted` is every target of the chain so far.
            (Some("Targeted" | "ThisTargetedCard"), Some(slot)) if chain.targets.len() == 1 => {
                rd.get(key);
                Some(ObjRef::Target(slot))
            }
            (Some("ThisTargetedCard"), Some(slot)) => {
                rd.get(key);
                Some(ObjRef::Target(slot))
            }
            (Some("Targeted"), Some(_)) => {
                self.block("defined:Targeted of several targets");
                None
            }
            // The target of the link before (Forge: the nearest parent with targets).
            (Some("ParentTarget"), _) if !moved => {
                let before = chain.targets.len() - own.map_or(0, |_| 1);
                if before != 1 {
                    self.block("defined:ParentTarget of several targets");
                    return None;
                }
                rd.get(key);
                Some(ObjRef::Target(0))
            }
            (Some("Targeted"), None) if !moved && chain.targets.len() != 1 => {
                self.block("defined:Targeted of several targets");
                None
            }
            _ => self.object_at(rd, key, chain, triggered),
        }
    }

    /// CR 608.2b–c. Destroy attachments of one target, or all permanents
    /// of the listed kinds at once (hosts and attachments in one batch).
    pub(super) fn destroy_attachments(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        valid: &str,
    ) -> Option<Effect> {
        let attached_to_target = if valid.contains("AttachedTo Targeted") {
            if !chain.targets.is_empty() || rd.rec.get("ValidTgts").is_none() {
                self.block("DestroyAll:ambiguous attachment host");
                return None;
            }
            let slot = self.target(rd, chain, false)?;
            if !matches!(
                chain.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            ) || chain.fresh_group.is_some()
            {
                self.block("DestroyAll:need one target permanent");
                return None;
            }
            Some(slot)
        } else {
            None
        };
        let mut what = Vec::new();
        for part in valid.split(',').map(str::trim) {
            let alt = if attached_to_target.is_some() {
                let Some(rest) = part
                    .strip_suffix(".AttachedTo Targeted")
                    .or_else(|| part.strip_suffix("+AttachedTo Targeted"))
                else {
                    self.block("DestroyAll:mixed attachment targets");
                    return None;
                };
                self.alt(rest)?
            } else {
                self.attachment_alt(part)?
            };
            let Alt::Sel(sel) = alt else {
                self.block("DestroyAll:Self with attachments");
                return None;
            };
            if sel.noted.is_some()
                || matches!(
                    sel.attachment,
                    Some(AttachmentFilter::OnSource | AttachmentFilter::Host)
                )
            {
                self.block("DestroyAll:ambiguous attachment selector");
                return None;
            }
            what.push(sel);
        }
        Some(Effect::DestroyMatching {
            what,
            attached_to_target,
        })
    }
}
