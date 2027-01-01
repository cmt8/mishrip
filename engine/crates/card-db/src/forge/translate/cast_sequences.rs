//! Translate sequences that offer a cast and track its outcome or
//! apply a shared restriction to a group of spells.

use super::{Chain, Record, Tx, require_fields};
use card_model::{AbilityDef, Amount, Effect, Mode, PlaySource, PlayerRef, ReplaceWith, Replaces};

impl<'a> Tx<'a> {
    /// CR 608.2b,e–g. A required target for each player,
    /// followed by separate library matches for their controllers.
    pub(super) fn shuffle_each_then_cast(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let number = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("ValidTgts", valid),
                ("RememberLKI", "True"),
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("Shuffle", "True"),
                ("TargetMin", number),
                ("TargetMax", number),
                ("TargetsForEachPlayer", "True"),
                ("SubAbility", next),
            ],
        )?;
        // Forge uses Permanent.nonLand for the stop test. Confirm
        // via Oracle that any nonland ends this search, including spells.
        if self.svar(number)? != "PlayerCountPlayers$Amount"
            || !self.oracle_says("until they exile a nonland card")
            || !self.oracle_says(
                "each player may cast the nonland card they exiled without paying its mana cost",
            )
        {
            return None;
        }
        let repeat = self.sub(next)?;
        let dig = repeat.get("RepeatSubAbility")?;
        let after = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "RememberedController"),
                ("ClearRememberedBeforeLoop", "True"),
                ("RepeatSubAbility", dig),
                ("SubAbility", after),
            ],
        )?;
        let find = self.sub(dig)?;
        let rest = find.get("SubAbility")?;
        require_fields(
            find,
            &[
                ("DB", "DigUntil"),
                ("Defined", "RememberedController"),
                ("Valid", "Permanent.nonLand"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("ImprintFound", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", rest),
            ],
        )?;
        let bottom = self.sub(rest)?;
        let clear = bottom.get("SubAbility")?;
        require_fields(
            bottom,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsRemembered+!IsImprinted"),
                ("Origin", "Exile"),
                ("Destination", "Library"),
                ("RandomOrder", "True"),
                ("LibraryPosition", "-1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let each = self.sub(after)?;
        let cast = each.get("RepeatSubAbility")?;
        let end = each.get("SubAbility")?;
        require_fields(
            each,
            &[
                ("DB", "RepeatEach"),
                ("RepeatCards", "Card.IsImprinted"),
                ("Zone", "Exile"),
                ("RepeatSubAbility", cast),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(cast)?,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered"),
                ("Controller", "RememberedController"),
                ("ValidSA", "Spell"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        chain.groups.first_mut()?.variable = Some(card_model::VariableTargets::EachPlayer);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ExileForCast(card_model::ExileForCast::ShuffleEachThenNonland),
        })
    }

    /// D-1217. The total is a limit across all spells, not a
    /// selector that independently admits each candidate.
    pub(super) fn shared_cast_limit(&mut self, first: &Record) -> Option<Mode> {
        let amount = first.get("Amount")?;
        let bound = first.get("WithTotalCMC")?;
        let finish = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Play"),
                ("Valid", "Card.YouOwn"),
                ("ValidSA", "Instant,Sorcery"),
                ("WithTotalCMC", bound),
                ("ValidZone", "Graveyard,Hand"),
                ("Amount", amount),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("ReplaceGraveyard", "Exile"),
                ("SubAbility", finish),
            ],
        )?;
        require_fields(
            self.sub(finish)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
            ],
        )?;
        let total = bound.parse().ok()?;
        let count = amount.parse().ok().filter(|n| (2..=10).contains(n))?;
        let exile = self.granted.len() as u16;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedSpellToGraveyard,
            with: ReplaceWith::Exile,
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::PlayNow {
                    from: card_model::PlaySource::HandOrGraveyardSpells { total, exile },
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: Some(count),
                },
                Effect::ThisSpellTo {
                    to: card_model::CardDest::Exile,
                    shuffle: false,
                },
            ]),
        })
    }

    /// D-1349. RememberPlayed selects the fallback for just this
    /// resolution. Nothing persists on the source.
    pub(super) fn permanent_or_land(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("Valid")?;
        let limit = valid.strip_prefix("Permanent.YouOwn+cmcLE")?;
        let land = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Play"),
                ("Valid", valid),
                ("ValidSA", "Spell"),
                ("ValidZone", "Hand"),
                ("WithoutManaCost", "True"),
                ("Amount", "1"),
                ("Optional", "True"),
                ("RememberPlayed", "True"),
                ("SubAbility", land),
            ],
        )?;
        if self.svar(limit)? != "TriggeredCard$CardManaCost" {
            return None;
        }
        let land = self.sub(land)?;
        let cleanup = land.get("SubAbility")?;
        require_fields(
            land,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.YouCtrl"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("Optional", "True"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PlayNow {
                from: card_model::PlaySource::HandPermanentOrLand,
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: Some(1),
            },
        })
    }

    /// CR 608.2g–h. The comparison is with the proposed spell,
    /// even if the underlying card has different characteristics.
    pub(super) fn shared_spell_type_or_token(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidSA")?;
        let limit = valid.strip_prefix("Spell.cmcLT")?;
        let fallback = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Play"),
                (
                    "Valid",
                    "Card.nonLand+YouOwn+sharesCardTypeWith TriggeredCard",
                ),
                ("ValidSA", valid),
                ("ValidZone", "Hand"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("RememberPlayed", "True"),
                ("SubAbility", fallback),
            ],
        )?;
        if self.svar(limit)? != "TriggeredCard$CardManaCost" {
            return None;
        }
        let make = self.sub(fallback)?;
        let token = make.get("TokenScript")?;
        if token.is_empty() || token.contains(',') {
            return None;
        }
        let clear = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("PumpKeywords", "Haste"),
                ("PumpDuration", "EOT"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PlayNow {
                from: PlaySource::HandSharedTypeOrToken {
                    token: token.into(),
                },
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: Some(1),
            },
        })
    }

    /// D-2233. ForgetPlayed ties the fallback to this offer only.
    /// Keep the damaged player's identity on the exile instruction.
    pub(super) fn cast_or_token(&mut self, first: &'a Record) -> Option<Mode> {
        let offer = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("Defined", "TriggeredTarget"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", offer),
            ],
        )?;
        let play = self.sub(offer)?;
        let fallback = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
                ("ForgetPlayed", "True"),
                ("SubAbility", fallback),
            ],
        )?;
        let make = self.sub(fallback)?;
        let token = make.get("TokenScript")?;
        let clear = make.get("SubAbility")?;
        if token.is_empty() || token.contains(',') {
            return None;
        }
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GT0"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::TriggeringPlayer,
                    count: Amount::Fixed(1),
                })),
                Effect::PlayNow {
                    from: PlaySource::ExiledOrToken {
                        token: token.into(),
                    },
                    cast_only: true,
                    spells: Vec::new(),
                    free: false,
                    optional: true,
                    count: Some(1),
                },
            ]),
        })
    }

    /// D-868. This chain clears the imprinted and played sets at
    /// the end. Keep both local to this resolution.
    pub(super) fn cast_or_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let play = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Dig"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("Defined", "You"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("Imprint", "True"),
                ("SubAbility", play),
            ],
        )?;
        let play = self.sub(play)?;
        let damage = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsImprinted"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Exile"),
                ("Controller", "You"),
                ("Optional", "True"),
                ("Amount", "All"),
                ("RememberPlayed", "True"),
                ("ShowCardToActivator", "True"),
                ("SubAbility", damage),
            ],
        )?;
        let damage = self.sub(damage)?;
        let end = damage.get("SubAbility")?;
        let amount = damage.get("NumDmg")?;
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Player.Opponent"),
                ("NumDmg", amount),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        let n = amount.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::You,
                    count: Amount::Fixed(1),
                })),
                Effect::PlayNow {
                    from: PlaySource::ExiledOrDamage(n),
                    cast_only: true,
                    spells: Vec::new(),
                    free: false,
                    optional: true,
                    count: Some(1),
                },
            ]),
        })
    }

    /// D-1286. Keep the looked-at hand private until the cast decision.
    pub(super) fn cast_from_damaged_hand(&mut self, first: &'a Record) -> Option<Mode> {
        let cast = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RevealHand"),
                ("Defined", "TriggeredTarget"),
                ("Look", "True"),
                ("SubAbility", cast),
            ],
        )?;
        let play = self.sub(cast)?;
        // CR 108.4a, 400.3. Each card in this player's hand
        // belongs to them. ValidSA narrows the options to spells.
        let valid @ ("Card.nonLand+OwnedBy TriggeredTarget" | "Card.ControlledBy TriggeredTarget") =
            play.get("Valid")?
        else {
            return None;
        };
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", valid),
                ("ValidZone", "Hand"),
                ("ValidSA", "Spell"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PlayNow {
                from: card_model::PlaySource::LookAtHand(PlayerRef::TriggeringPlayer),
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: Some(1),
            },
        })
    }
}
