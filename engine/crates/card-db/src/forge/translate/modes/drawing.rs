//! Drawing, discarding and revealing hands.

use super::super::{Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{
    Amount, CardDest, CardType, CardZone, Cost, Effect, HandShown, Mode, Picker, PlayerRef,
    Selector, TargetFilter,
};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_drawing(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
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
            && self.trig.counter_recipient
            && !self.in_delayed
            && !self.in_effect
            && first.head() == Some(("DB", "Draw"))
            && first.get("ConditionDefined") == Some("TriggeredCardLKICopy")
            && first.get("ConditionPresent") == Some("Card.YouCtrl")
        {
            let mode = self.counter_controller(first);
            if mode.is_none() {
                self.block("CounterAddedOnce:unsupported recipient alternatives");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && self.granting == 0
            && !self.in_delayed
            && first.head() == Some(("SP", "Draw"))
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next
                        && r.head() == Some(("DB", "ImmediateTrigger"))
                        && r.get("RememberDiscarded").is_some()
                })
            })
        {
            let mode = self.draw_discard_for_damage(first);
            if mode.is_none() {
                self.block("Draw:unsupported reflexive discard");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_trigger
            && !self.in_effect
            && self.granting == 0
            && !self.in_delayed
            && first.head() == Some(("SP", "Discard"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("Mode") == Some("Hand")
            && first.get("TargetMax").is_some()
        {
            let mode = self.targeted_wheel(first);
            if mode.is_none() {
                self.block("Discard:unsupported targeted hand exchange");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_drawing(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Draw"))
            && first
                .get("UnlessCost")
                .is_some_and(|s| s.starts_with("Draw<") && s.ends_with("/Player.targetedBy>"))
        {
            let result = self.offer_target_draw(first);
            if result.is_none() {
                self.block("Draw:unsupported opponent draw payment");
            }
            return Break(result);
        }
        if !priced_mode
            && root == "DB"
            && (triggered || self.in_spell)
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "RevealHand"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("Look").is_none()
            && first.get("SubAbility").is_some()
        {
            let mode = self.exile_from_revealed_hand(first);
            if mode.is_none() {
                self.block("RevealHand:expected one public nonland exile");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.combat_source
            && self.trig.is_player("TriggeredTarget")
            && !self.trig.player_is_you
            && first.head() == Some(("DB", "RevealHand"))
            && first.get("Defined") == Some("TriggeredTarget")
            && first.get("Look") == Some("True")
            && first.get("SubAbility").is_some()
        {
            let mode = self.cast_from_damaged_hand(first);
            if mode.is_none() {
                self.block("RevealHand:unrecognized play from damaged player's hand");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "Discard"))
            && first.get("Mode") == Some("Hand")
            && first.get("RememberDiscarded") == Some("True")
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(n, r)| n == next && r.head() == Some(("DB", "Mana")))
            })
        {
            let mode = self.discard_hand_for_mana(first);
            if mode.is_none() {
                self.block("Discard:unsupported mana and redraw");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_drawing(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        // D-493. Choose the entire set once at resolution. The number
        // actually sacrificed supplies the following draw instruction.
        if triggered
            && root == "DB"
            && !priced_mode
            && first.head() == Some(("AB", "Draw"))
            && let Some(text) = first.get("Cost").filter(|s| s.starts_with("Sac<X/"))
        {
            return Break(self.sacrifice_for_cards(first, text));
        }

        if triggered
            && !priced_mode
            && self.permanent()
            && !self.in_delayed
            && !self.in_effect
            && self.optional_trigger
            && root == "DB"
            && self.trig.it_is_this
            && self.trig.is_player("TriggeredDefendingPlayer")
            && first.head() == Some(("DB", "Discard"))
            && first.get("RememberDiscarded") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "ImmediateTrigger")))
            })
        {
            let mode = self.discard_defender_trigger(first);
            if mode.is_none() {
                self.block("Discard:unsupported defending player trigger");
            }
            return Break(mode);
        }
        if !priced_mode
            && matches!(root, "SP" | "DB")
            && first.head() == Some((root, "Discard"))
            && first.get("RememberDiscardingPlayers").is_some()
        {
            let mode = self.optional_hand_redraw(first, root);
            if mode.is_none() {
                self.block("Discard:unsupported optional hand redraw");
            }
            return Break(mode);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Draw"))
            && first.get("Reveal") == Some("True")
            && first.get("RememberDrawn") == Some("True")
            && !self.in_effect
            && self.granting == 0
        {
            let parsed = self.draw_remove_counters(first);
            if parsed.is_none() {
                self.block("Draw:unsupported removal after revealing a draw");
            }
            return Break(parsed);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Draw"))
            && first.get("RememberDrawn").is_some()
            && first.get("OptionalDecider").is_some()
        {
            let parsed = self.draw_and_gain(first);
            if parsed.is_none() {
                self.block("Draw:unsupported reward for optional draw");
            }
            return Break(parsed);
        }
        if triggered
            && root == "DB"
            && !priced_mode
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && self.trig.combat_source
            && first.head() == Some(("DB", "Draw"))
            && first.get("ConditionDefined") == Some("TriggeredSourceLKICopy")
            && first
                .get("ConditionPresent")
                .is_some_and(|s| s.starts_with("Creature.counters_"))
        {
            let parsed = self.draw_or_counter_source(first);
            if parsed.is_none() {
                self.block("Draw:expected complementary damage source counter tests");
            }
            return Break(parsed);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "Draw"))
            && first.get("RememberDrawn") == Some("True")
        {
            let parsed = if first.get("Reveal") == Some("True")
                && self.equipment
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0
            {
                self.reveal_draw_for_attacker(first)
            } else if first.get("OptionalDecider").is_some()
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0
            {
                self.draw_with_restriction(first)
            } else {
                self.cards_drawn_by_opponents(first)
            };
            if parsed.is_none() {
                self.block("Draw:unsupported linked card count");
            }
            return Break(parsed);
        }
        if triggered
            && root == "DB"
            && !priced_mode
            && self.permanent()
            && first.head() == Some(("DB", "Draw"))
            && first.get("Defined") == Some("You")
            && first.get("RememberDrawn") == Some("AllReplaced")
        {
            let parsed = self.draw_defender_difference(first);
            if parsed.is_none() {
                self.block("Draw:unsupported defender hand difference or fallback");
            }
            return Break(parsed);
        }
        if triggered
            && root == "DB"
            && !priced_mode
            && self.permanent()
            && first.head() == Some(("DB", "Draw"))
            && first.get("ValidTgts") == Some("Opponent")
            && first.get("RememberDrawn") == Some("AllReplaced")
        {
            let parsed = self.draw_and_count_on_source(first);
            if parsed.is_none() {
                self.block("Draw:unsupported counter reward for opponents' draws");
            }
            return Break(parsed);
        }
        if !triggered
            && root == "SP"
            && first.head() == Some(("SP", "Draw"))
            && first.get("RememberDrawn") == Some("AllReplaced")
        {
            let parsed = self.drawing_opponents(first);
            if parsed.is_none() {
                self.block("Draw:unsupported linked drawer count");
            }
            return Break(parsed);
        }
        if !triggered
            && !priced_mode
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "Draw"))
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(name, r)| name == key && r.head() == Some(("DB", "VillainousChoice")))
            })
        {
            let mode = self.villainous_discard_or_cast(first);
            if mode.is_none() {
                self.block("VillainousChoice:unsupported discard or cast option");
            }
            return Break(mode);
        }
        Continue(())
    }

    fn sacrifice_for_cards(&mut self, first: &'a Record, text: &str) -> Option<Mode> {
        require_fields(first, &[("AB", "Draw"), ("Cost", text), ("NumCards", "X")])?;
        let mut cost = self.activation_cost(text)?;
        let Some(card_model::ActivationChoice::Sacrifice(cards)) =
            cost.choice_x.take().as_deref().cloned()
        else {
            return None;
        };
        if self.optional_trigger
            || !self.trig.it_is_this
            || !self.trig.it.contains(&"TriggeredAttacker")
            || cost != Cost::default()
            || cards
                != [Selector {
                    types: vec![CardType::Creature],
                    other: true,
                    ..Default::default()
                }]
        {
            self.block("trigger:unsupported variable sacrifice payment");
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::SacrificeChoice {
                    who: PlayerRef::You,
                    cards,
                    amount: None,
                    up_to: true,
                    greatest_mana_value: false,
                })),
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Noted(Vec::new()),
                },
            ]),
        })
    }

    // D-1506. The public reveal and the caster's compulsory
    // choice are a single hidden-zone choice with one player target.
    fn exile_from_revealed_hand(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RevealHand"),
                ("ValidTgts", "Opponent"),
                ("SubAbility", next),
            ],
        )?;
        let exile = self.sub(next)?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Hand"),
            ("Destination", "Exile"),
            ("DefinedPlayer", "Targeted"),
            ("Chooser", "You"),
            ("ChangeType", "Card.nonLand"),
        ];
        for (key, value) in [
            ("Hidden", "True"),
            ("ChangeNum", "1"),
            ("Mandatory", "True"),
        ] {
            if exile.get(key).is_some() {
                fields.push((key, value));
            }
        }
        require_fields(exile, &fields)?;
        if self.hand_shown_by_oracle() != Some(HandShown::Revealed)
            || !self.oracle_says("you choose a nonland card from it")
            || !self.oracle_says("exile that card")
        {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::ChooseCards {
                from: CardZone::Hand,
                who: PlayerRef::Target(0),
                cards: self.card_alts("Card.nonLand", true)?,
                count: Amount::Fixed(1),
                must: true,
                to: CardDest::Exile,
                shown: HandShown::Revealed,
                by: Picker::Player(PlayerRef::You),
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            },
        })
    }
}
