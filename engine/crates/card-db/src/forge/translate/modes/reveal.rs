//! Revealing, surveilling, discovering and digging until a condition is met.

use super::super::Tx;
use super::{ModeInput, ModeMatch};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_reveal(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if root == "DB"
            && triggered
            && self.trig.entered
            && self.trig.it_is_this
            && !priced_mode
            && !self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && first.head() == Some(("DB", "Surveil"))
            && first.get("RememberKept").is_some()
        {
            let mode = self.surveil_for_kept(first);
            if mode.is_none() {
                self.block("Surveil:unsupported retained-card sequence");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.mutated
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "DigUntil"))
            && first.get("RememberFound") == Some("True")
        {
            let mode = self.mutation_exile(first);
            if mode.is_none() {
                self.block("DigUntil:unsupported mutation count or destinations");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("SP", "DigMultiple"))
            && first.get("ChangeLater").is_some()
        {
            let result = self.choose_pair_destination(first);
            if result.is_none() {
                self.block("DigMultiple:unsupported delayed destination");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_effect
            && first.head() == Some(("SP", "Surveil"))
            && first.get("SubAbility").is_some_and(|n| {
                self.records.iter().any(|(name, r)| {
                    name == n
                        && r.get("DB") == Some("ChooseCard")
                        && r.get("ChoiceZone") == Some("Graveyard")
                })
            })
        {
            let mode = self.chosen_graveyard_spell(first);
            if mode.is_none() {
                self.block("ChooseCard:unsupported graveyard casting permission");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_reveal(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "DigUntil"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("FoundDestination") == Some("Exile")
            && first.get("RevealedDestination") == Some("Exile")
            && first.get("SubAbility").is_none()
        {
            let mode = self.exile_through_type(first);
            if mode.is_none() {
                self.block("DigUntil:unsupported targeted exile sequence");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && matches!(root, "AB" | "SP")
            && first.head() == Some((root, "DigUntil"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("Valid") == Some("Card.nonLand")
            && first.get("FoundDestination") == Some("Exile")
            && first.get("RevealedDestination") == Some("Exile")
        {
            let mode = self.nonland_this_turn(first);
            if mode.is_none() {
                self.block("DigUntil:unsupported permission on opponent's exiled card");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "DigUntil"))
            && first.get("Valid") == Some("Card.nonLand")
            && first.get("FoundDestination") == Some("Exile")
            && first.get("RevealedDestination") == Some("Exile")
            && first.get("RememberFound") == Some("True")
            && first.get("NoPutDesc") == Some("True")
        {
            let mode = self.land_bound_nonland_cast(first);
            if mode.is_none() {
                self.block("DigUntil:unsupported land count cast");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((triggered && root == "DB") || (!triggered && root == "AB"))
            && first.head() == Some((root, "DigUntil"))
            && first.get("Valid").is_some_and(|v| {
                v == "Instant,Sorcery"
                    || v.starts_with("Card.nonLand+Legendary+cmcLT")
                    || (v == "Card.nonLand"
                        && (first.get("Defined").is_none()
                            || triggered && first.get("Defined") == Some("TriggeredTarget"))
                        && first.get("RememberFound") == Some("True"))
            })
            && first.get("FoundDestination") == Some("Exile")
            && first.get("RevealedDestination") == Some("Exile")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && (r.head() == Some(("DB", "Play"))
                            || triggered
                                && first.get("Valid") == Some("Card.nonLand")
                                && r.head() == Some(("DB", "PutCounter"))
                                && r.get("CounterType") == Some("TIME"))
                })
            })
        {
            let result = self.exile_for_cast(first);
            if result.is_none() {
                self.block("DigUntil:unsupported exile and free cast");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn remaining_reveal(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "DigUntil"))
            && first.get("MinTotalCMC").is_some()
        {
            let mode = self.dig_until_total(first);
            if mode.is_none() {
                self.block("DigUntil:unsupported total or play permission");
            }
            return Break(mode);
        }
        if !priced_mode
            && first.head() == Some((root, "DigUntil"))
            && first.get("RememberFound") == Some("True")
            && matches!(
                (root, triggered, first.get("Defined")),
                ("DB", true, Some("Player")) | ("SP", false, Some("Opponent"))
            )
        {
            let mode = self.cast_exiled_nonlands(first, root == "SP");
            if mode.is_none() {
                self.block("DigUntil:unsupported exile or remembered spell permission");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Mill"))
            && first.get("Defined") == Some("Player")
            && first
                .get("SubAbility")
                .and_then(|name| self.records.iter().find(|(n, _)| n == name))
                .is_some_and(|(_, r)| {
                    r.head() == Some(("DB", "RepeatEach"))
                        && r.get("RepeatPlayers") == Some("Player")
                        && r.get("RepeatSubAbility").is_some_and(|next| {
                            self.records.iter().any(|(n, r)| {
                                n == next
                                    && r.head() == Some(("DB", "ChooseCard"))
                                    && r.get("ImprintChosen") == Some("True")
                            })
                        })
                })
        {
            let mode = self.graveyard_choices(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported graveyard choices or return");
            }
            return Break(mode);
        }
        Continue(())
    }
}
