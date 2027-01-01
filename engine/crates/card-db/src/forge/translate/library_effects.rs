//! Translate looks, reveals and moves from the top or bottom of a library.
//! The reader distinguishes a private look from a public reveal.

use super::{Chain, PrivateGrant, Rd, Record, Tx, card_type, require_fields};
use card_model::{
    AbilityDef, ActivationZone, AltCost, AltKind, Amount, Body, CardDest, CardType, Cost,
    DelayWindow, Effect, ManaType, Mode, ObjRef, PlayerRef, Selector, Take, TargetFilter, Trigger,
    Who,
};

impl<'a> Tx<'a> {
    /// CR 608.2c. An instruction to exile through a match is distinct
    /// from revealing a batch and then moving it to exile.
    pub(super) fn exile_through_type(&self, first: &Record) -> Option<Mode> {
        let word = first.get("Valid")?;
        let kind = card_type(word)?;
        let card = card_model::describe::with_article(&format!(
            "{} card",
            card_model::describe::card_type(kind)
        ));
        if !self.oracle_says(&format!(
            "target opponent exiles cards from the top of their library until they exile {card}"
        )) {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "DigUntil"),
                ("ValidTgts", "Opponent"),
                ("Valid", word),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Note(Box::new(Effect::ExileThroughType(kind))),
        })
    }

    /// D-2474. The loop tests the latest nonland, but the single
    /// damage event counts actual hand arrivals across iterations.
    pub(super) fn exile_to_hand_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let start = first.get("RepeatSubAbility")?;
        let test = first.get("RepeatPresent")?;
        let repeat_at = super::positive_keyword_number(test.strip_prefix("Card.cmcGE")?)?;
        let damage = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Repeat"),
                ("RepeatSubAbility", start),
                ("RepeatDefined", "Remembered"),
                ("RepeatPresent", test),
                ("RepeatCompare", "EQ1"),
                ("SubAbility", damage),
            ],
        )?;
        let start = self.sub(start)?;
        let dig = start.get("SubAbility")?;
        require_fields(
            start,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", dig),
            ],
        )?;
        let dig = self.sub(dig)?;
        let hand = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "DigUntil"),
                ("Valid", "Card.nonLand"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("ImprintFound", "True"),
                ("SubAbility", hand),
            ],
        )?;
        require_fields(
            self.sub(hand)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
            ],
        )?;
        let damage = self.sub(damage)?;
        let end = damage.get("SubAbility")?;
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("NumDmg", "Imprinted$Amount"),
                ("Defined", "You"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "Cleanup"),
                ("ClearImprinted", "True"),
                ("ClearRemembered", "True"),
            ],
        )?;
        if !self.oracle_says("for each card put into your hand this way") {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileToHandDamage { repeat_at },
        })
    }

    /// CR 701.59c. These mutually exclusive instructions describe
    /// one search. Both branches reveal a card and shuffle.
    pub(super) fn evidence_search(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{CardZone, Condition, HandShown, Picker};
        let next = first.get("SubAbility")?;
        let second = self.sub(next)?;
        let primary = first.get("ChangeType")?;
        let alternate = second.get("ChangeType")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ConditionDefined", "Collected"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("ChangeType", primary),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            second,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ConditionDefined", "Collected"),
                ("ConditionPresent", "Card"),
                ("ChangeType", alternate),
                ("ChangeNum", "1"),
            ],
        )?;
        let mut search = |filter| {
            let cards = self.card_alts(filter, true)?;
            if cards.is_empty() || cards.iter().any(|c| *c == Selector::default()) {
                return None;
            }
            Some(Box::new(Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Library,
                cards,
                count: Amount::Fixed(1),
                must: false,
                to: CardDest::Hand,
                reveal: true,
                shuffle: true,
                optional: false,
                share_land_type: false,
                selection: None,
                by: Picker::Owner,
                shown: HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            }))
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::IfElse {
                test: Condition::EvidenceCollected,
                then: search(alternate)?,
                otherwise: search(primary)?,
            },
        })
    }

    /// D-2542. Only the returned card is forgotten before casting.
    /// Require the entire chain, including the final self-exile.
    pub(super) fn search_distinct_then_cast(&mut self, first: &'a Record) -> Option<Mode> {
        let shuffle = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Library"),
                ("Hidden", "True"),
                ("ChangeNum", "3"),
                ("ChangeType", "Card.MonoColor"),
                ("DifferentNames", "True"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", shuffle),
                ("Shuffle", "False"),
            ],
        )?;
        let shuffle = self.sub(shuffle)?;
        let play = shuffle.get("SubAbility")?;
        require_fields(
            shuffle,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Library"),
                ("ChangeType", "Card.IsRemembered"),
                ("Mandatory", "True"),
                ("ForgetChanged", "True"),
                ("Hidden", "True"),
                ("Chooser", "Opponent"),
                ("Shuffle", "True"),
                ("SubAbility", play),
            ],
        )?;
        let play = self.sub(play)?;
        let exile = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsRemembered"),
                ("ValidZone", "Exile"),
                ("ValidSA", "Spell"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("Amount", "All"),
                ("SubAbility", exile),
            ],
        )?;
        let exile = self.sub(exile)?;
        let clear = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode::search_distinct_then_cast())
    }

    /// CR 608.2c. Exile one at a time rather than revealing or
    /// moving hits directly from the library to the battlefield.
    pub(super) fn mutation_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let x = first.get("Amount")?;
        let next = first.get("SubAbility")?;
        if self.svar(x)? != "Count$TimesMutated" {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "DigUntil"),
                ("Amount", x),
                ("Defined", "You"),
                ("Valid", "Permanent"),
                ("RevealedDestination", "Exile"),
                ("FoundDestination", "Exile"),
                ("RememberFound", "True"),
                ("SubAbility", next),
            ],
        )?;
        let put = self.sub(next)?;
        let clear = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::SetX(Amount::TimesMutated),
                Effect::ExileToPermanents,
            ]),
        })
    }

    /// CR 608.2c,h, 701.20a. Both life instructions precede
    /// the move. Require a single public reveal, never a draw.
    pub(super) fn revealed_creature_life(&mut self, first: &'a Record) -> Option<Mode> {
        let gain = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Creature"),
                ("DestinationZone", "Library"),
                ("LibraryPosition", "0"),
                ("RememberChanged", "True"),
                ("DestinationZone2", "Library"),
                ("LibraryPosition2", "0"),
                ("SubAbility", gain),
            ],
        )?;
        let mut next = gain;
        for (action, amount) in [
            ("GainLife", "Remembered$CardToughness"),
            ("LoseLife", "Remembered$CardPower"),
        ] {
            let life = self.sub(next)?;
            next = life.get("SubAbility")?;
            let n = life.get("LifeAmount")?;
            require_fields(
                life,
                &[("DB", action), ("LifeAmount", n), ("SubAbility", next)],
            )?;
            if self.svar(n)? != amount {
                return None;
            }
        }
        let take = self.sub(next)?;
        let clear = take.get("SubAbility")?;
        require_fields(
            take,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RevealCreatureForLife,
        })
    }

    /// D-1875. The second Dig is limited to exactly the remainder
    /// of the first. Bind both to one private look.
    pub(super) fn look_then_lands(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("DigNum")?;
        let next = first.get("SubAbility")?;
        if self.svar(amount)? != "TriggerObjectsAttackers$Amount"
            || self.trig.amount != Some("TriggerObjectsAttackers$Amount")
        {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", amount),
                ("ChangeNum", "1"),
                ("Optional", "True"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("DestinationZone2", "Library"),
                ("LibraryPosition2", "0"),
                ("SkipReorder", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let next = self.sub(next)?;
        let rest = next.get("DigNum")?;
        let cleanup = next.get("SubAbility")?;
        let count = self
            .svar(rest)?
            .strip_prefix(&format!("SVar${amount}/Minus."))?;
        if self.svar(count)? != "Remembered$Amount" {
            return None;
        }
        require_fields(
            next,
            &[
                ("DB", "Dig"),
                ("DigNum", rest),
                ("ChangeNum", "Any"),
                ("ChangeValid", "Land"),
                ("Tapped", "True"),
                ("DestinationZone", "Battlefield"),
                ("DestinationZone2", "Graveyard"),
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
            effect: Effect::Dig {
                who: PlayerRef::You,
                count: Amount::TriggeringAmount,
                take: Take::OneThenLands,
                cards: Vec::new(),
                to: CardDest::Hand,
                rest: CardDest::Graveyard,
                rest_random: false,
                note_revealed: false,
                reveal: false,
                reveal_taken: false,
                attach_equipment: false,
                entry_counters: None,
            },
        })
    }

    /// D-875. The damaged player owns the library. If a separate
    /// player exiles the top card they must receive both permissions.
    pub(super) fn combat_private_dig(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.combat_source
            || !self.trig.is_player("TriggeredTarget")
            || self.trig.player_is_you
        {
            return None;
        }
        if first.get("SubAbility").is_none()
            && self
                .class_exile_pair()
                .is_some_and(|(dig, _)| core::ptr::eq(first, dig))
        {
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ExileLinkedPrivateTop,
            });
        }
        let mut effects = Vec::new();
        let dig = if first.head() == Some(("DB", "Token")) {
            let token = first.get("TokenScript")?;
            let next = first.get("SubAbility")?;
            require_fields(
                first,
                &[
                    ("DB", "Token"),
                    ("TokenScript", token),
                    ("SubAbility", next),
                ],
            )?;
            if token.is_empty() || token.contains([',', '&', ' ']) {
                return None;
            }
            self.ordinary_token(token);
            effects.push(Effect::CreateToken {
                token: token.into(),
                count: Amount::Fixed(1),
                who: PlayerRef::You,
            });
            self.sub(next)?
        } else {
            first
        };
        let grant = dig.get("SubAbility")?;
        if dig.get("DestinationZone2") == Some("Graveyard") {
            // D-974. A private choice followed by a separate move
            // to the damaged player's graveyard in that owner's order.
            if !effects.is_empty() {
                return None;
            }
            let n = dig.get("DigNum")?;
            require_fields(
                dig,
                &[
                    ("DB", "Dig"),
                    ("DigNum", n),
                    ("Defined", "TriggeredTarget"),
                    ("DestinationZone", "Exile"),
                    ("ExileFaceDown", "True"),
                    ("WithMayLook", "True"),
                    ("SkipReorder", "True"),
                    ("DestinationZone2", "Graveyard"),
                    ("RememberChanged", "True"),
                    ("ChangeValid", "Card"),
                    ("SubAbility", grant),
                ],
            )?;
            let count = n.parse().ok().filter(|&n| n > 0)?;
            let permission = self.private_play_rule(grant, PrivateGrant::Dig)?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PrivateDig {
                    library: PlayerRef::TriggeringPlayer,
                    source_controller: false,
                    count: Amount::Fixed(count),
                    choose_one: true,
                    choose_multiple: None,
                    rest_to_graveyard: true,
                    ordered_bottom: false,
                    permission,
                },
            });
        }
        let mut fields = vec![
            ("DB", "Dig"),
            ("DigNum", "1"),
            ("Defined", "TriggeredTarget"),
            ("ChangeNum", "All"),
            ("DestinationZone", "Exile"),
            ("ExileFaceDown", "True"),
            ("RememberChanged", "True"),
            ("SubAbility", grant),
        ];
        let source_controller = dig.get("DefinedExiler").is_some();
        if source_controller {
            if !self.trig.it.contains(&"TriggeredSource") {
                return None;
            }
            fields.extend([
                ("ForceReveal", "TriggeredSourceController"),
                ("DefinedExiler", "TriggeredSourceController"),
            ]);
        } else {
            fields.push(("WithMayLook", "True"));
        }
        require_fields(dig, &fields)?;
        // D-2733. The lone card is the entire remembered group here.
        // An earlier token action or a separate source controller still
        // requires the card-specific link.
        let link = if !source_controller
            && effects.is_empty()
            && self.trig.this.contains(&"TriggeredSource")
            && self.sub(grant)?.get("RememberObjects") == Some("Remembered")
        {
            PrivateGrant::SelfHit
        } else {
            PrivateGrant::Combat { source_controller }
        };
        let permission = self.private_play_rule(grant, link)?;
        let action = Effect::PrivateDig {
            library: PlayerRef::TriggeringPlayer,
            source_controller,
            count: Amount::Fixed(1),
            choose_one: true,
            choose_multiple: None,
            rest_to_graveyard: false,
            ordered_bottom: false,
            permission,
        };
        let effect = if effects.is_empty() {
            action
        } else {
            effects.push(action);
            Effect::Seq(effects)
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-1066. Exile the whole prefix one card at a time. A
    /// single permission expires as soon as this spell resolves.
    pub(super) fn dig_until_total(&mut self, first: &'a Record) -> Option<Mode> {
        let total = first.get("MinTotalCMC")?;
        let minimum = total.parse().ok().filter(|n| *n > 0)?;
        if first.get("Defined") == Some("Opponent") {
            let exile = Effect::Note(Box::new(Effect::OpponentsExileToManaValue(minimum)));
            if let Some(offer) = first.get("SubAbility") {
                // D-1777. A lasting permission, unlike the immediate cast below.
                require_fields(
                    first,
                    &[
                        ("SP", "DigUntil"),
                        ("Defined", "Opponent"),
                        ("Valid", "Card"),
                        ("FoundDestination", "Exile"),
                        ("RevealedDestination", "Exile"),
                        ("MinTotalCMC", total),
                        ("RememberRevealed", "True"),
                        ("SubAbility", offer),
                    ],
                )?;
                let grant = self.sub(offer)?;
                let permission = grant.get("StaticAbilities")?;
                let cleanup = grant.get("SubAbility")?;
                require_fields(
                    grant,
                    &[
                        ("DB", "Effect"),
                        ("StaticAbilities", permission),
                        ("ForgetOnMoved", "Exile"),
                        ("RememberObjects", "Remembered"),
                        ("SubAbility", cleanup),
                    ],
                )?;
                require_fields(
                    self.sub(permission)?,
                    &[
                        ("Mode", "Continuous"),
                        ("MayPlay", "True"),
                        ("MayPlayWithoutManaCost", "True"),
                        ("Affected", "Card.IsRemembered+nonLand"),
                        ("AffectedZone", "Exile"),
                    ],
                )?;
                require_fields(
                    self.sub(cleanup)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                let index = self.granted.len() as u16;
                self.granted.push(AbilityDef::AlternativeCost(AltCost {
                    kind: AltKind::WithoutManaCost(card_model::FreeCast::Exile { lands: false }),
                    cost: Cost::default(),
                    own_mana: false,
                    only_if: None,
                }));
                return Some(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Seq(vec![
                        exile,
                        Effect::Lasting {
                            abilities: vec![index],
                            about: Some(ObjRef::Noted),
                            until_end_of_turn: true,
                            while_source: false,
                            until_your_next_turn: false,
                            until_your_turn_begins: false,
                            until_your_next_end_step: false,
                        },
                    ]),
                });
            }
            require_fields(
                first,
                &[
                    ("SP", "DigUntil"),
                    ("Defined", "Opponent"),
                    ("FoundDestination", "Exile"),
                    ("RevealedDestination", "Exile"),
                    ("MinTotalCMC", total),
                ],
            )?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: exile,
            });
        }
        let play = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DigUntil"),
                ("Defined", "You"),
                ("Valid", "Card"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("MinTotalCMC", total),
                ("RememberRevealed", "True"),
                ("SubAbility", play),
            ],
        )?;
        let play = self.sub(play)?;
        let clear = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsRemembered"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Exile"),
                ("WithoutManaCost", "True"),
                ("Amount", "All"),
                ("Controller", "You"),
                ("Optional", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileToManaValue(minimum))),
                Effect::PlayNow {
                    from: card_model::PlaySource::Objects(ObjRef::Noted),
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: None,
                },
            ]),
        })
    }

    /// D-1209, D-2337. Bind the conditional second Dig to the
    /// one card just revealed. Only a miss offers a choice.
    pub(super) fn reveal_or_bottom(&mut self, first: &'a Record) -> Option<Mode> {
        let hand = first.head() == Some(("AB", "Dig"));
        let valid = first.get("ChangeValid")?;
        let types: Vec<_> = valid.split(',').map(card_type).collect::<Option<_>>()?;
        if !hand && types.len() != 1
            || types.iter().enumerate().any(|(i, t)| {
                types[..i].contains(t)
                    || matches!(t, CardType::Instant | CardType::Sorcery | CardType::Kindred)
            })
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("DigNum", "1"),
            ("ChangeNum", "All"),
            ("Reveal", "True"),
            ("ChangeValid", valid),
            ("LibraryPosition2", "0"),
            ("RememberChanged", "True"),
            ("SubAbility", next),
        ];
        let to = if hand {
            fields.extend([
                ("AB", "Dig"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("DestinationZone", "Hand"),
                ("DestinationZone2", "Library"),
            ]);
            CardDest::Hand
        } else {
            fields.extend([("DB", "Dig"), ("DestinationZone", "Battlefield")]);
            CardDest::Battlefield { tapped: false }
        };
        require_fields(first, &fields)?;
        let miss = self.sub(next)?;
        let cleanup = miss.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Dig"),
            ("DigNum", "1"),
            ("Optional", "True"),
            ("DestinationZone", "Library"),
            ("LibraryPosition", "-1"),
            ("LibraryPosition2", "0"),
            ("SubAbility", cleanup),
        ];
        if hand {
            fields.extend([
                ("ConditionDefined", "Remembered"),
                ("ConditionNotPresent", "Card"),
            ]);
        } else {
            let number = miss.get("ConditionCheckSVar")?;
            if self.svar(number) != Some("Remembered$Amount") {
                return None;
            }
            fields.extend([
                ("ConditionCheckSVar", number),
                ("ConditionSVarCompare", "EQ0"),
            ]);
        }
        require_fields(miss, &fields)?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if !self.oracle_says("reveal the top card") || !self.oracle_says("otherwise, you may put") {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Dig {
                note_revealed: false,
                who: PlayerRef::You,
                count: Amount::Fixed(1),
                reveal: true,
                take: Take::MatchOrBottom,
                cards: vec![Selector {
                    types,
                    ..Selector::default()
                }],
                to,
                reveal_taken: false,
                rest: CardDest::Stay,
                rest_random: false,
                attach_equipment: false,
                entry_counters: None,
            },
        })
    }

    /// D-2159. The three instructions share a player, remembered
    /// set and destination. Only a spell may be cast from that set.
    pub(super) fn exile_top_and_random(&mut self, first: &'a Record) -> Option<Mode> {
        let mut next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("ValidTgts", "Opponent"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        for zone in ["Graveyard", "Hand"] {
            let random = self.sub(next)?;
            next = random.get("SubAbility")?;
            require_fields(
                random,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", zone),
                    ("Destination", "Exile"),
                    ("DefinedPlayer", "Targeted"),
                    ("Mandatory", "True"),
                    ("ChangeNum", "1"),
                    ("Hidden", "True"),
                    ("AtRandom", "True"),
                    ("RememberChanged", "True"),
                    ("SubAbility", next),
                ],
            )?;
        }
        let play = self.sub(next)?;
        let clear = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.IsRemembered"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Exile"),
                ("Amount", "1"),
                ("Optional", "True"),
                ("WithoutManaCost", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileTopAndRandom)),
                Effect::PlayNow {
                    from: card_model::PlaySource::Objects(ObjRef::Noted),
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: Some(1),
                },
            ]),
        })
    }

    /// CR 603.12, 701.3. Keep the actual Equipment entrants for
    /// a separate trigger, then make both choices on resolution.
    pub(super) fn dig_reflexive_equipment(&mut self, first: &'a Record) -> Option<Mode> {
        let count = first.get("DigNum")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Dig"),
                ("DigNum", count),
                ("ChangeNum", "Any"),
                ("ChangeValid", "Equipment"),
                ("DestinationZone", "Battlefield"),
                ("RestRandomOrder", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let trigger = self.sub(next)?;
        let choose = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("DB", "ImmediateTrigger"),
                ("Execute", choose),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Equipment"),
                ("ConditionCompare", "GE1"),
            ],
        )?;
        let choice = self.sub(choose)?;
        let choices = choice.get("Choices")?;
        let kind = choices
            .strip_prefix("Creature.")?
            .strip_suffix("+YouCtrl")?;
        let attach = choice.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Choices", choices),
            ("Amount", "1"),
            ("ConditionDefined", "Remembered"),
            ("ConditionPresent", "Equipment"),
            ("ConditionCompare", "GE1"),
            ("SubAbility", attach),
        ];
        if let Some(title) = choice.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(choice, &fields)?;
        let attach = self.sub(attach)?;
        let cleanup = attach.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Attach"),
            ("Choices", "Equipment.YouCtrl+IsRemembered"),
            ("Defined", "ChosenCard"),
            ("Optional", "True"),
            ("SubAbility", cleanup),
        ];
        if let Some(title) = attach.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(attach, &fields)?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        // "One of them" refers to the entrants even if control of
        // one changes before this trigger resolves (CR 400.7).
        if !card_model::is_creature_type(kind)
            || !self.oracle_says("look at the top")
            || self.oracle_says("reveal the top")
            || !self.oracle_says("random order")
            || !self.oracle_says("when you put one or more equipment onto the battlefield this way, you may attach one of them to ")
            || !["a","an"].iter().any(|article| self.oracle_says(
                &format!("to {article} {} you control.",kind.to_lowercase())))
        {
            return None;
        }
        let look = Effect::Dig {
            note_revealed: false,
            who: PlayerRef::You,
            count: Amount::Fixed(count.parse().ok().filter(|n| *n > 0)?),
            reveal: false,
            take: Take::Any,
            cards: self.card_alts("Equipment", true)?,
            to: CardDest::Battlefield { tapped: false },
            reveal_taken: false,
            attach_equipment: false,
            entry_counters: None,
            rest: CardDest::LibraryBottom,
            rest_random: true,
        };
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Reflexive,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::AttachNotedEquipment(kind.to_string()),
            }),
            intervening_if: None,
            once_each_turn: false,
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(look)),
                Effect::DelayedTrigger {
                    ability,
                    window: DelayWindow::ReflexiveEquipment,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Noted),
                    one: false,
                    every_time: false,
                },
            ]),
        })
    }

    /// D-1048. The second choice is optional because ChooseCard
    /// has no Mandatory flag (Forge effects §27).
    pub(super) fn dig_attachment(&mut self, first: &'a Record) -> Option<Mode> {
        let (head, "Dig") = first.head()? else {
            return None;
        };
        let n = first.get("DigNum")?;
        let valid = first.get("ChangeValid")?;
        if !matches!(valid, "Aura,Equipment" | "Equipment,Aura" | "Equipment") {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (head, "Dig"),
                ("DigNum", n),
                ("ChangeNum", "1"),
                ("Optional", "True"),
                ("ChangeValid", valid),
                ("DestinationZone", "Battlefield"),
                ("DestinationZone2", "Library"),
                ("LibraryPosition", "-1"),
                ("RestRandomOrder", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let choose = self.sub(next)?;
        let attach = choose.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Choices", "Creature.YouCtrl"),
            ("Amount", "1"),
            ("ConditionDefined", "Remembered"),
            ("ConditionPresent", "Equipment"),
            ("ConditionCompare", "GE1"),
            ("SubAbility", attach),
        ];
        if let Some(title) = choose.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(choose, &fields)?;
        let attach = self.sub(attach)?;
        let clear = attach.get("SubAbility")?;
        require_fields(
            attach,
            &[
                ("DB", "Attach"),
                ("Object", "Remembered"),
                ("Defined", "ChosenCard"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Equipment"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        if self.oracle_says("reveal the top")
            || !self.oracle_says("look at the top")
            || !self.oracle_says("you may attach")
            || !self.oracle_says("random order")
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Dig {
                note_revealed: false,
                who: PlayerRef::You,
                count: Amount::Fixed(n.parse().ok().filter(|k| *k > 0)?),
                reveal: false,
                take: Take::UpTo(1),
                cards: self.card_alts(valid, true)?,
                to: CardDest::Battlefield { tapped: false },
                reveal_taken: false,
                attach_equipment: true,
                entry_counters: None,
                rest: CardDest::LibraryBottom,
                rest_random: true,
            },
        })
    }

    /// D-1061. Complementary tests for a single card still in
    /// the library are one move, with counters specified on entry.
    pub(super) fn dig_entry_counters(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let count = first.get("DigNum")?;
        let prompt = first.get("PrimaryPrompt")?;
        require_fields(
            first,
            &[
                ("SP", "Dig"),
                ("DigNum", count),
                ("ChangeNum", "1"),
                ("Optional", "True"),
                ("ChangeValid", "Creature"),
                ("PrimaryPrompt", prompt),
                ("DestinationZone", "Library"),
                ("LibraryPosition", "0"),
                ("RememberChanged", "True"),
                ("RestRandomOrder", "True"),
                ("SubAbility", next),
            ],
        )?;
        if self.oracle_says("reveal the top")
            || !self.oracle_says("look at the top")
            || !self.oracle_says("random order")
        {
            return None;
        }
        let plain = self.sub(next)?;
        let plain_test = plain.get("ConditionPresent")?;
        let limit = plain_test.strip_prefix("Creature.cmcGT")?;
        let low = plain.get("SubAbility")?;
        require_fields(
            plain,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "All"),
                ("Destination", "Battlefield"),
                ("Defined", "Remembered"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", plain_test),
                ("SubAbility", low),
            ],
        )?;
        let bonus = self.sub(low)?;
        let clear = bonus.get("SubAbility")?;
        let n = bonus.get("WithCountersAmount")?;
        require_fields(
            bonus,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "All"),
                ("Destination", "Battlefield"),
                ("Defined", "Remembered"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", &format!("Creature.cmcLE{limit}")),
                ("WithCountersType", "P1P1"),
                ("WithCountersAmount", n),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Dig {
                note_revealed: false,
                who: PlayerRef::You,
                count: Amount::Fixed(count.parse().ok().filter(|k| *k > 0)?),
                reveal: false,
                take: Take::UpTo(1),
                cards: self.card_alts("Creature", true)?,
                to: CardDest::Battlefield { tapped: false },
                reveal_taken: false,
                attach_equipment: false,
                entry_counters: Some(card_model::EntryCounterBonus {
                    max_mana_value: limit.parse().ok()?,
                    number: n.parse().ok().filter(|k| *k > 0)?,
                }),
                rest: CardDest::LibraryBottom,
                rest_random: true,
            },
        })
    }

    /// D-1830. Only the bottom card. No ordering, selection or
    /// private look at anything still in a library.
    pub(super) fn bottom_exile(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let mut fields = vec![
            (root, "ChangeZoneAll"),
            ("Origin", "Library"),
            ("Destination", "Exile"),
            ("ChangeType", "Card.BottomLibrary"),
        ];
        let (targets, who, permission) = match root {
            "DB" => {
                let grant = first.get("SubAbility")?;
                fields.extend([
                    ("Defined", "Opponent"),
                    ("ExileFaceDown", "True"),
                    ("RememberChanged", "True"),
                    ("SubAbility", grant),
                ]);
                require_fields(first, &fields)?;
                let rule = self.private_play_rule(grant, PrivateGrant::OpponentBottom)?;
                if !rule.permanent_only {
                    return None;
                }
                (Vec::new(), PlayerRef::EachOpponent, Some(rule))
            }
            "AB" => {
                fields.extend([("Cost", first.get("Cost")?), ("ValidTgts", "Opponent")]);
                require_fields(first, &fields)?;
                (vec![TargetFilter::Opponent], PlayerRef::Target(0), None)
            }
            _ => return None,
        };
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::ExileBottom { who, permission },
        })
    }

    /// CR 406.3, 601.2e. A private look and exile of the entire
    /// group. Only play permission depends on the subtype.
    pub(super) fn controlled_private_dig(&mut self, first: &'a Record) -> Option<Mode> {
        let grant = first.get("SubAbility")?;
        let n = first.get("DigNum")?;
        let count = Amount::Fixed(n.parse().ok().filter(|n| *n > 0)?);
        require_fields(
            first,
            &[
                ("SP", "Dig"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("ExileFaceDown", "True"),
                ("WithMayLook", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let permission = self.private_play_rule(grant, PrivateGrant::ControlledDig)?;
        if permission.cast_only || permission.spend != card_model::ExileSpend::Normal {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PrivateDig {
                library: PlayerRef::You,
                source_controller: false,
                count,
                choose_one: false,
                choose_multiple: None,
                rest_to_graveyard: false,
                ordered_bottom: false,
                permission,
            },
        })
    }

    /// D-1215. A private look at your library followed by the
    /// ordinary Dig defaults of one card and an ordered bottom.
    pub(super) fn own_private_dig(&mut self, first: &'a Record) -> Option<Mode> {
        let grant = first.get("SubAbility")?;
        let n = first.get("DigNum")?;
        let count = n.parse().ok().filter(|n| *n > 0)?;
        let mut fields = vec![
            ("AB", "Dig"),
            ("Cost", first.get("Cost")?),
            ("Defined", "You"),
            ("DigNum", n),
            ("DestinationZone", "Exile"),
            ("ExileFaceDown", "True"),
            ("WithMayLook", "True"),
            ("RememberChanged", "True"),
            ("SubAbility", grant),
        ];
        for (k, v) in [
            ("Planeswalker", "True"),
            ("ChangeNum", "1"),
            ("ChangeValid", "Card"),
            ("DestinationZone2", "Library"),
            ("LibraryPosition2", "-1"),
        ] {
            if first.get(k).is_some() {
                fields.push((k, v));
            }
        }
        require_fields(first, &fields)?;
        if self.oracle_says("random order") || self.oracle_says("reveal the top") {
            return None;
        }
        let permission = self.private_play_rule(grant, PrivateGrant::OwnDig)?;
        if !permission.creature_only || permission.spend != card_model::ExileSpend::Normal {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PrivateDig {
                library: PlayerRef::You,
                source_controller: false,
                count: Amount::Fixed(count),
                choose_one: true,
                choose_multiple: None,
                rest_to_graveyard: false,
                ordered_bottom: true,
                permission,
            },
        })
    }

    /// D-874. Dig defaults the second destination to the bottom.
    /// More than one remaining card requires an explicit random order.
    pub(super) fn private_dig(&mut self, first: &'a Record) -> Option<Mode> {
        let grant = first.get("SubAbility")?;
        let (head, "Dig") = first.head()? else {
            return None;
        };
        let n = first.get("DigNum")?;
        let count = if n == "X"
            && self.has_x_cost
            && !self.in_trigger
            && self.svar("X")? == "Count$xPaid"
        {
            Amount::X
        } else {
            Amount::Fixed(n.parse().ok().filter(|x| *x > 0)?)
        };
        let active = first.get("Defined") == Some("ActivePlayer");
        let mut fields = vec![
            (head, "Dig"),
            if active {
                ("Defined", "ActivePlayer")
            } else {
                ("ValidTgts", "Opponent")
            },
            ("DigNum", n),
            ("DestinationZone", "Exile"),
            ("ExileFaceDown", "True"),
            ("WithMayLook", "True"),
            ("RememberChanged", "True"),
            ("SubAbility", grant),
        ];
        let choose = match first.get("ChangeNum")? {
            "All" => {
                fields.push(("ChangeNum", "All"));
                None
            }
            text => {
                let n = text.parse::<u32>().ok().filter(|&n| n > 0)?;
                if n > 1 && !matches!(count, Amount::Fixed(total) if n < total) {
                    return None;
                }
                fields.extend([
                    ("ChangeNum", text),
                    ("DestinationZone2", "Library"),
                    ("ChangeValid", "Card"),
                ]);
                if first.get("LibraryPosition").is_some() {
                    fields.push(("LibraryPosition", "-1"));
                }
                if first.get("LibraryPosition2").is_some() {
                    fields.push(("LibraryPosition2", "-1"));
                }
                if !matches!(count, Amount::Fixed(total) if total.saturating_sub(n) <= 1)
                    || first.get("RestRandomOrder").is_some()
                {
                    fields.push(("RestRandomOrder", "True"));
                }
                Some(n)
            }
        };
        require_fields(first, &fields)?;
        // D-2302. An explicit look at the active player's one card
        // precedes exile. No target, selection of a subset or reordering.
        let (targets, library, choose, origin) = if active {
            if count != Amount::Fixed(1)
                || choose.is_some()
                || !self.oracle_says("look at the top card")
            {
                return None;
            }
            (vec![], PlayerRef::Active, Some(1), PrivateGrant::Active)
        } else {
            (
                vec![TargetFilter::Opponent],
                PlayerRef::Target(0),
                choose,
                PrivateGrant::Dig,
            )
        };
        let permission = self.private_play_rule(grant, origin)?;
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::PrivateDig {
                library,
                source_controller: false,
                count,
                choose_one: choose == Some(1),
                choose_multiple: choose.filter(|&n| n > 1),
                rest_to_graveyard: false,
                ordered_bottom: false,
                permission,
            },
        })
    }

    /// D-691. The loop is controlled solely by whether the optional
    /// life cost was paid. All looks, placements and the final shuffle
    /// must refer to exactly the same group size.
    pub(super) fn repeat_look(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("PeekAmount")?;
        let count = n.parse::<u32>().ok().filter(|v| *v >= 2)?;
        let repeat = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "PeekAndReveal"),
                ("PeekAmount", n),
                ("NoReveal", "True"),
                ("RememberPeeked", "True"),
                ("SubAbility", repeat),
            ],
        )?;
        let repeat = self.sub(repeat)?;
        let check = repeat.get("RepeatCheckSVar")?;
        let pay = repeat.get("RepeatSubAbility")?;
        let shuffle = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "Repeat"),
                ("RepeatCheckSVar", check),
                ("RepeatSVarCompare", "EQ0"),
                ("RepeatSubAbility", pay),
                ("SubAbility", shuffle),
            ],
        )?;
        if self.svar(check)? != "Number$0" {
            return None;
        }
        let pay = self.sub(pay)?;
        let cost = pay.get("UnlessCost")?;
        let life = cost
            .strip_prefix("PayLife<")?
            .strip_suffix('>')?
            .parse::<u32>()
            .ok()
            .filter(|v| *v > 0)?;
        let clear = pay.get("SubAbility")?;
        require_fields(
            pay,
            &[
                ("DB", "StoreSVar"),
                ("SVar", check),
                ("Type", "Number"),
                ("Expression", "1"),
                ("UnlessPayer", "You"),
                ("UnlessCost", cost),
                ("UnlessResolveSubs", "WhenPaid"),
                ("SubAbility", clear),
            ],
        )?;
        let clear = self.sub(clear)?;
        let bottom = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", bottom),
            ],
        )?;
        let bottom = self.sub(bottom)?;
        let again = bottom.get("SubAbility")?;
        require_fields(
            bottom,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("DestinationZone", "Library"),
                ("LibraryPosition", "-1"),
                ("NoLooking", "True"),
                ("SubAbility", again),
            ],
        )?;
        require_fields(
            self.sub(again)?,
            &[
                ("DB", "PeekAndReveal"),
                ("PeekAmount", n),
                ("NoReveal", "True"),
                ("RememberPeeked", "True"),
            ],
        )?;
        let shuffle = self.sub(shuffle)?;
        let reset = shuffle.get("SubAbility")?;
        require_fields(
            shuffle,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("LibraryPosition", "0"),
                ("ChangeType", "Card.IsRemembered"),
                ("ChangeNum", n),
                ("SubAbility", reset),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("NoReveal", "True"),
                ("NoLooking", "True"),
                ("Reorder", "True"),
            ],
        )?;
        let reset = self.sub(reset)?;
        let cleanup = reset.get("SubAbility")?;
        require_fields(
            reset,
            &[
                ("DB", "StoreSVar"),
                ("SVar", check),
                ("Type", "Number"),
                ("Expression", "0"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::RepeatLook { count, life },
        })
    }

    /// D-684. Check the complete choice, conditional move and cleanup.
    pub(super) fn reveal_hand_or_top(&mut self, first: &'a Record) -> Option<Mode> {
        let pick = Rd::new(first, "ChooseCard");
        pick.get("Cost")?;
        pick.get("ChoiceTitle");
        if pick.get("Mandatory") != Some("True")
            || pick.get("ChoiceZone") != Some("Hand,Library")
            || pick.get("PlayerTurn") != Some("True")
            || pick.get("Reveal") != Some("True")
            || pick.get("Choices") != Some("Card.TopLibrary+YouOwn,Card.YouOwn+inZoneHand")
        {
            return None;
        }
        let put = self.sub(pick.get("SubAbility")?)?;
        pick.finish(&mut self.blockers);
        let clean = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ChosenCard"),
                ("Origin", "Library,Hand"),
                ("ConditionDefined", "ChosenCard"),
                ("ConditionPresent", "Creature"),
                ("Destination", "Battlefield"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RevealHandOrTop,
        })
    }

    /// CR 701.20e, 608.2c. The descending Dig counts describe
    /// distinct cards from one look. Reading the top card again
    /// would exile the second card of a two-card library.
    pub(super) fn divide_three(
        &mut self,
        first: &'a Record,
        chain: &mut Chain,
    ) -> Option<Option<&'a Record>> {
        use card_model::ThreeDestinations::*;
        let hand = Rd::new(first, "Dig three");
        let second = Rd::new(self.sub(hand.get("SubAbility")?)?, "Dig two");
        if hand.get("DigNum") != Some("3")
            || hand.get("ChangeNum") != Some("1")
            || hand.get("LibraryPosition2") != Some("0")
            || hand.get("SkipReorder") != Some("True")
            || !matches!(hand.get("NoReveal"), None | Some("True"))
            || second.rec.head() != Some(("DB", "Dig"))
            || second.get("DigNum") != Some("2")
            || second.get("ChangeNum") != Some("1")
            || !matches!(second.get("NoReveal"), None | Some("True"))
            || self.oracle_says("reveal the top")
            || self.oracle_says("random order")
        {
            return None;
        }
        let mut next = None;
        let places = match (
            second.get("DestinationZone"),
            second.get("LibraryPosition"),
            second.get("LibraryPosition2"),
            second.get("SubAbility"),
        ) {
            (Some("Graveyard"), None, None, None) => HandGraveyardBottom,
            (Some("Library"), Some("0"), None, None) => HandTopBottom,
            (Some("Library"), None, Some("0"), Some(name)) => {
                let last = Rd::new(self.sub(name)?, "Dig one");
                if last.rec.head() != Some(("DB", "Dig"))
                    || last.get("DigNum") != Some("1")
                    || last.get("ChangeNum") != Some("All")
                    || last.get("NoReveal") != Some("True")
                    || last.get("DestinationZone") != Some("Exile")
                    || last.get("NoLooking") != Some("True")
                    || last.get("SkipReorder") != Some("True")
                    || last.get("RememberChanged") != Some("True")
                {
                    return None;
                }
                next = Some(self.sub(last.get("SubAbility")?)?);
                last.finish(&mut self.blockers);
                HandBottomExile
            }
            _ => return None,
        };
        hand.finish(&mut self.blockers);
        second.finish(&mut self.blockers);
        let mut effect = Effect::DivideThree(places);
        if places == HandBottomExile {
            effect = self.note(effect, "Dig", chain)?;
        }
        chain.effects.push(effect);
        Some(next)
    }

    /// D-1746. Read the public reveal, optional choice and both
    /// destinations together. The announced X controls both counts.
    pub(super) fn opposing_reveal_choice(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.has_x_cost
            || self.from_zone != ActivationZone::Battlefield
            || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "PeekAndReveal"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", "Opponent"),
                ("PeekAmount", "X"),
                ("NoPeek", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let pick = self.sub(next)?;
        let selected = pick.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Defined", "You"),
            ("Amount", "1"),
            ("Choices", "Permanent.nonLand+cmcLEX+IsRemembered"),
            ("ChoiceZone", "Library"),
            ("SubAbility", selected),
        ];
        if let Some(title) = pick.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(pick, &fields)?;
        let put = self.sub(selected)?;
        let rest = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
                ("Defined", "ChosenCard"),
                ("SubAbility", rest),
            ],
        )?;
        let bottom = self.sub(rest)?;
        let clean = bottom.get("SubAbility")?;
        require_fields(
            bottom,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsRemembered"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("LibraryPosition", "-1"),
                ("RandomOrder", "True"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Dig {
                who: PlayerRef::Target(0),
                count: Amount::X,
                reveal: true,
                take: Take::OneUnderYourControl,
                cards: vec![Selector::nonland_permanent_up_to_x()],
                to: CardDest::Battlefield { tapped: false },
                note_revealed: false,
                attach_equipment: false,
                entry_counters: None,
                reveal_taken: false,
                rest: CardDest::LibraryBottom,
                rest_random: true,
            },
        })
    }

    /// D-1855. Complete the scry before offering to reveal the
    /// resulting top card, without an extra private look.
    pub(super) fn scry_then_reveal(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("ScryNum")?;
        let peek = first.get("SubAbility")?;
        require_fields(
            first,
            &[("SP", "Scry"), ("ScryNum", n), ("SubAbility", peek)],
        )?;
        let peek = self.sub(peek)?;
        let draw = peek.get("SubAbility")?;
        require_fields(
            peek,
            &[
                ("DB", "PeekAndReveal"),
                ("RevealOptional", "True"),
                ("NoPeek", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let kind = draw.get("ConditionPresent")?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", kind),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let kind = card_type(kind.strip_prefix("Card.")?)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Scry {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n.parse::<u32>().ok().filter(|&n| n > 0)?),
                },
                Effect::May(Box::new(Effect::RevealTopForDraw(kind))),
            ]),
        })
    }

    /// D-706. A private look ends in a choice between
    /// destinations. No optional branch can inspect a new top card.
    pub(super) fn peek_destinations(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let head = self.sub(next)?;
        let n = first.get("PeekAmount")?;
        let mut fields = vec![
            (root, "PeekAndReveal"),
            ("PeekAmount", n),
            ("SubAbility", next),
        ];
        if first.get("Defined").is_some() {
            fields.push(("Defined", "You"));
        }
        let effect = if let Some(filter) = first.get("RevealValid") {
            if n != "1" {
                return None;
            }
            fields.extend([
                ("RevealValid", filter),
                ("RevealOptional", "True"),
                ("RememberRevealed", "True"),
            ]);
            require_fields(first, &fields)?;
            let followup = head.get("SubAbility")?;
            require_fields(
                head,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Remembered"),
                    ("Origin", "Library"),
                    ("Destination", "Hand"),
                    ("SubAbility", followup),
                ],
            )?;
            let action = self.sub(followup)?;
            let cards = self.card_alts(filter, true)?;
            if cards.is_empty()
                || cards
                    .iter()
                    .any(|s| s.controller != Who::Any || s.noted.is_some())
            {
                return None;
            }
            if root == "DB" && self.in_trigger && action.head() == Some(("DB", "Token")) {
                self.token_after_taking(action, cards)?
            } else {
                let decline = action;
                let cleanup = decline.get("SubAbility")?;
                require_fields(
                    decline,
                    &[
                        ("DB", "ChangeZone"),
                        ("Defined", "TopOfLibrary"),
                        ("Origin", "Library"),
                        ("Destination", "Graveyard"),
                        ("Optional", "True"),
                        ("ConditionDefined", "Remembered"),
                        ("ConditionPresent", "Card"),
                        ("ConditionCompare", "EQ0"),
                        ("SubAbility", cleanup),
                    ],
                )?;
                require_fields(
                    self.sub(cleanup)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                Effect::PeekTakeOrLeave { cards }
            }
        } else {
            fields.extend([("NoReveal", "True"), ("RememberPeeked", "True")]);
            require_fields(first, &fields)?;
            let count = n.parse::<u32>().ok().filter(|&n| n > 0)?;
            let select = head.get("DB") == Some("ChooseCard");
            let land = if select {
                let to_land = head.get("SubAbility")?;
                require_fields(
                    head,
                    &[
                        ("DB", "ChooseCard"),
                        ("Defined", "You"),
                        ("Amount", "1"),
                        ("ChoiceTitle", head.get("ChoiceTitle")?),
                        ("Choices", "Card.IsRemembered"),
                        ("Mandatory", "True"),
                        ("ChoiceZone", "Library"),
                        ("SubAbility", to_land),
                    ],
                )?;
                self.sub(to_land)?
            } else if count == 1 {
                head
            } else {
                return None;
            };
            let hand = land.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ConditionDefined", "Remembered"),
                ("Tapped", "True"),
                ("Optional", "True"),
                ("SubAbility", hand),
            ];
            if select {
                fields.extend([
                    ("Defined", "ChosenCard"),
                    ("ConditionPresent", "Card.Land+ChosenCard"),
                    ("ConditionCompare", "EQ1"),
                ]);
            } else {
                fields.extend([
                    ("Defined", "Remembered"),
                    ("ConditionPresent", "Land"),
                    ("ConditionCompare", "GE1"),
                    ("ForgetChanged", "True"),
                ]);
            }
            require_fields(land, &fields)?;
            let take = self.sub(hand)?;
            let tail = take.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("SubAbility", tail),
            ];
            let mut clear = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
            let cleanup = if select {
                fields.extend([
                    ("Defined", "ChosenCard"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", "Card.ChosenCard+inZoneBattlefield"),
                    ("ConditionCompare", "EQ0"),
                ]);
                clear.push(("ClearChosenCard", "True"));
                let rest = self.sub(tail)?;
                let end = rest.get("SubAbility")?;
                require_fields(
                    rest,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("ChangeType", "Card.IsRemembered"),
                        ("Origin", "Library"),
                        ("Destination", "Library"),
                        ("LibraryPosition", "-1"),
                        ("RandomOrder", "True"),
                        ("SubAbility", end),
                    ],
                )?;
                end
            } else {
                fields.push(("Defined", "Remembered"));
                tail
            };
            require_fields(take, &fields)?;
            require_fields(self.sub(cleanup)?, &clear)?;
            Effect::PeekLandOrHand { count }
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-1775. The peeked card and the optionally revealed
    /// card have separate lifetimes, both ending in this chain.
    pub(super) fn peek_for_mana(&mut self, first: &'a Record) -> Option<Mode> {
        let reveal = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "PeekAndReveal"),
                ("Defined", "You"),
                ("NoReveal", "True"),
                ("RememberPeeked", "True"),
                ("SubAbility", reveal),
            ],
        )?;
        let show = self.sub(reveal)?;
        let compare = show.get("ConditionSVarCompare")?;
        let check = show.get("ConditionCheckSVar")?;
        let mana = show.get("SubAbility")?;
        require_fields(
            show,
            &[
                ("DB", "PeekAndReveal"),
                ("Defined", "You"),
                ("NoPeek", "True"),
                ("RevealOptional", "True"),
                ("ImprintRevealed", "True"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", compare),
                ("SubAbility", mana),
            ],
        )?;
        if self.svar(check)? != "Remembered$ChromaSource" {
            return None;
        }
        let symbols = compare.strip_prefix("GE")?.parse().ok()?;
        let add = self.sub(mana)?;
        let amount = add.get("Amount")?;
        let hand = add.get("SubAbility")?;
        require_fields(
            add,
            &[
                ("DB", "ManaReflected"),
                ("Produced", "Combo"),
                ("ReflectProperty", "Is"),
                ("ColorOrType", "Color"),
                ("Amount", amount),
                ("Valid", "Defined.Imprinted"),
                ("ConditionDefined", "Imprinted"),
                ("ConditionPresent", "Card"),
                ("SubAbility", hand),
            ],
        )?;
        let count = amount.parse().ok()?;
        if symbols == 0 || count == 0 {
            return None;
        }
        let take = self.sub(hand)?;
        let clear = take.get("SubAbility")?;
        require_fields(
            take,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("Defined", "Remembered"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RevealForMana { symbols, count },
        })
    }

    fn optional_reveal_to_hand(cards: Vec<Selector>) -> Effect {
        Effect::Dig {
            attach_equipment: false,
            note_revealed: false,
            entry_counters: None,
            who: PlayerRef::You,
            count: Amount::Fixed(1),
            reveal: false,
            take: Take::UpTo(1),
            cards,
            to: CardDest::Hand,
            reveal_taken: true,
            rest: CardDest::Stay,
            rest_random: false,
        }
    }

    /// CR 614.6. Test entry into hand, not the initial reveal.
    fn token_after_taking(&mut self, token: &'a Record, cards: Vec<Selector>) -> Option<Effect> {
        let script = token.get("TokenScript")?;
        let transform = token.get("SubAbility")?;
        require_fields(
            token,
            &[
                ("DB", "Token"),
                ("TokenScript", script),
                ("TokenOwner", "You"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.inZoneHand"),
                ("ConditionCompare", "EQ1"),
                ("SubAbility", transform),
            ],
        )?;
        let flip = self.sub(transform)?;
        let clear = flip.get("SubAbility")?;
        require_fields(
            flip,
            &[
                ("DB", "SetState"),
                ("Defined", "Self"),
                ("Mode", "Transform"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.inZoneHand"),
                ("ConditionCompare", "EQ1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(script);
        Some(Effect::Seq(vec![
            Effect::Note(Box::new(Self::optional_reveal_to_hand(cards))),
            Effect::If {
                test: card_model::Condition::Compare {
                    amount: Amount::Noted(Vec::new()),
                    cmp: card_model::Cmp::Exactly,
                    n: 1,
                },
                then: Box::new(Effect::Seq(vec![
                    Effect::CreateToken {
                        token: script.into(),
                        count: Amount::Fixed(1),
                        who: PlayerRef::You,
                    },
                    Effect::Transform { what: ObjRef::This },
                ])),
            },
        ]))
    }

    /// CR 701.20e. Fold only a complete, closed one-card look,
    /// reveal and move. No other instruction can see the reveal set.
    pub(super) fn peek_to_hand(&mut self, first: &'a Record) -> Option<Mode> {
        let look = Rd::new(first, "PeekAndReveal");
        if first.get("AB").is_some() {
            // The activation parser checks the loyalty cost.
            look.get("Cost")?;
            look.get("Planeswalker")?;
        }
        let next = Rd::new(self.sub(look.get("SubAbility")?)?, "ChangeZone");
        let clear = Rd::new(self.sub(next.get("SubAbility")?)?, "Cleanup");
        let filter = look.get("RevealValid")?;
        if look.get("PeekAmount") != Some("1")
            || look.get("RevealOptional") != Some("True")
            || look.get("RememberRevealed") != Some("True")
            || next.rec.head() != Some(("DB", "ChangeZone"))
            || next.get("Origin") != Some("Library")
            || next.get("Destination") != Some("Hand")
            || next.get("Defined") != Some("TopOfLibrary")
            || next.get("ConditionDefined") != Some("Remembered")
            || next.get("ConditionPresent") != Some(filter)
            || next.get("ConditionCompare") != Some("EQ1")
            || clear.rec.head() != Some(("DB", "Cleanup"))
            || clear.get("ClearRemembered") != Some("True")
        {
            return None;
        }
        for reader in [look, next, clear] {
            reader.finish(&mut self.blockers);
        }
        let cards = self.card_alts(filter, true)?;
        if cards
            .iter()
            .any(|s| s.controller != Who::Any || s.noted.is_some())
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Self::optional_reveal_to_hand(cards),
        })
    }

    /// D-1054. One owner choice for each permanent, then
    /// a single batch. The imprint is local to this instruction.
    pub(super) fn owner_library_ends(&mut self, first: &'a Record) -> Option<Mode> {
        let imprint = first.get("ImprintCards")?;
        let players = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Pump"),
                ("ImprintCards", imprint),
                ("SubAbility", players),
            ],
        )?;
        let players = self.sub(players)?;
        let cards = players.get("RepeatSubAbility")?;
        let cleanup = players.get("SubAbility")?;
        require_fields(
            players,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "ImprintedOwner"),
                ("RepeatSubAbility", cards),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        let cards = self.sub(cards)?;
        let choose = cards.get("RepeatSubAbility")?;
        require_fields(
            cards,
            &[
                ("DB", "RepeatEach"),
                ("RepeatCards", "Card.IsImprinted+RememberedPlayerOwn"),
                ("ChooseOrder", "RememberedPlayer"),
                ("RepeatSubAbility", choose),
            ],
        )?;
        let choose = self.sub(choose)?;
        let options = choose.get("Choices")?;
        require_fields(
            choose,
            &[
                ("DB", "GenericChoice"),
                ("Defined", "RememberedOwner"),
                ("ShowCurrentCard", "Remembered"),
                ("Choices", options),
            ],
        )?;
        let (top, bottom) = options.split_once(',')?;
        for (name, position) in [(top, "0"), (bottom, "-1")] {
            require_fields(
                self.sub(name.trim())?,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "RememberedCard"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Library"),
                    ("LibraryPosition", position),
                ],
            )?;
        }
        let sel = self.permanent_selector(imprint.strip_prefix("Valid ")?)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::OwnersChooseLibraryEnds(sel),
        })
    }

    pub(super) fn play_and_random_bottom(
        &mut self,
        play: &str,
        player: &str,
        cards: &str,
    ) -> Option<()> {
        let play = self.sub(play)?;
        let bottom = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Controller", player),
                ("Defined", "Remembered"),
                ("ValidSA", "Spell"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("SubAbility", bottom),
            ],
        )?;
        let bottom = self.sub(bottom)?;
        let finish = bottom.get("SubAbility")?;
        require_fields(
            bottom,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", cards),
                ("Origin", "Exile"),
                ("Destination", "Library"),
                ("RandomOrder", "True"),
                ("LibraryPosition", "-1"),
                ("SubAbility", finish),
            ],
        )?;
        require_fields(
            self.sub(finish)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )
    }

    /// D-701. Forge omits the first move's face-down flag.
    /// Require its printed instruction as well as the whole chain.
    pub(super) fn exchange_hand_top(&mut self, rec: &Record) -> Option<Body> {
        if self.in_effect
            || self.granting != 0
            || self.from_zone != ActivationZone::Battlefield
            || !self.permanent()
            || !self.oracle_says("exile any number of cards from your hand face down")
            || !self.oracle_says("look at the exiled cards")
            || !self.oracle_says("on top of your library in any order")
        {
            return None;
        }
        let count = rec.get("ChangeNum")?;
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "ChangeZone"),
                ("Cost", rec.get("Cost")?),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("ChangeType", "Card"),
                ("ChangeNum", count),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        if self.svar(count)? != "Count$ValidHand Card.YouOwn" {
            return None;
        }
        let take = self.sub(next)?;
        let n = take.get("DigNum")?;
        let restore = take.get("SubAbility")?;
        require_fields(
            take,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("SubAbility", restore),
            ],
        )?;
        if self.svar(n)? != "Remembered$Amount" {
            return None;
        }
        let put = self.sub(restore)?;
        let cleanup = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Exile"),
                ("Destination", "Library"),
                ("ChangeType", "Card.IsRemembered"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExchangeHandTop,
        }))
    }

    /// D-707. A resolving permission is scoped to exactly the
    /// cards just seen. Verify the post-cast destination as well.
    pub(super) fn library_cast(&mut self, rec: &'a Record, root: &str) -> Option<Body> {
        use card_model::LibraryCast;
        let action = rec.get("SubAbility")?;
        let n = rec.get("PeekAmount")?;
        let mut look = vec![
            (root, "PeekAndReveal"),
            ("PeekAmount", n),
            ("SubAbility", action),
        ];
        if root == "AB" {
            if self.from_zone != ActivationZone::Battlefield || self.granting > 0 {
                return None;
            }
            look.push(("Cost", rec.get("Cost")?));
        }
        let play = self.sub(action)?;
        let next = play.get("SubAbility")?;
        let after = self.sub(next)?;
        let spell = play.get("ValidSA")?;
        let mut cast = vec![
            ("DB", "Play"),
            ("WithoutManaCost", "True"),
            ("Optional", "True"),
            ("ValidSA", spell),
            ("SubAbility", next),
        ];
        let kind = if play.get("ValidZone") == Some("Library") {
            look.push(("Defined", "You"));
            cast.extend([
                ("ValidZone", "Library"),
                ("Amount", "1"),
                ("ForgetPlayed", "True"),
            ]);
            let cleanup = after.get("SubAbility")?;
            require_fields(
                after,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("ChangeType", "Card.IsRemembered"),
                    ("Origin", "Library"),
                    ("Destination", "Library"),
                    ("LibraryPosition", "-1"),
                    ("RandomOrder", "True"),
                    ("SubAbility", cleanup),
                ],
            )?;
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            if rec.get("RememberPeeked").is_some() {
                look.extend([("NoReveal", "True"), ("RememberPeeked", "True")]);
                // CR 712.8b. When the printed instruction grants a
                // spell from the group, the nonland restriction applies
                // to the proposed face. A separate card choice would
                // require a different filter before offering spell faces.
                let valid = match play.get("Valid")? {
                    "Card.IsRemembered" => "Card.IsRemembered",
                    "Card.IsRemembered+nonLand"
                        if root == "AB"
                            && spell == "Spell"
                            && self.oracle_says("cast a spell from among") =>
                    {
                        "Card.IsRemembered+nonLand"
                    }
                    _ => return None,
                };
                cast.extend([("Valid", valid), ("Controller", "You")]);
                if let Some(count) = n.parse::<u32>().ok().filter(|&n| n > 0) {
                    match spell {
                        "Spell" => LibraryCast::Look {
                            count,
                            by_attackers: false,
                        },
                        w if w.starts_with("Spell.cmcLE")
                            && self.in_trigger
                            && self.svar(w.strip_prefix("Spell.cmcLE")?)?
                                == "Count$Valid Creature.attacking+YouCtrl$GreatestCardPower" =>
                        {
                            LibraryCast::Look {
                                count,
                                by_attackers: true,
                            }
                        }
                        text if root == "DB" && self.in_trigger => {
                            let (instant, sorcery) = text.split_once(',')?;
                            let limit = instant.strip_prefix("Instant.cmcLE")?;
                            if sorcery.strip_prefix("Sorcery.cmcLE")? != limit
                                || self.svar(limit)? != "Count$CardPower"
                            {
                                return None;
                            }
                            LibraryCast::InstantOrSorceryByPower { count }
                        }
                        _ => return None,
                    }
                } else if root == "AB" {
                    let name = self
                        .svar(n)?
                        .strip_prefix("Count$Valid ")?
                        .strip_suffix(".YouCtrl")?;
                    LibraryCast::CountedLook {
                        subtype: card_model::ArtifactType::named(name)?,
                        max: spell.strip_prefix("Spell.cmcLE")?.parse().ok()?,
                    }
                } else {
                    return None;
                }
            } else {
                if !self.trig.spell
                    || self.svar(n)? != "TriggeredSpellAbility$CardManaCostLKI"
                    || spell.strip_prefix("Spell.cmcLE") != Some(n)
                {
                    return None;
                }
                look.push(("RememberRevealed", "True"));
                cast.extend([
                    ("Valid", "Card.nonLand+IsRemembered"),
                    ("ShowCards", "Card.IsRemembered"),
                ]);
                LibraryCast::UpToTrigger
            }
        } else {
            if root != "DB" || n != "1" {
                return None;
            }
            look.push(("RememberRevealed", "True"));
            cast.push(("Defined", "Remembered"));
            if let Some(equal) = spell.strip_prefix("Spell.cmcEQ") {
                if !self.optional_trigger
                    || !self.trig.spell
                    || self.svar(equal)? != "TriggeredSpellAbility$CardManaCostLKI"
                {
                    return None;
                }
                look.extend([("NoPeek", "True"), ("RevealOptional", "True")]);
                require_fields(after, &[("DB", "Cleanup"), ("ClearRemembered", "True")])?;
                LibraryCast::EqualTrigger
            } else if spell == "Spell" && play.get("ConditionPresent") == Some("Card.cmcOdd") {
                look.push(("RevealValid", "Card"));
                cast.extend([
                    ("ForgetRemembered", "True"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", "Card.cmcOdd"),
                ]);
                let cleanup = after.get("SubAbility")?;
                require_fields(
                    after,
                    &[
                        ("DB", "Draw"),
                        ("ConditionDefined", "Remembered"),
                        ("ConditionPresent", "Card"),
                        ("SubAbility", cleanup),
                    ],
                )?;
                require_fields(
                    self.sub(cleanup)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                LibraryCast::OddOrDraw
            } else {
                if spell != "Spell" {
                    return None;
                }
                look.push(("RevealValid", "Card"));
                cast.extend([
                    ("ForgetRemembered", "True"),
                    ("ConditionDefined", "Remembered"),
                ]);
                let mut fields = vec![
                    ("DB", "ChangeZone"),
                    ("Defined", "Remembered"),
                    ("Origin", "Library"),
                    ("ForgetChanged", "True"),
                ];
                let kind = match play.get("ConditionPresent")? {
                    "Card.nonLand" if self.trig.spell => {
                        let x = play.get("ConditionCheckSVar")?;
                        let cond = play.get("ConditionSVarCompare")?;
                        let y = cond.strip_prefix("GT")?;
                        if self.svar(x)? != "TriggeredCard$CardManaCost"
                            || self.svar(y)? != "Remembered$CardManaCost"
                        {
                            return None;
                        }
                        cast.extend([
                            ("ConditionPresent", "Card.nonLand"),
                            ("ConditionCompare", "EQ1"),
                            ("ConditionCheckSVar", x),
                            ("ConditionSVarCompare", cond),
                        ]);
                        fields.extend([("Destination", "Hand"), ("NoShuffle", "True")]);
                        LibraryCast::BelowTrigger
                    }
                    v @ "Creature.sharesCreatureTypeWith Valid Creature.YouCtrl" => {
                        cast.push(("ConditionPresent", v));
                        fields.extend([("Destination", "Library"), ("LibraryPosition", "-1")]);
                        LibraryCast::SharedType
                    }
                    _ => return None,
                };
                require_fields(after, &fields)?;
                kind
            }
        };
        require_fields(rec, &look)?;
        require_fields(play, &cast)?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::LibraryCast(kind),
        }))
    }

    /// D-708. Remember the revealed group separately from
    /// the final choices or the current player of the repetition.
    pub(super) fn public_reveal_group(&mut self, rec: &'a Record) -> Option<Body> {
        let next = rec.get("SubAbility")?;
        let each = self.sub(next)?;
        let sub = each.get("RepeatSubAbility")?;
        let act = self.sub(sub)?;
        let take = each.get("SubAbility")?;
        let hand = self.sub(take)?;
        let (targets, effect) = if let Some(n) = rec.get("PeekAmount") {
            require_fields(
                rec,
                &[
                    ("DB", "PeekAndReveal"),
                    ("PeekAmount", n),
                    ("ImprintRevealed", "True"),
                    ("SubAbility", next),
                ],
            )?;
            let count = n.parse::<u32>().ok().filter(|&n| n > 0)?;
            require_fields(
                each,
                &[
                    ("DB", "RepeatEach"),
                    ("RepeatTypesFrom", "ValidLibrary Card.IsImprinted"),
                    ("RepeatSubAbility", sub),
                    ("SubAbility", take),
                ],
            )?;
            require_fields(
                act,
                &[
                    ("DB", "ChooseCard"),
                    ("Choices", "Card.ChosenType+YouOwn+IsImprinted"),
                    ("ChoiceZone", "Library"),
                    ("RememberChosen", "True"),
                ],
            )?;
            let rest = hand.get("SubAbility")?;
            require_fields(
                hand,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Library"),
                    ("Destination", "Hand"),
                    ("Defined", "Remembered"),
                    ("SubAbility", rest),
                ],
            )?;
            let bottom = self.sub(rest)?;
            let clear = bottom.get("SubAbility")?;
            require_fields(
                bottom,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("Origin", "Library"),
                    ("Destination", "Library"),
                    ("LibraryPosition", "-1"),
                    ("RandomOrder", "True"),
                    ("ChangeType", "Card.IsImprinted+!IsRemembered"),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[
                    ("DB", "Cleanup"),
                    ("ClearRemembered", "True"),
                    ("ClearImprinted", "True"),
                ],
            )?;
            (Vec::new(), Effect::RevealByType { count })
        } else {
            require_fields(
                rec,
                &[
                    ("DB", "PeekAndReveal"),
                    ("NoPeek", "True"),
                    ("ValidTgts", "Opponent"),
                    ("Defined", "TargetedAndYou"),
                    ("RememberRevealed", "True"),
                    ("SubAbility", next),
                ],
            )?;
            require_fields(
                each,
                &[
                    ("DB", "RepeatEach"),
                    ("RepeatPlayers", "TargetedAndYou"),
                    ("RepeatSubAbility", sub),
                    ("SubAbility", take),
                ],
            )?;
            let n = act.get("LifeAmount")?;
            require_fields(
                act,
                &[
                    ("DB", "LoseLife"),
                    ("Defined", "Player.IsRemembered"),
                    ("LifeAmount", n),
                ],
            )?;
            if self.svar(n)?
                != "Count$ValidLibrary Card.IsRemembered+!RememberedPlayerCtrl$CardManaCost"
            {
                return None;
            }
            let clear = hand.get("SubAbility")?;
            require_fields(
                hand,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("ChangeType", "Card.IsRemembered"),
                    ("Origin", "Library"),
                    ("Destination", "Hand"),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            (vec![TargetFilter::Opponent], Effect::RevealPair)
        };
        Some(Body::Effect(Mode {
            targets,
            groups: Vec::new(),
            effect,
        }))
    }

    /// D-709. The Dig branches partition sacrifice outcomes.
    /// Neither branch refreshes the group inspected up front.
    pub(super) fn sacrifice_after_look(&mut self, rec: &'a Record) -> Option<Body> {
        let n = rec.get("PeekAmount")?;
        let count = n.parse::<u32>().ok().filter(|&v| v > 0)?;
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "PeekAndReveal"),
                ("Defined", "You"),
                ("NoReveal", "True"),
                ("PeekAmount", n),
                ("SubAbility", next),
            ],
        )?;
        let sac = self.sub(next)?;
        let some = sac.get("SubAbility")?;
        require_fields(
            sac,
            &[
                ("DB", "Sacrifice"),
                ("SacValid", "Creature"),
                ("Optional", "True"),
                ("RememberSacrificed", "True"),
                ("SubAbility", some),
            ],
        )?;
        let yes = self.sub(some)?;
        let valid = yes.get("ChangeValid")?;
        let x = valid.strip_prefix("Creature.cmcLE")?;
        if self.svar(x)? != "Remembered$CardManaCost/Plus.1" {
            return None;
        }
        let none = yes.get("SubAbility")?;
        require_fields(
            yes,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ChangeValid", valid),
                ("ChangeNum", "1"),
                ("SubAbility", none),
                ("Optional", "True"),
                ("DestinationZone", "Battlefield"),
                ("RestRandomOrder", "True"),
            ],
        )?;
        let no = self.sub(none)?;
        let clear = no.get("SubAbility")?;
        require_fields(
            no,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("ChangeValid", &format!("Card.cmcLE{x}")),
                ("ChangeNum", "0"),
                ("SubAbility", clear),
                ("Optional", "True"),
                ("DestinationZone", "Library"),
                ("RestRandomOrder", "True"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::LookThenSacrifice { count },
        }))
    }

    /// D-710. A closed public group and nonland count, followed
    /// by an unconditional draw. In particular this AB uses the
    /// stack under CR 605.1a even when the reward includes mana.
    pub(super) fn parley(&mut self, rec: &'a Record, root: &str) -> Option<Body> {
        use card_model::ParleyReward;
        let next = rec.get("SubAbility")?;
        let mut fields = vec![
            (root, "PeekAndReveal"),
            ("Defined", "Player"),
            ("RememberRevealed", "True"),
            ("SubAbility", next),
        ];
        if root == "AB" {
            fields.push(("Cost", rec.get("Cost")?));
        }
        require_fields(rec, &fields)?;
        let act = self.sub(next)?;
        let after = act.get("SubAbility")?;
        let (reward, n, last) = match act.get("DB")? {
            "Mana" => {
                let produced = act.get("Produced")?;
                let mana = ManaType::ALL
                    .into_iter()
                    .find(|t| t.symbol().trim_matches(['{', '}']) == produced)?;
                let n = act.get("Amount")?;
                require_fields(
                    act,
                    &[
                        ("DB", "Mana"),
                        ("Produced", produced),
                        ("Amount", n),
                        ("SubAbility", after),
                    ],
                )?;
                let gain = self.sub(after)?;
                let last = gain.get("SubAbility")?;
                require_fields(
                    gain,
                    &[("DB", "GainLife"), ("LifeAmount", n), ("SubAbility", last)],
                )?;
                (ParleyReward::ManaAndLife(mana), n, last)
            }
            "PutCounter" => {
                let c = act.get("CounterType")?;
                let n = act.get("CounterNum")?;
                require_fields(
                    act,
                    &[
                        ("DB", "PutCounter"),
                        ("CounterType", c),
                        ("CounterNum", n),
                        ("SubAbility", after),
                    ],
                )?;
                (ParleyReward::Counter(self.counter_kind(Some(c))?), n, after)
            }
            "Token" => {
                let token = act.get("TokenScript")?;
                let n = act.get("TokenAmount")?;
                let mut fields = vec![
                    ("DB", "Token"),
                    ("TokenScript", token),
                    ("TokenAmount", n),
                    ("SubAbility", after),
                ];
                let tapped = act.get("TokenTapped").is_some();
                if tapped {
                    fields.push(("TokenTapped", "True"));
                }
                require_fields(act, &fields)?;
                self.ordinary_token(token);
                (
                    ParleyReward::Token {
                        token: token.into(),
                        tapped,
                    },
                    n,
                    after,
                )
            }
            "Investigate" => {
                let n = act.get("Num")?;
                require_fields(
                    act,
                    &[("DB", "Investigate"), ("Num", n), ("SubAbility", after)],
                )?;
                let token = "c_a_clue_draw";
                self.ordinary_token(token);
                (
                    ParleyReward::Investigate {
                        token: token.into(),
                    },
                    n,
                    after,
                )
            }
            _ => return None,
        };
        if self.svar(n)? != "Remembered$Valid Card.nonLand" {
            return None;
        }
        let draw = self.sub(last)?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("Defined", "Player"), ("SubAbility", clear)],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Parley(reward),
        }))
    }

    /// D-1769. The chosen amount is both the resolution cost and
    /// the depth of a private look. This is not an X in the cost.
    pub(super) fn paid_look(&mut self, rec: &'a Record) -> Option<Mode> {
        let next = rec.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "ChooseNumber"),
            ("Cost", rec.get("Cost")?),
            ("Defined", "You"),
            ("ChooseAnyNumber", "True"),
            ("SubAbility", next),
        ];
        if let Some(title) = rec.get("ListTitle") {
            fields.push(("ListTitle", title));
        }
        if rec.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        require_fields(rec, &fields)?;
        let dig = self.sub(next)?;
        let var = dig.get("DigNum")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("DigNum", var),
                ("ChangeNum", "1"),
                ("RestRandomOrder", "True"),
                ("UnlessCost", var),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
            ],
        )?;
        if !matches!(var, "X" | "Y") || self.svar(var)? != "Count$ChosenNumber" {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PayToLook,
        })
    }
}
