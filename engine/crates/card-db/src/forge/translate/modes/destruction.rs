//! Destruction and its follow-up effects.

use super::super::{Chain, Rd, Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{Amount, Cmp, Condition, CopyWhat, Effect, Mode, ObjRef, TriggerStep, Who};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_destruction(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.in_trigger
            && self.trig.it_is_this
            && self.trig.it.contains(&"TriggeredAttacker")
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && first.head() == Some(("DB", "Destroy"))
            && first
                .get("UnlessCost")
                .is_some_and(|cost| cost.starts_with("DamageYou<"))
        {
            let mode = self.destroy_or_take_damage(first);
            if mode.is_none() {
                self.block("Destroy:unsupported damage choice");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "Destroy"))
            && first.get("ForgetOtherTargets") == Some("True")
            && first.get("Planeswalker") == Some("True")
        {
            let mode = self.destroy_and_recover(first);
            if mode.is_none() {
                self.block("Destroy:unsupported loyalty return");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_destruction(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if root == "SP"
            && !triggered
            && !priced_mode
            && self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && first.head() == Some(("SP", "Destroy"))
            && first.get("RememberDestroyed") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "Draw"))
                        && r.get("ConditionCheckSVar").is_some()
                })
            })
        {
            let mode = self.draw_for_other_death(first);
            if mode.is_none() {
                self.block("Destroy:unsupported death check before drawing");
            }
            return Break(mode);
        }
        if root == "SP"
            && !triggered
            && !priced_mode
            && self.in_spell
            && self.has_x_cost
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && first.head() == Some(("SP", "Destroy"))
            && first.get("RememberDestroyed") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "CopyPermanent")))
            })
        {
            let mode = self.copy_destroyed_targets(first);
            if mode.is_none() {
                self.block("Destroy:unsupported copy of destroyed targets");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("SP", "DestroyAll"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, rec)| {
                    n == name
                        && rec.head() == Some(("DB", "Dig"))
                        && rec.get("DestinationZone") == Some("Exile")
                        && rec.get("RememberChanged") == Some("True")
                })
            })
            && let Some(mode) = self.temporary_exiled_entry(first)
        {
            return Break(Some(mode));
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && matches!(first.head(), Some(("SP", "Destroy" | "DestroyAll")))
            && first.get("RememberDestroyed") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, rec)| {
                    n == name
                        && ((rec.head() == Some(("DB", "ChangeZone"))
                            && rec.get("Origin") == Some("Graveyard")
                            && rec.get("GainControl") == Some("True"))
                            || (rec.head() == Some(("DB", "LoseLife"))
                                && first.head() == Some(("SP", "DestroyAll"))
                                && self.in_spell
                                && self.has_x_cost
                                && !self.memory))
                })
            })
        {
            let mode = self.return_destroyed(first);
            if mode.is_none() {
                self.block("Destroy:unsupported graveyard return");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_destruction(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        self.moved_target_mode(input)?;
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Destroy"))
            && first.get("TargetsForEachPlayer").is_some()
            && first.get("RememberLKI").is_some()
        {
            let mode = self.destroy_per_controller(first);
            if mode.is_none() {
                self.block("Destroy:unsupported per-player reward");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// D-2460. CR 608.2b,h, 707.2. First note the destruction
    /// results, then begin a fresh note for the resulting tokens.
    fn copy_destroyed_targets(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Destroy"),
                ("TargetMin", "0"),
                ("TargetMax", "X"),
                ("ValidTgts", "Artifact"),
                ("RememberDestroyed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let make = self.sub(next)?;
        let threshold = make.get("ConditionSVarCompare")?;
        let n = super::super::positive_keyword_number(threshold.strip_prefix("GE")?)?;
        let end = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "Remembered"),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", threshold),
                ("PumpKeywords", "Haste"),
                ("AtEOT", "Exile"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar("X")? != "Count$xPaid" {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Destroy"), &mut chain, false)?;
        let copy = Effect::CopyPermanent {
            what: CopyWhat::DestroyedThisWay,
            count: Amount::Fixed(1),
            except: Vec::new(),
            gains: vec![card_model::Keyword::Haste],
            tapped: false,
            attacking: false,
        };
        let then = self.at_end_of_turn(copy, "Exile", TriggerStep::EndStep, Who::Any);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::EachTarget(Box::new(Effect::Destroy {
                    what: ObjRef::Target(0),
                })))),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::X,
                        cmp: Cmp::AtLeast,
                        n,
                    },
                    then: Box::new(then),
                },
            ]),
        })
    }
}
