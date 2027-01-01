//! Choosing among players, numbers and groups.

use super::super::{Chain, Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{CardDest, CardType, CardZone, Effect, Mode, PlayerRef, Selector};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_players(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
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
            && !self.optional_trigger
            && self.granting == 0
            && first.head() == Some(("DB", "GenericChoice"))
            && first.get("Choices").is_some_and(|keys| {
                keys.split(',').any(|name| {
                    self.records
                        .iter()
                        .any(|(key, r)| key == name && r.head() == Some(("DB", "SkipPhase")))
                })
            })
        {
            let mode = self.skip_turn_part(first);
            if mode.is_none() {
                self.block("SkipPhase:unsupported player, duration or choice");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && first.head() == Some(("DB", "ChooseNumber"))
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.head() == Some(("DB", "FlipCoin")))
            })
        {
            let mode = self.chosen_coin_batch(first);
            if mode.is_none() {
                self.block("ChooseNumber:unsupported coin batch or permission");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && !self.in_delayed
            && !self.in_effect
            && !self.memory
            && first.head() == Some(("SP", "AssignGroup"))
        {
            let result = self.friend_or_foe(first);
            if result.is_none() {
                self.block("AssignGroup:unsupported players or group instructions");
            }
            return Break(result);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && !self.optional_trigger
            && first.head() == Some(("DB", "ChoosePlayer"))
            && first.get("Choices") == Some("Player")
            && first.get("Random") == Some("True")
            && let Some(mode) = self.random_graveyard_copy(first)
        {
            return Break(Some(mode));
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "ChooseEvenOdd"))
        {
            let result = self.creature_parity(first);
            if result.is_none() {
                self.block("ChooseEvenOdd:unsupported subject or instructions");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "ChooseDirection"))
        {
            let mode = if first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(key, record)| key == next && record.head() == Some(("DB", "Effect")))
            }) {
                self.nearest_defender(first)
            } else {
                self.take_from_neighbor(first)
            };
            if mode.is_none() {
                self.block("ChooseDirection:unsupported control instruction");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.granting == 0
            && first.head() == Some(("SP", "ChoosePlayer"))
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    n == next
                        && r.head() == Some(("DB", "Draw"))
                        && r.get("Defined") == Some(".Chosen,You")
                })
            })
        {
            let mode = self.shared_draw_and_untap(first);
            if mode.is_none() {
                self.block("ChoosePlayer:unsupported shared draws or untaps");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "ChoosePlayer"))
            && first.get("Choices") == Some("Player.Opponent")
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(n, r)| n == next && r.get("TokenOwner") == Some(".Chosen,You"))
            })
        {
            let mode = self.shared_tokens(first);
            if mode.is_none() {
                self.block("ChoosePlayer:unsupported shared token instruction");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_players(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "ChoosePlayer"))
            && first.get("Choices") == Some("Player")
            && first.get("RememberChosen") == Some("True")
            && first.get("SubAbility").is_some_and(|exec| {
                self.records
                    .iter()
                    .any(|(name, r)| name == exec && r.head() == Some(("DB", "PutCounter")))
            })
        {
            let mode = self.distribute_benefits(first);
            if mode.is_none() {
                self.block("ChoosePlayer:unsupported distinct recipients");
            }
            return Break(mode);
        }
        if !priced_mode
            && ((!triggered && root == "SP")
                || (triggered && root == "DB" && first.get("StoreVoteNum") == Some("True")))
            && first.head() == Some((root, "Vote"))
        {
            let mode = self.vote(first);
            if mode.is_none() {
                self.block("Vote:unsupported ballot or outcome");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_players(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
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
            && first.head() == Some(("DB", "GenericChoice"))
            && first.get("Defined") == Some("Player")
            && first.get("TempRemember") == Some("Chooser")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next && r.get("Defined") == Some("Player.NotedForDiscard")
                })
            })
        {
            let mode = self.each_may_discard_to_draw(first);
            if mode.is_none() {
                self.block("GenericChoice:unsupported discard participation or follow-up");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "GenericChoice"))
            && first.get("Defined") == Some("Player")
            && first.get("TempRemember") == Some("Chooser")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next && r.get("RepeatPlayers") == Some("Player.NotedForDiscard")
                })
            })
        {
            let mode = self.commander_redraw(first);
            if mode.is_none() {
                self.block("GenericChoice:unsupported participant redraw");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "ChooseNumber"))
            && first.get("Secretly") == Some("True")
        {
            let mode = self.secret_numbers(first);
            if mode.is_none() {
                self.block("ChooseNumber:unsupported secret number instructions");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "ChooseNumber"))
            && first.get("Defined") == Some("You")
            && first.get("Min").is_some()
        {
            let mode = self.choose_sweep_number(first);
            if mode.is_none() {
                self.block("ChooseNumber:unsupported number or instruction");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "AB"
            && first.head() == Some(("AB", "ChoosePlayer"))
            && first.get("Choices") == Some("Player.withMostLife")
        {
            let mode = self.highest_life_blocks(first);
            if mode.is_none() {
                self.block("ChoosePlayer:unsupported highest life restriction");
            }
            return Break(mode);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "ChooseNumber"))
            && self.trig.amount == Some("TriggerCount$LifeAmount")
        {
            let parsed = self.life_gain_payment(first);
            if parsed.is_none() {
                self.block("ChooseNumber:unsupported life gain payment");
            }
            return Break(parsed);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "VillainousChoice"))
        {
            let mode = self.villainous_exile(first);
            if mode.is_none() {
                self.block("VillainousChoice:unsupported exile or damage option");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// CR 608.2c–d. At resolution, choose one group for removal.
    /// The next instruction sees the board after that group has left.
    fn creature_parity(&mut self, first: &'a Record) -> Option<Mode> {
        let link = first.get("SubAbility")?;
        require_fields(first, &[("SP", "ChooseEvenOdd"), ("SubAbility", link)])?;
        let remove = self.sub(link)?;
        let exile = remove.head() == Some(("DB", "ChangeZoneAll"));
        let mut fields = if exile {
            vec![
                ("DB", "ChangeZoneAll"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", "Creature.cmcChosenEvenOdd"),
            ]
        } else {
            vec![
                ("DB", "DestroyAll"),
                ("ValidCards", "Creature.cmcChosenEvenOdd"),
            ]
        };
        let next = remove.get("SubAbility");
        if let Some(name) = next {
            fields.push(("SubAbility", name));
        }
        require_fields(remove, &fields)?;
        let options = [
            card_model::ManaTest::OddValue,
            card_model::ManaTest::EvenValue,
        ]
        .into_iter()
        .map(|test| {
            let creatures = Selector {
                types: vec![CardType::Creature],
                mana_test: Some(test),
                ..Selector::default()
            };
            if exile {
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Battlefield,
                    whose: PlayerRef::Each,
                    cards: vec![creatures],
                    to: CardDest::Exile,
                    shuffle: false,
                    random_bottom: false,
                    controller: None,
                }
            } else {
                Effect::DestroyAll(creatures)
            }
        })
        .collect();
        let choice = Effect::ChooseOne {
            who: PlayerRef::You,
            options,
        };
        let effect = if let Some(name) = next {
            let take = self.sub(name)?;
            require_fields(
                take,
                &[
                    ("DB", "GainControl"),
                    ("AllValid", "Creature"),
                    ("Untap", "True"),
                    ("AddKWs", "Haste"),
                    ("LoseControl", "EOT"),
                ],
            )?;
            let gain = self.effect(take, &mut Chain::default(), false, "DB", false, false)?;
            Effect::Seq(vec![choice, gain])
        } else {
            choice
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }
}
