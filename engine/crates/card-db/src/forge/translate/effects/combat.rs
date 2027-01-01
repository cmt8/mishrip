//! Attack and blocking requirements and changes to combat.

use super::super::{Chain, Hidden, Rd, Tx};
use card_model::{Affected, CardType, CombatRule, Effect, ObjRef, TargetFilter};

impl<'a> Tx<'a> {
    pub(super) fn airbend_other_creatures(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        rd.get("Defined");
        let except = self.parent_permanent(chain)?;
        if chain.targets != [TargetFilter::Creature] {
            self.block("Airbend:expected one previous creature target");
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(Effect::AirbendOtherCreatures { except })
    }

    pub(super) fn airbend_object(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let slot = match rd.rec.get("TgtZone") {
            Some("Stack") => self.stack_move_target(rd, chain, false)?,
            Some("Battlefield,Stack" | "Stack,Battlefield") => {
                self.stack_move_target(rd, chain, true)?
            }
            _ => {
                let slot = self.target(rd, chain, false)?;
                if !matches!(
                    chain.targets.get(slot as usize),
                    Some(TargetFilter::Creature | TargetFilter::Permanent(_))
                ) {
                    self.block("Airbend:unsupported target");
                    return None;
                }
                slot
            }
        };
        Some(Effect::Airbend {
            what: ObjRef::Target(slot),
        })
    }

    pub(super) fn destroy_objects(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let what = match self.target(rd, chain, false) {
            Some(slot) => Some(ObjRef::Target(slot)),
            None => self.group_or_object(rd, chain, triggered),
        };
        let what = what?;
        if rd.rec.get("TargetsWithControllerProperty").is_some() {
            let ObjRef::Target(slot) = what else {
                self.block("target:controller property without a target");
                return None;
            };
            let target = &mut chain.targets[slot as usize];
            if rd.rec.get("TargetMax").unwrap_or("1") != "1" {
                self.block("target:multiple controller properties");
                return None;
            }
            *target = self.graveyard_limit(rd, target.clone())?;
        }
        // CR 603.3a,d. A different chooser does not change
        // the controller against whom legality is checked.
        if let Some(chooser) = rd.get("TargetingPlayer") {
            if !triggered
                || !self.trig.combat_source
                || chooser != "TriggeredTarget"
                || !self.trig.is_player(chooser)
                || what != ObjRef::Target(0)
                || rd.rec.get("ValidTgts") != Some("Permanent.nonLand+OppCtrl")
            {
                self.block("Destroy:expected the player dealt combat damage to choose an opponent's permanent");
                return None;
            }
            let [TargetFilter::Permanent(filters)] = chain.targets.as_mut_slice() else {
                self.block("Destroy:expected one permanent target");
                return None;
            };
            chain.targets[0] =
                TargetFilter::PermanentChosenByDamagedPlayer(std::mem::take(filters));
        }
        let destroy = Effect::Destroy { what };
        // "It can't be regenerated" (CR 701.19c): Forge tests `NoRegen$` for
        // presence (DestroyEffect).
        Some(if rd.get("NoRegen").is_some() {
            Effect::CantBeRegenerated(Box::new(destroy))
        } else {
            destroy
        })
    }

    pub(super) fn remove_from_combat(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let what = self.permanent_ref(rd, chain, triggered)?;
        if let ObjRef::Target(i) = what {
            let creature = match &chain.targets[i as usize] {
                TargetFilter::Creature => true,
                TargetFilter::Permanent(filters) => {
                    filters.iter().all(|s| s.types == [CardType::Creature])
                }
                _ => false,
            };
            if !creature {
                self.block("RemoveFromCombat:expected a creature");
                return None;
            }
        }
        Some(Effect::RemoveFromCombat { what })
    }

    pub(super) fn tap_or_goad_trigger(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
    ) -> Option<Effect> {
        rd.get("TargetsWithDefinedController");
        if rd.get("ValidTgts") != Some("Creature") || !chain.targets.is_empty() {
            self.block("target:expected one creature the attacked player controls");
            return None;
        }
        chain.targets.push(TargetFilter::AttackedPlayersCreature);
        let what = ObjRef::Target(0);
        Some(if api == "Tap" {
            Effect::Tap { what }
        } else {
            Effect::Goad { what }
        })
    }

    pub(super) fn goad_targets(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if !triggered
            || self.in_delayed
            || self.in_effect
            || !self.trig.combat_source
            || self.trig.players != ["TriggeredTarget"]
            || rd.get("TargetsWithDefinedController") != Some("TriggeredTarget")
            || rd.get("ValidTgts") != Some("Creature")
            || !chain.targets.is_empty()
        {
            self.block("Goad:expected a creature controlled by the player dealt damage");
            return None;
        }
        chain.targets.push(TargetFilter::DamagedPlayersCreature);
        Some(Effect::Goad {
            what: ObjRef::Target(0),
        })
    }

    pub(super) fn require_specific_block(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if !triggered
            || !self.trig.it.contains(&"TriggeredAttacker")
            || self.trig.phase != Some(card_model::PhaseBoundary::Combat)
            || rd.get("DefinedAttacker") != Some("TriggeredAttackerLKICopy")
            || rd.rec.get("ValidTgts") != Some("Creature")
            || rd.rec.get("TargetMax").unwrap_or("1") != "1"
            || !matches!(rd.get("BlockAllDefined"), None | Some("True"))
            || !matches!(rd.rec.get("Duration"), None | Some("UntilEndOfCombat"))
        {
            self.block("MustBlock:expected a single triggered attacker and a creature target");
            return None;
        }
        let this_combat = rd.get("Duration") == Some("UntilEndOfCombat");
        let slot = self.target(rd, chain, false)?;
        Some(Effect::RequireBlock {
            blocker: ObjRef::Target(slot),
            attacker: ObjRef::Triggering,
            this_combat,
        })
    }

    pub(super) fn must_block_targets(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let slot = self.target(rd, chain, false);
        let what = match slot {
            Some(i) => Some(ObjRef::Target(i)),
            None => self.object(rd, chain, triggered),
        }?;
        let abilities = self.carry(
            &[Hidden::Combat(Box::new(CombatRule::MustBlockSource))],
            &Affected::Remembered,
        )?;
        Some(Effect::Lasting {
            abilities,
            about: Some(what),
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    pub(super) fn destroy_stronger(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let name = rd.get("ValidCards")?.strip_prefix("Creature.powerGT")?;
        if self.svar(name) != Some("Targeted$CardPower")
            || rd.rec.get("TargetMax").is_some()
            || rd.rec.get("TargetMin").is_some()
        {
            self.block("DestroyAll:expected the power of one target creature");
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(Effect::DestroyStronger {
            than: self.target(rd, chain, false)?,
        })
    }

    pub(super) fn destroy_group(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        kind: &str,
    ) -> Option<Effect> {
        // Forge destroys on the battlefield whatever this says.
        if !matches!(rd.get("Zone"), None | Some("Battlefield")) {
            self.block("param:DestroyAll.Zone");
            return None;
        }
        let destroy = if let Some(valid) = rd.rec.get("ValidCards")
            && valid.contains("AttachedTo ")
        {
            rd.get("ValidCards");
            self.destroy_attachments(rd, chain, valid)?
        } else if kind == "AB"
            && self.permanent()
            && let Some(filter) = rd.rec.get("ValidCards").and_then(|s| {
                s.strip_suffix("+ControlledBy Player.wasDealtCombatDamageThisTurnBySource")
            })
            && !filter.contains(',')
        {
            rd.get("ValidCards");
            // No target or choice is exposed by this battlefield sweep.
            if !matches!(rd.get("Hidden"), None | Some("True")) {
                self.block("param:DestroyAll.Hidden");
                return None;
            }
            Effect::DestroyByCombatHistory(self.resolving_filter(|tx| tx.selector(filter))?)
        } else {
            Effect::DestroyAll(self.resolving_filter(|tx| tx.valid_cards(rd, api))?)
        };
        // "They can't be regenerated" (CR 701.19c).
        Some(if rd.get("NoRegen").is_some() {
            Effect::CantBeRegenerated(Box::new(destroy))
        } else {
            destroy
        })
    }
}
