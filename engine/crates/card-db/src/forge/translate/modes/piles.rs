//! Piles, named searches, reveals and rolls.

use super::super::Tx;
use super::{ModeInput, ModeMatch};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_piles(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("DB", "PeekAndReveal"))
            && first.get("ImprintRevealed") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.head() == Some(("DB", "GenericChoice")))
            })
        {
            let mode = self.offer_top_for_damage(first);
            if mode.is_none() {
                self.block("PeekAndReveal:unsupported choice for the revealed card");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_piles(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "AB"
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("AB", "TwoPiles"))
        {
            let mode = self.sacrifice_pile(first);
            if mode.is_none() {
                self.block("TwoPiles:unsupported division or sacrifice");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_piles(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if root == "SP"
            && !triggered
            && !priced_mode
            && first.head() == Some(("SP", "PeekAndReveal"))
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(n, r)| n == next && r.head() == Some(("DB", "Repeat")))
            })
        {
            let mode = self.repeat_look(first);
            if mode.is_none() {
                self.block("PeekAndReveal:unsupported repeat or shuffle");
            }
            return Break(mode);
        }
        self.private_piles_mode(input)?;
        if !priced_mode
            && matches!((triggered, root), (false, "SP" | "AB") | (true, "DB"))
            && first.head() == Some((root, "PeekAndReveal"))
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(n, r)| n == next && r.head() == Some(("DB", "TwoPiles")))
            })
        {
            let mode = self.reveal_piles(first);
            if mode.is_none() {
                self.block("TwoPiles:unsupported reveal or destinations");
            }
            return Break(mode);
        }
        if triggered
            && root == "DB"
            && !priced_mode
            && first.head() == Some(("DB", "RollDice"))
            && first.get("UseHighestRoll").is_some()
            && self.trig.it_is_this
            && self.trig.it.contains(&"TriggeredAttacker")
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
        {
            let mode = self.highest_attack_roll(first);
            if mode.is_none() {
                self.block("RollDice:unsupported highest attack roll");
            }
            return Break(mode);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "RollDice"))
            && first.get("RememberHighestPlayer").is_some()
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
        {
            let mode = self.attack_rolls(first);
            if mode.is_none() {
                self.block("RollDice:unsupported highest player effect");
            }
            return Break(mode);
        }
        self.staged_search_mode(input)?;
        if !priced_mode
            && ((!triggered && root == "SP" && first.head() == Some(("SP", "NameCard")))
                || (triggered && first.head() == Some(("DB", "NameCard"))))
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(name, r)| name == next && r.head() == Some(("DB", "ChangeZone")))
            })
        {
            let mode = self.search_named_cards(first);
            if mode.is_none() {
                self.block("NameCard:unsupported search, target or restriction");
            }
            return Break(mode);
        }
        if !triggered && !priced_mode && root == "SP" && first.head() == Some(("SP", "NameCard")) {
            let mode = self.exile_then_reveal_named(first);
            if mode.is_none() {
                self.block("NameCard:unsupported restriction, initial exile or reveal");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn private_piles_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && ((!triggered
                && root == "SP"
                && matches!(first.head(), Some(("SP", "TwoPiles" | "PeekAndReveal"))))
                || (triggered
                    && root == "DB"
                    && matches!(first.head(), Some(("DB", "Pump" | "PeekAndReveal")))))
            && (first.get("FaceDown") == Some("One")
                || self.records.iter().any(|(_, r)| {
                    r.head() == Some(("DB", "TwoPiles")) && r.get("FaceDown") == Some("One")
                }))
            && let Some(mode) = self.private_piles(first)
        {
            return Break(Some(mode));
        }
        Continue(())
    }

    pub(super) fn staged_search_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && ((matches!(root, "SP" | "AB")
                && first.head() == Some((root, "NameCard"))
                && first.get("SubAbility").is_some_and(|next| {
                    self.records
                        .iter()
                        .any(|(name, r)| name == next && r.get("Origin") == Some("Graveyard"))
                }))
                || (root == "SP"
                    && first.head() == Some(("SP", "Pump"))
                    && first.get("ValidTgts") == Some("Card.nonBasic")
                    && first.get("TgtZone") == Some("Graveyard")
                    && first.get("RememberObjects") == Some("Targeted")))
        {
            let mode = self.staged_name_search(first, root);
            if mode.is_none() {
                self.block("NameCard:unsupported linked search, count or destination");
            }
            return Break(mode);
        }
        Continue(())
    }
}
