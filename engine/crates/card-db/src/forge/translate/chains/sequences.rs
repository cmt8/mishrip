//! Linked moves, payments and targets recognized before collecting effects.

use super::super::{Chain, ModeInput, ModeMatch, Record, Tx, cast_test, require_fields};
use card_model::{Amount, Condition, Effect, Mode, ObjRef, PlayerRef, TargetFilter};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn linked_instructions(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && self.memory
            && self.granting == 0
            && first.head() == Some(("SP", "DestroyAll"))
            && first.get("RememberDestroyed") == Some("True")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(key, rec)| {
                    key == next
                        && rec.head() == Some(("DB", "RepeatEach"))
                        && rec.get("DefinedCards") == Some("DirectRemembered")
                })
            })
        {
            let mode = self.destroyed_permanent_tokens(first);
            if mode.is_none() {
                self.block("DestroyAll:unsupported repeated reward for destruction");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "Effect"))
            && first.get("RememberObjects") == Some("Targeted & Self")
            && first.get("ExileOnMoved") == Some("Graveyard,Stack")
            && first.get("ReplacementEffects").is_some()
        {
            let mode = self.targeted_return_with_type(first);
            if mode.is_none() {
                self.block("Effect:targeted return with an entry type condition");
            }
            return Break(mode);
        }
        if !self.in_delayed
            && !self.in_effect
            && !self.memory
            && self.granting == 0
            && !priced_mode
            && !triggered
            && ((root == "AB"
                && first.head() == Some(("AB", "ChoosePlayer"))
                && first.get("Choices") == Some("Player.Other"))
                || (root == "SP"
                    && first.head() == Some(("SP", "Pump"))
                    && first.get("ValidTgts") == Some("Artifact.YouCtrl,Creature.YouCtrl")))
            && let Some(mode) = self.draw_and_give_target(first)
        {
            return Break(Some(mode));
        }
        if self.memory
            && !self.in_delayed
            && !self.in_effect
            && !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Draw"))
            && let Some(next) = first.get("SubAbility")
            && self.records.iter().any(|(n, r)| {
                n == next
                    && r.head() == Some(("DB", "ChangeZone"))
                    && r.get("DefinedPlayer") == Some("Player")
                    && r.get("Origin") == Some("Hand")
                    && r.get("ChangeType") == Some("Land")
                    && r.get("RememberChanged") == Some("True")
            })
        {
            let out = self.shared_land_offer(first, next);
            if out.is_none() {
                self.block("ChangeZone:unsupported shared land offer");
            }
            return Break(out);
        }
        if !self.in_delayed
            && !self.in_effect
            && !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "Mill"))
            && first.get("Imprint").is_some()
        {
            let parsed = self.imprinted_mill_recovery(first);
            if parsed.is_none() {
                self.block("Mill:unsupported imprinted recovery");
            }
            return Break(parsed);
        }
        if self.memory
            && !self.in_delayed
            && !self.in_effect
            && !priced_mode
            && matches!((root, triggered), ("SP", false) | ("DB", true))
            && first.head() == Some((root, "Mill"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, record)| {
                    key == name
                        && record.head() == Some(("DB", "ChangeZone"))
                        && record.get("Origin") == Some("Graveyard,Exile")
                        && record.get("Destination") == Some("Hand")
                        && record.get("ForgetOtherRemembered").is_some()
                })
            })
        {
            let parsed = self.test_mill_recovery(first, root);
            if parsed.is_none() {
                self.block("Mill:unsupported recovery condition");
            }
            return Break(parsed);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Counter"))
            && let Some(price @ ("Y" | "Z")) = first.get("UnlessCost")
            && self
                .face
                .svars
                .get(price)
                .is_some_and(|s| s.starts_with("Count$Compare "))
            && !self.oracle_says("{x}")
        {
            let out = self.conditional_counter_price(first, price);
            if out.is_none() {
                self.block("Counter:unsupported conditional price");
            }
            return Break(out);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Counter"))
            && first.get("UnlessCost").is_some()
            && first.get("ConditionCompare") == Some("EQ0")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "Counter")))
            })
        {
            let out = self.conditional_counter(first);
            if out.is_none() {
                self.block("Counter:inconsistent payment conditions");
            }
            return Break(out);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "GainLife"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "ChangeZone"))
                        && r.get("Shuffle") == Some("False")
                        && r.get("RememberChanged") == Some("True")
                })
            })
        {
            let result = self.shuffle_source_and_graveyard(first);
            if result.is_none() {
                self.block("Shuffle:unsupported combined source and graveyard shuffle");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first
                .get("TargetMax")
                .and_then(|key| self.face.svars.get(key))
                .is_some_and(|s| s.starts_with("Count$IfCastInOwnMainPhase."))
        {
            let result = self.main_phase_exile(first);
            if result.is_none() {
                self.block("ChangeZone:unsupported main-phase target condition");
            }
            return Break(result);
        }
        if root == "SP"
            && !triggered
            && !priced_mode
            && first.head() == Some(("SP", "Pump"))
            && first.get("ImprintCards").is_some()
            && self.later_link_mentions(first, "ImprintedOwner")
        {
            let mode = self.owner_library_ends(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported owner library choices");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn target_instructions(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if root == "AB"
            && !triggered
            && !priced_mode
            && first.head() == Some(("AB", "Pump"))
            && first.get("TargetMin") == Some("0")
            && matches!(first.get("KW"), Some("Haste" | "Indestructible"))
            && first.get("TargetMax").is_some_and(|key| {
                self.face
                    .svars
                    .get(key)
                    .is_some_and(|v| v.starts_with("Count$Valid "))
            })
        {
            let mode = self.artifact_limited_pump(first);
            if mode.is_none() {
                self.block("Pump:unsupported counted artifact bonus");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Connive"))
            && first.get("TargetMax") == Some("X")
        {
            let mode = self.connive_then_phase(first);
            if mode.is_none() {
                self.block("Connive:unsupported target group or follow-up");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Tap"))
            && first.get("TargetMin") == Some("X")
            && first.get("TargetMax") == Some("X")
        {
            let mode = self.tap_entry_targets(first);
            if mode.is_none() {
                self.block("Tap:unsupported exact X entry targets");
            }
            return Break(mode);
        }
        if root == "AB"
            && !triggered
            && !priced_mode
            && first.head() == Some(("AB", "Pump"))
            && first.get("Planeswalker") == Some("True")
            && first.get("TargetMin") == Some("0")
            && self.later_link_mentions(first, "Targeted.YouDontCtrl")
        {
            let mode = self.tap_targets_by_control(first);
            if mode.is_none() {
                self.block("Pump:unsupported control-dependent target sequence");
            }
            return Break(mode);
        }
        if root == "AB"
            && !triggered
            && !priced_mode
            && first.head() == Some(("AB", "Pump"))
            && first.get("ValidTgts") == Some("Player")
            && first.get("TargetMax").is_some()
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(k, r)| {
                    k == key
                        && r.head() == Some(("DB", "RepeatEach"))
                        && r.get("RepeatPlayers") == Some("Targeted")
                })
            })
        {
            let mode = self.targeted_mill(first, root);
            if mode.is_none() {
                self.block("RepeatEach:unsupported activated targeted mill");
            }
            return Break(mode);
        }
        if root == "SP"
            && !triggered
            && !priced_mode
            && first.head() == Some(("SP", "DestroyAll"))
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(k, b)| {
                    k == key
                        && b.head() == Some(("DB", "Pump"))
                        && b.get("ValidTgts") == Some("Player")
                        && b.get("TargetMax").is_some()
                })
            })
        {
            let mode = self.destroy_then_mill(first);
            if mode.is_none() {
                self.block("DestroyAll:unsupported targeted mill sequence");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// D-665. There is one destruction batch, even when no players
    /// were selected. Only the second instruction is repeated.
    fn destroy_then_mill(&mut self, first: &'a Record) -> Option<Mode> {
        let bind = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DestroyAll"),
                ("ValidCards", "Creature"),
                ("SubAbility", bind),
            ],
        )?;
        let targets = self.sub(bind)?;
        let mut mode = self.targeted_mill(targets, "DB")?;
        mode.effect = Effect::Seq(vec![
            Effect::DestroyAll(self.selector("Creature")?),
            mode.effect,
        ]);
        Some(mode)
    }

    // D-785. Both targets may be chosen even outside the caster's
    // main phase. Only the optional second instruction is conditional.
    fn main_phase_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let maximum = first.get("TargetMax")?;
        let valid = first.get("ValidTgts")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", valid),
                ("TargetMin", "1"),
                ("TargetMax", maximum),
            ],
        )?;
        if self.svar(maximum)?!="Count$IfCastInOwnMainPhase.2.1" ||
            !self.oracle_says("if you cast this spell during your main phase, you may exile up to one other target "){
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots_of(valid, 1, 2, &mut chain, false, false)?;
        if !matches!(
            chain.targets.first()?,
            TargetFilter::Creature | TargetFilter::Permanent(_)
        ) {
            return None;
        }
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Exile {
                    what: ObjRef::Target(0),
                },
                Effect::If {
                    test: Condition::SpellWasCast {
                        test: cast_test("wasCastByYou")?,
                        main_phase: true,
                    },
                    then: Box::new(Effect::May(Box::new(Effect::Exile {
                        what: ObjRef::Target(1),
                    }))),
                },
            ]),
        })
    }

    /// D-794. The two named move groups are one shuffle
    /// instruction, with one library per distinct owner.
    fn shuffle_source_and_graveyard(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("LifeAmount")?;
        let sub = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "GainLife"),
                ("Cost", first.get("Cost")?),
                ("LifeAmount", amount),
                ("SubAbility", sub),
            ],
        )?;
        let n = amount.parse::<u32>().ok().filter(|n| *n != 0)?;
        let source = self.sub(sub)?;
        let next = source.get("SubAbility")?;
        require_fields(
            source,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("Defined", "Self"),
                ("Shuffle", "False"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let graveyard = self.sub(next)?;
        let next = graveyard.get("SubAbility")?;
        require_fields(
            graveyard,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Graveyard"),
                ("Destination", "Library"),
                ("ChangeType", "Card.YouCtrl"),
                ("Shuffle", "False"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let shuffle = self.sub(next)?;
        let cleanup = shuffle.get("SubAbility")?;
        require_fields(
            shuffle,
            &[
                ("DB", "Shuffle"),
                ("Defined", "RememberedOwner"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n),
                },
                Effect::ShuffleSourceAndGraveyard,
            ]),
        })
    }
}
