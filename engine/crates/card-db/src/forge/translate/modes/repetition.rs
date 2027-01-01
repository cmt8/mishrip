//! Repeated instructions, including one choice per player.

use super::super::Tx;
use super::{ModeInput, ModeMatch};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_repetition(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !triggered
            && !priced_mode
            && root == "SP"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("SP", "Repeat"))
            && first.get("RepeatOptionalDecider") == Some("Remembered")
        {
            let mode = self.staked_flips(first);
            if mode.is_none() {
                self.block("Repeat:unsupported life stake or decider");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && !self.optional_trigger
            && self.granting == 0
            && self.trig.entered
            && self.trig.it_is_this
            && first.head() == Some(("DB", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Opponent")
            && first.get("ChangeZoneTable") == Some("True")
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, r)| {
                    key == name
                        && r.head() == Some(("DB", "ChangeZone"))
                        && r.get("Origin") == Some("Library")
                        && r.get("Destination") == Some("Library")
                })
            })
        {
            let mode = self.share_basic_lands(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported shared land search");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("DB", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Opponent")
            && first.get("StartingWith") == Some("Opponent")
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.head() == Some(("DB", "PeekAndReveal")))
            })
        {
            let mode = self.opponents_pay_to_exile(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported per-opponent reveal or price");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("DB", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Opponent")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, r)| {
                    key == name
                        && r.head() == Some(("DB", "ChooseCard"))
                        && r.get("AtRandom") == Some("True")
                })
            })
        {
            let mode = self.random_opposing_permanent(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported per-opponent choices or random result");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && first.head() == Some(("DB", "RepeatEach"))
            && first.get("RepeatCards").is_some()
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.head() == Some(("DB", "FlipCoin")))
            })
        {
            let mode = self.destroy_on_tails(first);
            if mode.is_none() {
                self.block("FlipCoin:expected one uncalled flip per creature before destruction");
            }
            return Break(mode);
        }
        if !priced_mode
            && matches!((triggered, root), (false, "SP") | (true, "DB"))
            && first.head() == Some((root, "RepeatEach"))
            && first.get("StartingWith") == Some("You")
            && first.get("RepeatPlayers") == Some("Player")
            && first.get("SubAbility").is_some()
        {
            if first.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "ChooseCard")))
            }) {
                let result = self.each_choose_exile(first, root);
                if result.is_none() {
                    self.block("RepeatEach:unsupported shared permanent choice");
                }
                return Break(result);
            }
            let result = self.join_forces(first, root);
            if result.is_none() {
                self.block("RepeatEach:unsupported contribution sequence");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn linked_repetition(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && self.permanent()
            && triggered
            && root == "DB"
            && self.granting == 0
            && first.head() == Some(("DB", "RepeatEach"))
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "CopyPermanent"))
                        && r.get("Defined") == Some("ValidExile Card.ExiledWithSource")
                })
            })
        {
            let mode = self.linked_attackers(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported linked attacking copy");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && first.head() == Some(("DB", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Player.Opponent")
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "ChooseCard"))
                        && r.get("AtRandom") == Some("True")
                })
            })
        {
            let result = self.cast_for_owner_loss(first);
            if result.is_none() {
                self.block("RepeatEach:unsupported random exile and casting permission");
            }
            return Break(result);
        }
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatOptionalForEachPlayer").is_some()
            && first.get("TgtZone") == Some("Stack")
        {
            let mode = self.spell_copy_offer(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported spell copy offer");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_repetition(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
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
            && self.trig.entered
            && self.trig.it_is_this
            && first.head() == Some(("DB", "Repeat"))
            && first.get("RepeatDefined") == Some("Remembered")
            && first
                .get("RepeatPresent")
                .is_some_and(|v| v.starts_with("Card.cmcGE"))
        {
            let mode = self.exile_to_hand_damage(first);
            if mode.is_none() {
                self.block("Repeat:unsupported nonland exile, hand movement or damage");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Repeat"))
            && first.get("RepeatOptional") == Some("True")
            && first.get("ValidTgts") == Some("Creature.YouCtrl")
        {
            let mode = self.repeat_copy_roll(first);
            if mode.is_none() {
                self.block("Repeat:unsupported targeted roll table");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Opponent")
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "TwoPiles")))
            })
        {
            let mode = self.opposing_piles(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported division into piles");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatCards") == Some("Creature.OppCtrl")
            && first.get("UseImprinted") == Some("True")
        {
            let mode = self.token_fights(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported opposing creature token fights");
            }
            return Break(mode);
        }
        if !priced_mode
            && matches!((root, triggered), ("DB", true) | ("AB", false))
            && first.head() == Some((root, "Repeat"))
            && first.get("MaxRepeat").is_some()
            && first.get("ValidTgts").is_some()
            && first.get("RepeatCheckSVar").is_some()
        {
            let mode = self.repeat_color_mill(first, root);
            if mode.is_none() {
                self.block("Repeat:unsupported targeted mill or color test");
            }
            return Break(mode);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Repeat"))
            && first.get("RepeatCheckSVar").is_some()
        {
            let mode = self.repeat_token_mill(first);
            if mode.is_none() {
                self.block("Repeat:unsupported token and mill sequence");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Player")
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "ChooseType")))
            })
        {
            let mode = self.return_chosen_types(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported type choices or return");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatPlayers") == Some("Player")
            && first
                .get("RepeatSubAbility")
                .and_then(|key| self.face.svars.get(key))
                .is_some_and(|v| v.starts_with("DB$ ChooseColor"))
        {
            let mode = self.exile_except_chosen_colors(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported color choice and exile");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "Repeat"))
            && first.get("Planeswalker") == Some("True")
            && first.get("MaxRepeat").is_some()
        {
            let mode = self.repeat_opponent_discard(first);
            if mode.is_none() {
                self.block("Repeat:unsupported loyalty discard sequence");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "ChooseCard"))
                        && r.get("Choices") == Some("Creature.greatestPowerControlledByRemembered")
                })
            })
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "ChangeZoneAll")))
            })
        {
            let mode = self.exile_greatest_power(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported greatest-power exile or damage");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "RepeatEach"))
                        && r.get("LoseLifeMap").is_some()
                })
            })
        {
            let mode = self.pay_x_life_to_keep(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported life payment for permanents");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "RepeatEach"))
            && first.get("RepeatTargeted") == Some("True")
            && first.get("RepeatSubAbility").is_some_and(|step| {
                self.records
                    .iter()
                    .any(|(n, r)| n == step && r.head() == Some(("DB", "Dig")))
            })
        {
            let mode = self.exile_top_for_target_damage(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported per-target exile or damage");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && (root == "SP"
                || (root == "AB"
                    && (first.get("Planeswalker") == Some("True")
                        || first.get("RepeatPlayers") == Some("Opponent.LostLifeThisTurn")))
                || (root == "DB"
                    && self.in_spell
                    && (first.get("RepeatTargeted").is_some()
                        || first.get("RepeatPlayers") == Some("Player.Opponent"))))
            && first.head() == Some((root, "RepeatEach"))
            && first.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "ChooseCard")))
            })
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "SacrificeAll")))
            })
        {
            let mode = self.greatest_sacrifice(first);
            if mode.is_none() {
                self.block("RepeatEach:unsupported sacrifice choice");
            }
            return Break(mode);
        }
        if !triggered && root == "SP" && first.head() == Some(("SP", "Repeat")) {
            let mode = if !priced_mode && first.get("RepeatDefined") == Some("Imprinted") {
                self.repeated_unique_exile(first)
            } else if !priced_mode && first.get("RepeatOptional") == Some("True") {
                self.repeat_reveal_loss(first)
            } else if !priced_mode
                && self.has_x_cost
                && first.get("ValidTgts") == Some("Creature")
                && first.get("MaxRepeat") == Some("X")
            {
                self.repeat_double_power(first)
            } else if !priced_mode
                && self.has_x_cost
                && first.get("RepeatSubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == name && r.head() == Some(("DB", "ChangeZone")))
                })
            {
                self.repeated_exile_return(first)
            } else if !priced_mode && !self.has_x_cost && first.get("RepeatCheckSVar").is_some() {
                self.life_rounds_for_tokens(first)
            } else {
                self.repeated_payments(first)
            };
            if mode.is_none() {
                self.block("Repeat:unsupported loop or payments");
            }
            return Break(mode);
        }
        Continue(())
    }
}
