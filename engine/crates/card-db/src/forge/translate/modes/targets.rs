//! Token offers and target limits that can also match without a specific instruction head.

use super::super::Tx;
use super::{ModeInput, ModeMatch};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn offers_and_limits(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && ((triggered && root == "DB" && first.get("RepeatOptionalForEachPlayer").is_some())
                || (!triggered
                    && root == "SP"
                    && self.in_spell
                    && matches!(first.head(), Some(("SP", "Draw" | "Token")))))
            && let Some(mode) = self.token_offer(first, triggered)
        {
            return Break(Some(mode));
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && matches!(root, "SP" | "DB")
            && first.head() == Some((root, "Pump"))
            && first.get("ValidTgts") == Some("Player")
            && first.get("SubAbility").is_some_and(|link| {
                self.records.iter().any(|(n, r)| {
                    n == link && r.get("TargetsWithDefinedController") == Some("ParentTarget")
                })
            })
        {
            let mode = self.target_player_shuffle(first, root);
            if mode.is_none() {
                self.block("ChangeZone:unsupported targeted player's graveyard shuffle");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Scry"))
            && let Some(peek) = first.get("SubAbility")
            && self.records.iter().any(|(n, r)| {
                n == peek
                    && r.head() == Some(("DB", "PeekAndReveal"))
                    && r.get("RememberRevealed").is_some()
            })
        {
            let mode = self.scry_then_reveal(first);
            if mode.is_none() {
                self.block("Scry:unsupported optional reveal or conditional draw");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "PumpAll"))
            && first.get("RememberPumped").is_some()
        {
            let mode = self.strip_then_destroy(first);
            if mode.is_none() {
                self.block("PumpAll:unsupported remembered destruction group");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && matches!(first.head(), Some(("SP", "Goad" | "PumpAll")))
            && let Some(child) = first.get("SubAbility")
            && self.records.iter().any(|(n, r)| {
                n == child
                    && r.head() == Some(("DB", "Effect"))
                    && r.get("RememberObjects")
                        .is_some_and(|s| s.starts_with("Valid "))
            })
        {
            let mode = self.remembered_group_rule(first);
            if mode.is_none() {
                self.block("Effect:unsupported remembered group rule");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChangeZoneAll"))
            && first.get("Origin") == Some("Hand")
            && first.get("Destination") == Some("Library")
            && first.get("LibraryPosition") == Some("-1")
            && first.get("Shuffle").is_none()
        {
            let mode = self.bottom_hand_draw(first);
            if mode.is_none() {
                self.block("ChangeZoneAll:unsupported hand placement and redraw");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Discover"))
            && first.get("RememberDiscovered").is_some()
        {
            let mode = self.discover_for_tokens(first);
            if mode.is_none() {
                self.block("Discover:unsupported remembered reward");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && !self.permanent()
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("ForgetCounter").is_some())
            })
        {
            let mode = self.return_with_goad(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported counter-dependent combat rules");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZone"))
            && first.get("StaticEffectCheckSVar").is_some()
        {
            let mode = self.animated_return(first);
            if mode.is_none() {
                self.block("ChangeZone:unsupported conditional entry effect");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.entered
            && self.trig.it_is_this
            && self.has_x_cost
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && first.head() == Some(("DB", "Destroy"))
            && first.get("TargetMin") == Some("0")
            && first.get("TargetMax") == Some("1")
            && first.get("ValidTgts").is_some_and(|v| v.contains("cmcLEX"))
            && first.get("SubAbility").is_some()
        {
            let mode = self.entry_target_groups(first);
            if mode.is_none() {
                self.block("targets:unsupported sequence after optional entry ceiling");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.get("MaxTotalTargetCMC").is_some()
            && (first.head() == Some(("DB", "Destroy"))
                || first.get("Origin") == Some("Battlefield"))
        {
            let mode = self.battlefield_mana_limit(first);
            if mode.is_none() {
                self.block("targets:unsupported battlefield mana value limit");
            }
            return Break(mode);
        }
        Continue(())
    }
}
