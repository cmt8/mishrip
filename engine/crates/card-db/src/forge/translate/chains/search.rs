//! Graveyard, search and look sequences with a shared choice or condition.

use super::super::{ModeInput, ModeMatch, Tx};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn search_instructions(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("ConditionDefined") == Some("Targeted")
            && first.get("RememberChanged").is_some()
            && first.get("Optional").is_some()
        {
            let result = self.optional_graveyard_destination(first);
            if result.is_none() {
                self.block("ChangeZone:expected one optional graveyard move and a linked fallback");
            }
            return Break(result);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first
                .get("ConditionPresent")
                .is_some_and(|s| s.starts_with("Card.cmcLE"))
            && first.get("SubAbility").is_some_and(|key| {
                self.records.iter().any(|(n, r)| {
                    n == key
                        && r.get("ConditionPresent")
                            .is_some_and(|s| s.starts_with("Card.cmcGT"))
                })
            })
        {
            let result = self.graveyard_threshold(first);
            if result.is_none() {
                self.block(
                    "ChangeZone:expected one graveyard target and complementary mana value tests",
                );
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && self.face.keywords.iter().any(|k| k == "Bargain")
            && first.get("ExileFaceDown").is_some()
        {
            let mode = self.bargain_search(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported bargained search");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && matches!(root, "SP" | "AB")
            && self.memory
            && first.head() == Some((root, "ChangeZone"))
            && first.get("ChangeType") == Some("Land.Basic")
            && first.get("ChangeNum") == Some("2")
            && first.get("Origin") == Some("Library")
            && first.get("Destination") == Some("Library")
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(name, r)| name == next && r.get("ForgetChanged").is_none())
            })
            && let Some(mode) = self.found_land_search(first)
        {
            return Break(Some(mode));
        }
        if !triggered
            && !priced_mode
            && matches!(root, "SP" | "AB")
            && self.memory
            && first.head() == Some((root, "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("Destination") == Some("Library")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next
                        && r.get("ForgetChanged").is_some()
                        && r.get("Mandatory") == Some("True")
                        && r.get("Destination") == Some("Battlefield")
                        && r.get("NoLooking").is_some()
                })
            })
        {
            let mode = self.found_land_search(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported distribution of found lands");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && matches!(root, "DB" | "SP" | "AB")
            && self.memory
            && first.head() == Some((root, "ChangeZone"))
            && first.get("Origin") == Some("Library")
            && first.get("Destination") == Some("Library")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next
                        && (r.get("ConditionDefined") == Some("Remembered")
                            || r.get("Optional") == Some("True"))
                        && r.get("ForgetChanged").is_some()
                })
            })
        {
            let mode = self.route_search(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported routing of a found card");
            }
            return Break(mode);
        }
        if !priced_mode
            && matches!(root, "SP" | "DB")
            && Self::target_only_pump(first, root)
            && let Some(next) = first.get("SubAbility")
            && self.records.iter().any(|(name, r)| {
                name == next && matches!(r.head(), Some(("DB", "Draw" | "GainLife")))
            })
        {
            let mode = self.measure_target(first);
            if mode.is_none() {
                self.block("Pump:unsupported target as a measure");
            }
            return Break(mode);
        }
        // D-1023. A spell's mode starts with DB and collects
        // its own independent target words just as a spell does.
        if !priced_mode
            && (root == "SP" || (root == "DB" && self.in_spell && !triggered))
            && Self::target_only_pump(first, root)
            && self.records.iter().any(|(_, r)| {
                r.head() == Some(("DB", "Destroy")) && r.get("Defined") == Some("Targeted")
            })
        {
            let mode = self.destroy_named_targets(first);
            if mode.is_none() {
                self.block("Destroy:unsupported independent targets");
            }
            return Break(mode);
        }
        if !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Proliferate"))
            && first.get("RememberPut").is_some()
        {
            let mode = self.phase_after_proliferating(first);
            if mode.is_none() {
                self.block("Proliferate:unsupported use of counter recipients");
            }
            return Break(mode);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "Sacrifice"))
            && first.get("RememberSacrificed").is_some()
            && let Some(next) = first.get("SubAbility")
            && self.records.iter().any(|(name, r)| {
                name == next
                    && r.head() == Some(("DB", "RepeatEach"))
                    && r.get("ConditionDefined") == Some("Remembered")
            })
        {
            let mode = self.matching_sacrifices(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported matching sacrifices or consequence");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "PeekAndReveal"))
            && first.get("NoPeek") == Some("True")
            && first.get("PeekAmount") == Some("X")
        {
            let mode = self.opposing_reveal_choice(first);
            if mode.is_none() {
                self.block("PeekAndReveal:unsupported choice from a revealed library");
            }
            return Break(mode);
        }
        if matches!((root, triggered), ("SP", false) | ("DB", true))
            && first.head() == Some((root, "PeekAndReveal"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && (first.get("RememberPeeked").is_some()
                            && matches!(r.get("DB"), Some("ChooseCard" | "ChangeZone"))
                            || first.get("RevealValid").is_some()
                                && r.get("Destination") == Some("Hand")
                                && r.get("Defined") == Some("Remembered"))
                })
            })
        {
            let mode = self.peek_destinations(first, root);
            if mode.is_none() {
                self.block("PeekAndReveal:unsupported private destinations");
            }
            return Break(mode);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "PeekAndReveal"))
            && first.get("RememberPeeked").is_some()
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "PeekAndReveal")))
            })
        {
            let mode = self.peek_for_mana(first);
            if mode.is_none() {
                self.block("PeekAndReveal:unsupported second reveal or mana");
            }
            return Break(mode);
        }
        if (triggered && root == "DB"
            || !triggered && root == "AB" && first.get("Planeswalker") == Some("True"))
            && first.head() == Some((root, "PeekAndReveal"))
            && first.get("RememberRevealed").is_some()
        {
            let mode = self.peek_to_hand(first);
            if mode.is_none() {
                self.block("PeekAndReveal:unmatched one-card reveal and return");
            }
            return Break(mode);
        }
        Continue(())
    }
}
