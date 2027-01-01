//! Bulk moves, shuffles and play instructions.

use super::super::{Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{Effect, Mode, TargetFilter};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_bulk_moves(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Play"))
            && first.get("ValidZone") == Some("Hand")
            && first.get("RememberPlayed") == Some("True")
        {
            let mode = if first.get("Valid")
                == Some("Card.nonLand+YouOwn+sharesCardTypeWith TriggeredCard")
            {
                self.shared_spell_type_or_token(first)
            } else {
                self.permanent_or_land(first)
            };
            if mode.is_none() {
                self.block("Play:unsupported hand cast with fallback");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "Shuffle"))
            && first.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(n, r)| n == next && r.head() == Some(("DB", "GenericChoice")))
            })
        {
            let mode = self.repeat_exile_cast(first);
            if mode.is_none() {
                self.block("Shuffle:unsupported repeated exile and casting");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_bulk_moves(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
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
            && first.head() == Some(("SP", "ChangeZoneAll"))
            && first.get("RememberLKI") == Some("True")
            && first.get("SubAbility").is_some_and(|step| {
                self.records
                    .iter()
                    .any(|(n, r)| n == step && r.get("DB") == Some("RepeatEach"))
            })
            && let Some(mode) = self.exile_for_power_tokens(first)
        {
            return Break(Some(mode));
        }
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZoneAll"))
            && matches!(
                first.get("Origin"),
                Some("Hand,Graveyard" | "Graveyard,Hand")
            )
            && first.get("Destination") == Some("Library")
            && self
                .face
                .oracle
                .as_deref()
                .is_some_and(|o| o.trim_start().starts_with("Exile "))
        {
            let result = self.exile_before_shuffle(first);
            if result.is_none() {
                self.block("ChangeZoneAll:expected matching self-exile, shuffle, draws and optional untaps");
            }
            return Break(result);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZoneAll"))
            && first.get("ChangeType") == Some("Creature.!token+YouCtrl")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|s| {
                self.records
                    .iter()
                    .any(|(name, r)| name == s && r.head() == Some(("DB", "RollDice")))
            })
        {
            let mode = self.roll_and_return(first);
            if mode.is_none() {
                self.block("RollDice:unrecognized exile and return chain");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && self.in_spell
            && root == "SP"
            && first.head() == Some(("SP", "ChangeZoneAll"))
            && first.get("Defined") == Some("Player.Opponent")
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, rec)| n == name && rec.head() == Some(("DB", "Effect")))
            })
        {
            let result = self.cast_exiled_graveyards(first);
            if result.is_none() {
                self.block("ChangeZoneAll:unsupported permission on exiled graveyards");
            }
            return Break(result);
        }
        Continue(())
    }

    pub(super) fn remaining_bulk_moves(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && matches!((root, triggered), ("AB", false) | ("DB", true))
            && first.head() == Some((root, "ChangeZoneAll"))
            && first.get("ChangeType") == Some("Card.BottomLibrary")
        {
            let mode = self.bottom_exile(first, root);
            if mode.is_none() {
                self.block("ChangeZoneAll:unsupported bottom exile or permission");
            }
            return Break(mode);
        }
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "Play"))
            && first.get("WithTotalCMC").is_some()
        {
            let mode = self.shared_cast_limit(first);
            if mode.is_none() {
                self.block("Play:unsupported shared mana value limit");
            }
            return Break(mode);
        }
        if !triggered
            && root == "AB"
            && first.head() == Some(("AB", "Play"))
            && first.get("RememberPlayed").is_some()
        {
            let mode = self.first_spell_from_graveyard(first);
            if mode.is_none() {
                self.block("Play:unsupported conditional first spell or follow-up");
            }
            return Break(mode);
        }
        if triggered
            && root == "DB"
            && first.head() == Some(("DB", "Play"))
            && first.get("ManaConversion").is_some()
        {
            if !priced_mode
                && self.trig.is_player("TriggeredTarget")
                && self.trig.combat_source
                && require_fields(
                    first,
                    &[
                        ("DB", "Play"),
                        (
                            "ValidTgts",
                            "Permanent.nonLand+ControlledBy TriggeredTarget",
                        ),
                        ("TgtZone", "Graveyard"),
                        ("ValidSA", "Spell"),
                        ("Optional", "True"),
                        ("ManaConversion", "AnyType->AnyType"),
                    ],
                )
                .is_some()
            {
                return Break(Some(Mode {
                    targets: vec![TargetFilter::DamagedPlayersCard],
                    groups: Vec::new(),
                    effect: Effect::PlayNow {
                        from: card_model::PlaySource::GraveyardAnyMana,
                        cast_only: true,
                        spells: Vec::new(),
                        free: false,
                        optional: true,
                        count: Some(1),
                    },
                }));
            }
            self.block("Play:unsupported target or mana conversion");
            return Break(None);
        }
        // D-1684. All graveyards move in one batch. The exact
        // terminal token instruction consumes this batch's count.
        if !triggered
            && !priced_mode
            && (matches!(root, "AB" | "SP") || root == "DB" && self.in_spell)
            && first.head() == Some((root, "ChangeZoneAll"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("ValidTgts").is_none()
            && matches!(first.get("ChangeType"), Some("Card" | "Card.OppCtrl"))
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "Token")))
            })
        {
            let parsed = self.tokens_for_graveyards(first, root);
            if parsed.is_none() {
                self.block("ChangeZoneAll:unsupported token count after graveyard exile");
            }
            return Break(parsed);
        }
        Continue(())
    }

    /// CR 608.2e,h–i. One group of exiles, with the controller
    /// and power of each creature read before the group left.
    fn exile_for_power_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        let repeat = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZoneAll"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", "Creature"),
                ("RememberLKI", "True"),
                ("SubAbility", repeat),
            ],
        )?;
        let repeat = self.sub(repeat)?;
        let make = repeat.get("RepeatSubAbility")?;
        let finish = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", make),
                ("SubAbility", finish),
            ],
        )?;
        let make = self.sub(make)?;
        let token = make.get("TokenScript")?;
        let place = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "Player.IsRemembered"),
                ("ImprintTokens", "True"),
                ("SubAbility", place),
            ],
        )?;
        let place = self.sub(place)?;
        let count = place.get("CounterNum")?;
        let clear = place.get("SubAbility")?;
        require_fields(
            place,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Imprinted"),
                ("CounterType", "P1P1"),
                ("CounterNum", count),
                ("Placer", "Player.IsRemembered"),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(count)? != "RememberedLKI$Valid Card.RememberedPlayerCtrl$CardPower" {
            return None;
        }
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        require_fields(
            self.sub(finish)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileForPowerTokens {
                token: token.to_string(),
            },
        })
    }
}
