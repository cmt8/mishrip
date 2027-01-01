//! Trigger restrictions, suppression and additional triggers.

use super::super::{Rd, Tx, card_type, shape};
use card_model::{AbilityDef, Cmp, ObjFilter, PlayerRule, Selector, TriggerCause, Who};

impl<'a> Tx<'a> {
    pub(super) fn disable_creature_ward(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("ValidTrigger");
        if rd.get("ValidCard") != Some("Creature.OppCtrl+inZoneBattlefield")
            || !matches!(rd.get("Secondary"), None | Some("True"))
        {
            self.block("static:DisableTriggers ward scope");
            return None;
        }
        Some(AbilityDef::PlayerRule {
            who: Who::Opponent,
            rule: PlayerRule::DisableCreatureWard,
            only_if: None,
        })
    }

    pub(super) fn suppress_graveyard_trigger(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        rd.get("Destination");
        if rd.get("ValidMode") != Some("ChangesZone,ChangesZoneAll")
            || rd.get("Origin") != Some("Battlefield")
            || rd.get("ValidCause") != Some("Creature")
            || !matches!(rd.get("Secondary"), None | Some("True"))
        {
            self.block("static:DisableTriggers death event");
            return None;
        }
        Some(AbilityDef::SuppressCreatureDeathTriggers)
    }

    pub(super) fn suppress_entry_triggers(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        use card_model::EntryTriggerLimit;
        if rd.get("ValidMode") != Some("ChangesZone,ChangesZoneAll")
            || rd.get("Destination") != Some("Battlefield")
        {
            self.block("static:DisableTriggers event");
            return None;
        }
        let limit = match (rd.get("ValidCause"), rd.get("ValidCard")) {
            (Some("Creature"), None) => EntryTriggerLimit::Creatures,
            (Some("Artifact,Creature" | "Creature,Artifact"), None) => {
                EntryTriggerLimit::ArtifactsOrCreatures
            }
            (Some("Permanent"), Some("Permanent.OppCtrl+inZoneBattlefield")) => {
                EntryTriggerLimit::OpposingPermanents
            }
            _ => {
                self.block("static:DisableTriggers source or cause");
                return None;
            }
        };
        Some(AbilityDef::SuppressEntryTriggers(limit))
    }

