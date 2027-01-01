//! Control changes, exchanges and sacrifices.

use super::super::{Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{Effect, Mode};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_control(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "DB"
            && first.head() == Some(("DB", "Sacrifice"))
            && first.get("SacValid") == Some("Creature")
            && first.get("RememberSacrificed") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.head() == Some(("DB", "Draw")))
            })
        {
            let mode = self.sacrifice_for_hand_entry(first);
            if mode.is_none() {
                self.block("Sacrifice:unsupported conditional draw and hand entry");
            }
            return Break(mode);
        }
        if !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && first.get("SubAbility").is_some()
            && first.head() == Some((root, "ExchangeLife"))
            && ((!triggered && self.in_spell && root == "SP") || (triggered && root == "DB"))
        {
            let mode = self.life_exchange_followup(first);
            if mode.is_none() {
                self.block("ExchangeLife:unsupported targets or dependent action");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.get("Planeswalker") == Some("True")
            && ((first.head() == Some(("AB", "Sacrifice"))
                && first.get("SacValid") == Some("Creature.Other,Planeswalker.Other")
                && first.get("RememberSacrificed").is_some())
                || (first.head() == Some(("AB", "GainControl"))
                    && first.get("AllValid") == Some("Card.IsCommander")
                    && first.get("SubAbility").is_some()))
        {
            let mode = self.commander_loyalty(first);
            if mode.is_none() {
                self.block("commander:unsupported loyalty sequence");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && root == "SP"
            && first.head() == Some(("SP", "Sacrifice"))
            && first.get("SacValid") == Some("Creature.!token")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.head() == Some(("DB", "RollDice")))
            })
        {
            let mode = self.sacrifice_roll(first);
            if mode.is_none() {
                self.block("Sacrifice:unsupported roll or graveyard choice");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "Sacrifice"))
            && first.get("SacValid") == Some("Land")
            && first.get("Amount") == Some("X")
            && first.get("RememberSacrificed") == Some("True")
        {
            let mode = self.land_sacrifice_plays(first);
            if mode.is_none() {
                self.block("Sacrifice:unsupported variable land plays");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_control(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "Sacrifice"))
            && first.get("SacValid") == Some("Artifact")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| name == n && r.head() == Some(("DB", "StoreSVar")))
            })
        {
            let mode = self.exchange_artifact(first);
            if mode.is_none() {
                self.block("Sacrifice:unsupported mana value exchange");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.combat_source
            && self.trig.host_hit_player
            && self.enchant == Some("Creature.YouCtrl")
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "SacrificeAll"))
            && first.get("ValidCards") == Some("Card.EnchantedBy")
            && first.get("SubAbility").is_some()
        {
            let mode = self.sacrifice_and_reattach(first);
            if mode.is_none() {
                self.block("SacrificeAll:unsupported reattachment or conditional effect");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_control(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "GainControl"))
            && first.get("Defined") == Some("Self")
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("SubAbility").is_some_and(|link| {
                self.records
                    .iter()
                    .any(|(name, r)| name == link && r.head() == Some(("DB", "ImmediateTrigger")))
            })
        {
            let mode = self.control_reflexive(first);
            if mode.is_none() {
                self.block("GainControl:unsupported control transfer or reflexive instruction");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "GainControl"))
            && first.get("AllValid") == Some("Creature.TargetedPlayerCtrl")
            && first.get("RememberControlled") == Some("True")
        {
            let mode = self.borrow_opponent_creatures(first);
            if mode.is_none() {
                self.block("GainControl:unsupported restrictions on borrowed creatures");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "GainControl"))
            && first.get("NewController") == Some("TriggeredTarget")
            && first.get("RememberControlled").is_some()
        {
            let mode = self.give_to_damaged_player(first);
            if mode.is_none() {
                self.block("GainControl:unsupported payment to the damaged player");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "GainControl"))
            && first.get("Optional") == Some("True")
            && first.get("NewController") == Some("TriggeredPlayer")
        {
            let mode = self.lend_or_transform(first);
            if mode.is_none() {
                self.block("GainControl:unsupported optional control transfer");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "GainControl"))
            && first.get("Defined") == Some("Equipped")
            && first.get("NewController") == Some("TriggeredPlayer")
        {
            let mode = self.lend_equipped(first);
            if mode.is_none() {
                self.block("GainControl:unsupported equipped creature loan");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn cast_target_control_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.spell
            && self.trig.player_is_you
            && !self.in_delayed
            && !self.optional_trigger
            && require_fields(
                first,
                &[
                    ("DB", "GainControl"),
                    ("Defined", "TriggeredSpellAbilityTargets"),
                ],
            )
            .is_some()
        {
            return Break(Some(Mode {
                targets: vec![],
                groups: vec![],
                effect: Effect::GainControlOfCastTargets,
            }));
        }
        Continue(())
    }
}
