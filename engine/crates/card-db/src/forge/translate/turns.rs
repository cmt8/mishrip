//! Translate extra phases and turns, and effects tied to the extra turn.

use super::{Chain, Rd, Record, Tx, require_fields};
use card_model::{AbilityDef, Amount, Body, Effect, Mode, PlayerRef, TargetFilter};

impl<'a> Tx<'a> {
    /// CR 500.8–10. Insert after the current phase or reserve
    /// a combat for this turn's second main (CR 505.1b).
    pub(super) fn extra_phases(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        use card_model::{AddedPhase as P, PhaseBoundary as B};
        let trigger_phase = if triggered {
            self.trig.phase
        } else if chain.combat_only {
            Some(B::Combat)
        } else {
            None
        };
        let (mut phase, after) = match (
            rd.get("ExtraPhase"),
            rd.get("AfterPhase"),
            rd.get("ConditionPhases"),
            rd.get("ConditionFirstCombat"),
        ) {
            (Some("Combat"), Some("Main2"), None, None)
                if !triggered
                    && rd.rec.head() == Some(("SP", "AddPhase"))
                    && rd.get("BeforeFirstPostCombatMainEnd") == Some("True")
                    && rd.rec.get("NumPhases").is_none() =>
            {
                (P::Combat, B::SecondMain)
            }
            (Some("Combat"), None, None, None) if trigger_phase == Some(B::Main) && triggered => {
                (P::Combat, B::Main)
            }
            (Some("Combat"), None, Some("Main1,Main2"), None) => (P::Combat, B::Main),
            (Some("Combat"), Some("EndCombat"), Some("BeginCombat->EndCombat"), None) => {
                (P::Combat, B::Combat)
            }
            (Some("Combat"), Some("EndCombat"), None, first @ (None | Some("True")))
                if trigger_phase == Some(B::Combat) =>
            {
                (
                    P::Combat,
                    if first.is_some() {
                        B::FirstCombat
                    } else {
                        B::Combat
                    },
                )
            }
            (Some("End of Turn"), Some("End of Turn"), None, None)
                if trigger_phase == Some(B::FirstEnd)
                    && rd.get("ConditionSVarCompare") == Some("LT1")
                    && rd
                        .get("ConditionCheckSVar")
                        .and_then(|name| self.svar(name))
                        == Some("Count$FinishedEndOfTurnsThisTurn")
                    && rd.rec.get("NumPhases").is_none() =>
            {
                (P::End, B::FirstEnd)
            }
            (Some("Beginning"), None, None, None) if trigger_phase == Some(B::Main) => {
                (P::Beginning, B::Main)
            }
            (Some("Upkeep"), None, None, None)
                if matches!(trigger_phase, Some(B::Upkeep | B::CurrentBeginningStep))
                    && rd.rec.get("NumPhases").is_none() =>
            {
                (P::Upkeep, trigger_phase?)
            }
            (Some("Upkeep"), Some("EndCombat"), None, None)
                if trigger_phase == Some(B::Combat)
                    && rd.rec.get("ConditionPlayerTurn") == Some("True") =>
            {
                (P::Upkeep, B::Combat)
            }
            _ => {
                self.block("AddPhase:boundary");
                return None;
            }
        };
        let count = match rd.get("NumPhases") {
            None => Amount::Fixed(1),
            Some("TriggerCount$DamageAmount")
                if triggered
                    && self.trig.combat_source
                    && self.trig.amount == Some("TriggerCount$DamageAmount") =>
            {
                Amount::TriggeringAmount
            }
            Some(n) => self.amount(n, chain)?,
        };
        let followed_by_main = match rd.get("FollowedBy") {
            None => false,
            Some("Main2") if phase == P::Combat && count == Amount::Fixed(1) => true,
            _ => {
                self.block("AddPhase:following phase");
                return None;
            }
        };
        // D-583. Forge spells the execution field "Excute".
        let untap_trigger = match (
            rd.get("ExtraPhaseDelayedTrigger"),
            rd.get("ExtraPhaseDelayedTriggerExcute"),
        ) {
            (None, None) if after != B::SecondMain => None,
            (Some(when), Some(body))
                if triggered
                    && phase == P::Combat
                    && after == B::Combat
                    && count == Amount::Fixed(1)
                    && !followed_by_main
                    && self.sub(when)?.get("Static") == Some("True") =>
            {
                // D-1313. This is a restriction on that combat, not
                // an ability the players can counter at its beginning.
                require_fields(
                    self.sub(when)?,
                    &[
                        ("Mode", "Phase"),
                        ("Static", "True"),
                        ("Phase", "BeginCombat"),
                    ],
                )?;
                let action = self.sub(body)?;
                let rule = action.get("StaticAbilities")?;
                require_fields(
                    action,
                    &[
                        ("DB", "Effect"),
                        ("StaticAbilities", rule),
                        ("Duration", "UntilEndOfCombat"),
                    ],
                )?;
                require_fields(
                    self.sub(rule)?,
                    &[("Mode", "CantAttack"), ("ValidCard", "Creature.nonLand")],
                )?;
                phase = P::LandCombat;
                None
            }
            (Some(when), Some(body)) if after == B::SecondMain && followed_by_main => {
                require_fields(
                    self.sub(when)?,
                    &[("Mode", "Phase"), ("Phase", "BeginCombat")],
                )?;
                require_fields(
                    self.sub(body)?,
                    &[
                        ("DB", "UntapAll"),
                        ("ValidCards", "Creature.attackedThisTurn"),
                    ],
                )?;
                Some(self.give(vec![card_model::added_combat_untap_attackers()])[0])
            }
            (Some(when), Some(body))
                if triggered
                    && phase == P::Combat
                    && after == B::Main
                    && count == Amount::Fixed(1)
                    && !followed_by_main =>
            {
                let trigger = Rd::new(self.sub(when)?, "AddPhase trigger");
                let action = Rd::new(self.sub(body)?, "AddPhase execute");
                let exact = trigger.get("Mode") == Some("Phase")
                    && trigger.get("Phase") == Some("BeginCombat")
                    && trigger.get("ValidPlayer") == Some("You")
                    && trigger.rec.params.iter().all(|(k, _)| {
                        matches!(
                            k.as_str(),
                            "Mode" | "Phase" | "ValidPlayer" | "TriggerDescription"
                        )
                    })
                    && action.rec.head() == Some(("DB", "UntapAll"))
                    && action.get("ValidCards") == Some("Creature.YouCtrl")
                    && action.rec.params.len() == 2;
                trigger.finish(&mut self.blockers);
                action.finish(&mut self.blockers);
                if !exact {
                    self.block("AddPhase:delayed ability");
                    return None;
                }
                Some(self.give(vec![card_model::added_combat_untap()])[0])
            }
            _ => {
                self.block("AddPhase:delayed event");
                return None;
            }
        };
        Some(Effect::ExtraPhases {
            phase,
            after,
            count,
            followed_by_main,
            untap_trigger,
        })
    }

