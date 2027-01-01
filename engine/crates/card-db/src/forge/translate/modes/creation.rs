//! Copying, creating tokens and sharing token offers.

use super::super::{Chain, Rd, Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{Amount, CopyWhat, Effect, Mode, ObjRef, TargetFilter};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_creation(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if root == "DB"
            && triggered
            && !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && !self.in_spell
            && self.granting == 0
            && self.permanent()
            && first.head() == Some(("DB", "Clone"))
            && first.get("Duration") == Some("UntilYourNextTurn")
        {
            let mode = self.next_turn_copy(first);
            if mode.is_none() {
                self.block("Clone:unsupported target or next-turn copy exceptions");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Token"))
            && first.get("TokenAmount")
                == Some("Count$Valid Creature.ControlledBy TargetedPlayer$CardCounters.ALL")
        {
            let mode = self.tokens_for_creature_counters(first);
            if mode.is_none() {
                self.block("Token:counter total requires one target player and creation by you");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Token"))
            && first.get("RememberTokens") == Some("True")
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(key, r)| key == name && r.get("CounterType") == Some("EachFromSource"))
            })
        {
            let mode = self.departed_counters_on_tokens(first);
            if mode.is_none() {
                self.block("Token:unsupported departed counter source or recipient");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "CopyPermanent"))
            && first.get("RememberTokens") == Some("True")
            && first.get("AtEOT").is_some()
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("Defined") == Some("Remembered.Saga"))
            })
        {
            let mode = self.copy_then_lore(first);
            if mode.is_none() {
                self.block("CopyPermanent:unsupported bounded lore instruction");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_creation(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("DB", "Token"))
            && first.get("ConditionCheckSVar").is_some()
            && first.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.head() == Some(("DB", "ChooseNumber")))
            })
        {
            let mode = self.later_payment(first);
            if mode.is_none() {
                self.block("ChooseNumber:unsupported conditional payment");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_creation(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && self.trig.entered
            && self.trig.it_is_this
            && first.head() == Some(("DB", "CopyPermanent"))
            && first.get("Defined") == Some("Self")
            && first.get("Controller") == Some("TargetedPlayer")
        {
            return Break(self.copy_for_target_player(first));
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "CopyPermanent"))
            && first
                .get("ValidTgts")
                .is_some_and(|s| s.ends_with("+doesNotShareNameWith OtherYourBattlefield"))
        {
            let mode = self.unique_copy(first);
            if mode.is_none() {
                self.block("CopyPermanent:unsupported unique copy");
            }
            return Break(mode);
        }
        if !triggered
            && !priced_mode
            && root == "AB"
            && first.head() == Some(("AB", "CopyPermanent"))
            && first.get("RememberTokens") == Some("True")
            && first.get("AtEOT") == Some("Sacrifice")
            && first.get("SubAbility").is_some()
        {
            let mode = self.copies_with_death_draw(first);
            if mode.is_none() {
                self.block("CopyPermanent:unsupported remembered token grant");
            }
            return Break(mode);
        }
        self.combat_dig_mode(input)?;

        if !priced_mode
            && !self.in_delayed
            && !self.in_effect
            && (matches!((root, triggered), ("SP", false) | ("DB", true))
                || (root == "AB" && !triggered && first.get("Planeswalker") == Some("True")))
            && first.head() == Some((root, "Token"))
            && first.get("RememberOriginalTokens").is_some()
        {
            let mode = self.token_reflexive(first, root);
            if mode.is_none() {
                self.block("Token:unsupported original-token trigger");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && self.in_trigger
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && root == "DB"
            && first.head() == Some(("DB", "Token"))
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(name, r)| name == key && r.head() == Some(("DB", "VillainousChoice")))
            })
        {
            let mode = self.villainous_after_loss(first);
            if mode.is_none() {
                self.block("VillainousChoice:unsupported life loss, draw or discard");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Token"))
            && first.get("SubAbility").is_some_and(|key| {
                self.records
                    .iter()
                    .any(|(n, r)| n == key && r.head() == Some(("DB", "Goad")))
            })
        {
            let mode = self.goaded_tokens(first);
            if mode.is_none() {
                self.block("Token:unsupported goad recipients or duration");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "CopyPermanent"))
            && first.get("Controller") == Some("Opponent")
        {
            let mode = self.opponents_create_copies(first);
            if mode.is_none() {
                self.block("CopyPermanent:unsupported opponent copies or goad duration");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn moved_target_mode(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && matches!(
                (triggered, root, first.head()),
                (false, "SP", Some(("SP", "ChangeZone"))) | (true, "DB", Some(("DB", "Destroy")))
            )
            && first.get("ValidTgts").is_some()
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    n == next
                        && r.head() == Some(("DB", "RepeatEach"))
                        && matches!(r.get("DefinedCards"), Some("DirectRemembered" | "Targeted"))
                })
            })
        {
            let mode = self
                .moved_target_tokens(first)
                .or_else(|| self.moved_target_reveals(first));
            if mode.is_none() {
                self.block("RepeatEach:unsupported moved targets");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// D-2819. The complete reveal and shuffle repeats in APNAP order.
    /// The script's order flag gives no choice between identical actions.
    fn moved_target_reveals(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "2"),
                ("TargetMax", "2"),
                ("RememberLKI", "True"),
                ("SubAbility", next),
            ],
        )?;
        let repeat = self.sub(next)?;
        let body = repeat.get("RepeatSubAbility")?;
        let cleanup = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("UseImprinted", "True"),
                ("DefinedCards", "DirectRemembered"),
                ("ChooseOrder", "True"),
                ("Zone", "Exile"),
                ("RepeatSubAbility", body),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(body)?,
            &[
                ("DB", "DigUntil"),
                ("Defined", "ImprintedController"),
                ("Amount", "1"),
                ("Valid", "Creature"),
                ("RevealedDestination", "Library"),
                ("RevealedLibraryPosition", "0"),
                ("FoundDestination", "Battlefield"),
                ("Shuffle", "True"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "ChangeZone"), &mut chain, false)?;
        let batch = Effect::Together(
            (0..2)
                .map(|slot| Effect::Exile {
                    what: ObjRef::Target(slot),
                })
                .collect(),
        );
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(batch)),
                Effect::RevealCreaturePerExile,
            ]),
        })
    }

    /// CR 111.2, 608.2h. Only evaluate the amount from the
    /// target's perspective. The controller creates the tokens.
    fn tokens_for_creature_counters(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{Aggregate, CardType, PlayerRef, Selector, Who};
        if !self.trig.entered || self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let token = first.get("TokenScript")?;
        if token.is_empty() || token.contains(',') {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("TokenAmount", first.get("TokenAmount")?),
                ("ValidTgts", "Player"),
            ],
        )?;
        self.ordinary_token(token);
        let amount = Amount::Among {
            of: Selector {
                controller: Who::You,
                types: vec![CardType::Creature],
                ..Default::default()
            },
            what: Aggregate::Counters(None),
        };
        Some(Mode {
            targets: vec![TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::CreateToken {
                token: token.into(),
                who: PlayerRef::You,
                count: Amount::ForTargetedPlayer(Box::new(amount)),
            },
        })
    }

    fn copy_for_target_player(&mut self, first: &'a Record) -> Option<Mode> {
        let target = first.get("ValidTgts")?;
        require_fields(
            first,
            &[
                ("DB", "CopyPermanent"),
                ("ValidTgts", target),
                ("Defined", "Self"),
                ("Controller", "TargetedPlayer"),
            ],
        )?;
        let filter = match target {
            "Opponent" => TargetFilter::Opponent,
            "Player" => TargetFilter::Player,
            _ => {
                self.block("CopyPermanent:expected a player to copy the source");
                return None;
            }
        };
        Some(Mode {
            targets: vec![filter],
            groups: Vec::new(),
            effect: Effect::CopyPermanent {
                what: CopyWhat::SourceForPlayer(0),
                count: Amount::Fixed(1),
                except: Vec::new(),
                gains: Vec::new(),
                tapped: false,
                attacking: false,
            },
        })
    }
}