    /// `S:Mode$ Panharmonicon` (D-073, CR 603.2d): "if [an artifact or creature entering /
    /// a creature dying / a creature attacking] causes a triggered ability of [a permanent
    /// you control] to trigger, that ability triggers an additional time". `ValidCard$` is
    /// the trigger's source; `ValidMode$` the kind of trigger event, with `ValidCause$` (and
    /// `Origin$`/`Destination$` for zone changes) what caused it. Forge's `ValidZone$`
    /// defaults to the battlefield. Only an explicit list can include spells.
    pub(super) fn panharmonicon(&mut self, rd: &Rd<'a>) -> Option<AbilityDef> {
        // CR 607.2f. A linked self-grant is evaluated from the source's
        // current abilities, just like a printed additional-trigger effect.
        let linked = self.granting == 1
            && self.face.statics.iter().any(|s| {
                s.get("AffectedDefined") == Some("Self")
                    && s.get("Affected")
                        .is_some_and(|f| f.starts_with("Card.ChosenMode"))
                    && s.get("AddStaticAbility").is_some_and(|key| {
                        self.records
                            .iter()
                            .any(|(k, r)| k == key && core::ptr::eq(r, rd.rec))
                    })
            });
        if linked && rd.rec.get("Secondary") == Some("True") {
            rd.get("Secondary");
        }
        // D-1379. "This" is the permanent receiving the ability.
        // Its controller owns the eligible emblems (CR 114.2).
        let include_emblems = rd.rec.get("ValidCard") == Some("Card.Self,Emblem.YouOwn")
            && rd.rec.get("ValidZone") == Some("Battlefield,Command")
            && rd.rec.get("ValidMode") == Some("ChangesZone,ChangesZoneAll")
            && rd.rec.get("Origin") == Some("Battlefield")
            && rd.rec.get("Destination") == Some("Graveyard")
            && rd.rec.get("ValidCause") == Some("Creature");
        if self.in_effect || (self.granting > 0 && !linked && !include_emblems) {
            self.block("static:Panharmonicon elsewhere");
            return None;
        }
        let sources = match rd.get("ValidCard") {
            Some(_) if include_emblems => {
                rd.get("ValidZone");
                Some(ObjFilter::This)
            }
            // D-619. Conditional Self and attached Equipment are
            // alternatives for one object's triggered ability.
            Some("Card.Self+equipped,Equipment.Attached")
                if rd.rec.get("ValidMode").is_none() && rd.rec.get("ValidZone").is_none()
                    && self.oracle_says("is equipped, if an ability of ")
                    && self.oracle_says("or an equipment attached to it triggers, that ability triggers an additional time") =>
                Some(ObjFilter::equipped_or_equipment()),
            Some(f) => self.obj_filter_parts(f, true),
            None => {
                self.block("static:Panharmonicon without ValidCard");
                None
            }
        };
        // CR 603.2d. On the stack, require a filter on spells
        // as well as permanents. A permanent cannot itself be
        // the spell that triggers.
        let include_spells = rd.rec.get("ValidZone") == Some("Battlefield,Stack");
        if include_spells {
            rd.get("ValidZone");
            let supported = matches!(&sources, Some(ObjFilter::Matching(s))
            if *s == Selector {
                controller: s.controller,
                colors: s.colors.clone(),
                not_colors: s.not_colors.clone(),
                color_count: s.color_count,
                other: s.other,
                ..Selector::default()
            });
            if !supported
                || !rd
                    .rec
                    .get("ValidCard")
                    .is_some_and(|f| f.split('.').next() == Some("Card"))
                || rd.rec.get("ValidMode").is_some()
            {
                self.block("static:Panharmonicon unsupported spell source");
                return None;
            }
        }
        let mode = rd.get("ValidMode");
        let cause = rd.get("ValidCause");
        let (origin, dest) = (rd.get("Origin"), rd.get("Destination"));
        let zone_change = matches!(mode, Some("ChangesZone,ChangesZoneAll" | "ChangesZone"));
        let attack = matches!(
            mode,
            Some("Attacks,AttackersDeclared,AttackersDeclaredOneTarget" | "Attacks")
        );
        let cause = match (mode, cause, origin, dest) {
            (None, None, None, None) => Some(None),
            (Some(_), Some(c), None, Some("Battlefield")) if zone_change => {
                // CR 603.2d (2026-11-06). The engine checks the whole
                // entering permanent once, even if two branches match.
                self.permanent_selector(c)
                    .map(|s| Some(TriggerCause::Enters(s)))
            }
            (Some(_), Some(c), Some("Battlefield"), Some("Graveyard")) if zone_change => {
                self.selector(c).map(|s| Some(TriggerCause::Dies(s)))
            }
            (Some(_), Some(c), Some("Battlefield"), None) if zone_change && !linked => {
                let also_enters = match rd.get("Secondary") {
                    None => false,
                    Some("True") => true,
                    _ => {
                        self.block("static:Panharmonicon departure flag");
                        return None;
                    }
                };
                self.permanent_selector(c)
                    .map(|what| Some(TriggerCause::Leaves { what, also_enters }))
            }
            (Some(_), Some(c), None, None) if attack => {
                self.selector(c).map(|s| Some(TriggerCause::Attacks(s)))
            }
            // D-1628. Keep dealer and recipient restrictions on the
            // damage event, separate from ValidCard on the trigger.
            (Some("DamageDone,DamageDoneOnce,DamageDealtOnce,DamageAll"), None, None, None)
                if rd.rec.get("CombatDamage") == Some("True")
                    && rd.rec.get("ValidTarget") == Some("Player")
                    && let Some(
                        source @ ("Creature" | "Creature.YouCtrl" | "Creature.OppCtrl"),
                    ) = rd.rec.get("ValidSource") =>
            {
                rd.get("CombatDamage");
                rd.get("ValidTarget");
                rd.get("ValidSource");
                self.selector(source)
                    .map(|s| Some(TriggerCause::CombatDamageToPlayer(s)))
            }
            (Some("DamageDoneOnce,DamageDone"), None, None, None)
                if let Some(target @ ("Creature" | "Creature.YouCtrl" | "Creature.OppCtrl")) =
                    rd.rec.get("ValidTarget") =>
            {
                rd.get("ValidTarget");
                self.selector(target)
                    .map(|s| Some(TriggerCause::Damaged(s)))
            }
            (Some("Drawn"), None, None, None) => Some(Some(TriggerCause::Draw)),
            (Some("SpellCast,SpellCopy,SpellCastOrCopy"), Some(c), None, None) => {
                let by = match rd.get("ValidActivator") {
                    Some("You") => Who::You,
                    Some("Opponent") => Who::Opponent,
                    Some("Player") | None => Who::Any,
                    Some(_) => {
                        self.block("static:Panharmonicon spell activator");
                        return None;
                    }
                };
                let Some(types) = c
                    .split(',')
                    .map(|v| card_type(v.trim()))
                    .collect::<Option<Vec<_>>>()
                else {
                    self.block("static:Panharmonicon spell cause");
                    return None;
                };
                Some(Some(TriggerCause::CastOrCopy { by, types }))
            }
            (Some(m), ..) => {
                self.block(format!("static:Panharmonicon mode {}", shape(m)));
                None
            }
            _ => {
                self.block("static:Panharmonicon shape");
                None
            }
        };
        let requires_story = match rd.get("Condition") {
            None => false,
            Some("EnduringStory")
                if self.permanent()
                    && self.granting == 0
                    && matches!(sources, Some(ObjFilter::This | ObjFilter::Matching(_)))
                    && !include_spells
                    && !include_emblems
                    && cause == Some(None) =>
            {
                true
            }
            _ => {
                self.block("static:Panharmonicon condition");
                return None;
            }
        };
        let cause = if let Some(filter) = rd.get("IsPresent") {
            let (cmp, at_least) = self.compare(rd.get("PresentCompare").unwrap_or("GE1"))?;
            let what = self.selector(filter)?;
            if !self.permanent()
                || self.granting != 0
                || include_spells
                || include_emblems
                || requires_story
                || cause != Some(None)
                || cmp != Cmp::AtLeast
                || at_least == 0
                || !matches!(sources, Some(ObjFilter::This | ObjFilter::Matching(_)))
                || what
                    != (Selector {
                        types: what.types.clone(),
                        subtypes: what.subtypes.clone(),
                        controller: Who::You,
                        ..Selector::default()
                    })
            {
                self.block("static:Panharmonicon presence threshold");
                return None;
            }
            Some(TriggerCause::WhileYouControl { what, at_least })
        } else {
            cause?
        };
        Some(AbilityDef::AdditionalTrigger {
            sources: sources?,
            cause,
            include_spells,
            include_emblems,
            requires_story,
        })
    }
}