    /// A rule attached to one particular turn rather than the next
    /// untap or end step in the game (CR 500.7, 603.7d, 614.10).
    pub(super) fn extra_turn_rule(&mut self, rd: &Rd<'a>) -> Option<card_model::ExtraTurnRule> {
        use card_model::ExtraTurnRule;
        let (when, execute, execute_name) = match (
            rd.get("SkipUntap"),
            rd.get("ExtraTurnDelayedTrigger"),
            rd.get("ExtraTurnDelayedTriggerExecute"),
        ) {
            (Some("True"), None, None) => {
                return Some(ExtraTurnRule::SkipUntap(
                    self.give(vec![AbilityDef::SkipNextUntapStep])[0],
                ));
            }
            (None, Some(when), Some(execute)) => (self.sub(when)?, self.sub(execute)?, execute),
            _ => {
                self.block("AddTurn:special turn");
                return None;
            }
        };
        let trigger = Rd::new(when, "AddTurn trigger");
        let body = Rd::new(execute, "AddTurn execute");
        let exact = trigger.get("ThisTurn") == Some("True")
            && trigger.get("Mode") == Some("Phase")
            && trigger.get("Phase") == Some("End of Turn")
            && trigger
                .get("Execute")
                .is_none_or(|name| name == execute_name)
            && when.params.iter().all(|(k, _)| {
                matches!(
                    k.as_str(),
                    "Mode" | "Phase" | "ThisTurn" | "Execute" | "TriggerDescription"
                )
            })
            && execute.head() == Some(("DB", "LosesGame"))
            && body.get("Defined") == Some("You")
            && execute.params.len() == 2;
        trigger.finish(&mut self.blockers);
        body.finish(&mut self.blockers);
        if !exact {
            self.block("AddTurn:delayed trigger");
            return None;
        }
        Some(ExtraTurnRule::LoseAtEnd(
            self.give(vec![card_model::extra_turn_loss()])[0],
        ))
    }

    /// D-671. This static cleanup record encodes a follow-up
    /// turn. It is independent of which player controls the turn.
    pub(super) fn control_and_return_turn(&mut self, rec: &'a Record) -> Option<Body> {
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "ControlPlayer"),
                ("ValidTgts", "Opponent"),
                ("SubAbility", next),
            ],
        )?;
        let tail = self.sub(next)?;
        let grant = tail.get("Execute")?;
        require_fields(
            tail,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("DelayedTriggerDefinedPlayer", "Targeted"),
                ("RememberObjects", "Targeted"),
                ("Phase", "Cleanup"),
                ("Execute", grant),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(grant)?,
            &[
                ("DB", "AddTurn"),
                ("Defined", "DelayTriggerRemembered"),
                ("NumTurns", "1"),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::ControlNextTurn {
                who: PlayerRef::Target(0),
                extra: true,
            },
        }))
    }
}
