//! Handle partitions and the choices made by each player once the
//! cards have been divided into piles.

use super::{Record, Tx, card_type, positive_keyword_number, require_fields};
use card_model::{
    Amount, CardDest, CardType, CardZone, Effect, HandShown, Mode, Picker, PlayerRef, Selector,
    TargetFilter,
};

impl<'a> Tx<'a> {
    /// D-621. Bind the opponent's choice to this search's public
    /// results. No player gets a second look through the library.
    pub(super) fn divide_search(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("ChangeNum")?;
        let next = first.get("SubAbility")?;
        let different_names = first.get("DifferentNames") == Some("True");
        let filter = first.get("ChangeType")?;
        let rule = if different_names {
            "DifferentNames"
        } else {
            "Mandatory"
        };
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("ChangeType", filter),
                ("ChangeNum", amount),
                (rule, "True"),
                ("RememberChanged", "True"),
                ("Reveal", "True"),
                ("Shuffle", "False"),
                ("SubAbility", next),
            ],
        )?;
        let split = self.sub(next)?;
        let dest = split.get("Destination")?;
        let take = split.get("ChangeNum")?;
        let rest = split.get("SubAbility")?;
        let limit = positive_keyword_number(amount)?;
        let choose = positive_keyword_number(take)?;
        if choose >= limit || (different_names && !self.oracle_says("up to")) {
            return None;
        }
        if split.get("Chooser") == Some("Opponent") && different_names {
            // D-1407. Only the selected cards are available. Neither
            // assignment looks at the library a second time.
            let kind = card_type(filter)?;
            require_fields(
                split,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Library"),
                    ("Destination", "Graveyard"),
                    ("ChangeType", "Card.IsRemembered"),
                    ("Chooser", "Opponent"),
                    ("ChangeNum", take),
                    ("Mandatory", "True"),
                    ("NoLooking", "True"),
                    ("Shuffle", "False"),
                    ("SubAbility", rest),
                ],
            )?;
            let other = self.sub(rest)?;
            let end = other.get("SubAbility")?;
            let remainder = other.get("ChangeNum")?;
            if positive_keyword_number(remainder)? != limit - choose {
                return None;
            }
            let destination = other.get("Destination")?;
            let mut fields = vec![
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", destination),
                ("ChangeType", "Card.IsRemembered"),
                ("ChangeNum", remainder),
                ("Mandatory", "True"),
                ("NoLooking", "True"),
                ("SubAbility", end),
            ];
            let selection = match destination {
                "Hand" => card_model::CardSelectionRule::DivideDistinct(choose),
                "Battlefield" if kind == CardType::Land => {
                    fields.push(("Tapped", "True"));
                    card_model::CardSelectionRule::DivideDistinctLands(choose)
                }
                _ => return None,
            };
            require_fields(other, &fields)?;
            require_fields(
                self.sub(end)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ChooseCards {
                    who: PlayerRef::You,
                    by: Picker::Owner,
                    from: CardZone::Library,
                    to: CardDest::Stay,
                    cards: vec![Selector {
                        types: vec![kind],
                        ..Default::default()
                    }],
                    count: Amount::Fixed(limit),
                    must: false,
                    reveal: true,
                    shuffle: true,
                    optional: false,
                    share_land_type: false,
                    selection: Some(selection),
                    shown: HandShown::No,
                    from_all: false,
                    gain_control: false,
                    search_also: Vec::new(),
                },
            });
        }
        if filter != "Card" {
            return None;
        }
        require_fields(
            split,
            &[
                ("DB", "ChangeZone"),
                ("ValidTgts", "Opponent"),
                ("DefinedPlayer", "You"),
                ("Chooser", "Targeted"),
                ("NoLooking", "True"),
                ("Hidden", "True"),
                ("Origin", "Library"),
                ("Destination", dest),
                ("ChangeType", "Card.IsRemembered"),
                ("ChangeNum", take),
                ("Mandatory", "True"),
                ("Shuffle", "False"),
                ("SubAbility", rest),
            ],
        )?;
        let to_hand = match dest {
            "Hand" => true,
            "Graveyard" => false,
            _ => return None,
        };
        let other = self.sub(rest)?;
        let end = other.get("SubAbility")?;
        require_fields(
            other,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Library"),
                ("Destination", if to_hand { "Graveyard" } else { "Hand" }),
                ("ChangeType", "Card.IsRemembered"),
                ("Shuffle", "True"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::DivideSearch {
                limit,
                choose,
                to_hand,
                different_names,
            },
        })
    }

    /// CR 406.3, 700.3. Bind the same pair of fixed exile piles to
    /// both choices. Turning a pile up cannot change the membership.
    pub(super) fn fixed_exile_piles(&mut self, first: &'a Record) -> Option<Mode> {
        let mut current = first;
        let mut sizes = [0; 2];
        for (slot, key, remember) in [(0, "SP", "RememberChanged"), (1, "DB", "Imprint")] {
            let n = current.get("DigNum")?;
            let next = current.get("SubAbility")?;
            require_fields(
                current,
                &[
                    (key, "Dig"),
                    ("DigNum", n),
                    ("ChangeNum", "All"),
                    ("DestinationZone", "Exile"),
                    (remember, "True"),
                    ("ExileFaceDown", "True"),
                    ("SubAbility", next),
                ],
            )?;
            sizes[slot] = positive_keyword_number(n)?;
            current = self.sub(next)?;
        }
        let reveal = current.get("ChosenPile")?;
        let opponent = current.get("SubAbility")?;
        require_fields(
            current,
            &[
                ("DB", "TwoPiles"),
                ("Zone", "Exile"),
                ("DefinedPiles", "Remembered,Imprinted"),
                ("ChosenPile", reveal),
                ("SubAbility", opponent),
                ("KeepRemembered", "True"),
            ],
        )?;
        require_fields(
            self.sub(reveal)?,
            &[
                ("DB", "SetState"),
                ("Defined", "Remembered"),
                ("Mode", "TurnFaceUp"),
            ],
        )?;
        let pick = self.sub(opponent)?;
        let hand = pick.get("ChosenPile")?;
        let grave = pick.get("UnchosenPile")?;
        let after = pick.get("SubAbility")?;
        require_fields(
            pick,
            &[
                ("DB", "TwoPiles"),
                ("Zone", "Exile"),
                ("DefinedPiles", "Remembered,Imprinted"),
                ("Chooser", "Opponent"),
                ("ChosenPile", hand),
                ("UnchosenPile", grave),
                ("SubAbility", after),
            ],
        )?;
        for (name, destination) in [(hand, "Hand"), (grave, "Graveyard")] {
            require_fields(
                self.sub(name)?,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Remembered"),
                    ("Origin", "Exile"),
                    ("Destination", destination),
                ],
            )?;
        }
        let lose = self.sub(after)?;
        let amount = lose.get("LifeAmount")?;
        let clear = lose.get("SubAbility")?;
        require_fields(
            lose,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", amount),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::ExilePiles {
                    first: sizes[0],
                    second: sizes[1],
                },
                Effect::LoseLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(positive_keyword_number(amount)?),
                },
            ]),
        })
    }

    /// D-1642. A private split can begin with an explicit top group
    /// or a private PeekAndReveal. Roles, target timing and moves
    /// have to agree across every link in the chain.
    pub(super) fn private_piles(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::PileSeparator;
        let mut tempt = false;
        let (split, separator, count) = if first.head() == Some(("SP", "TwoPiles")) {
            let group = first.get("DefinedCards")?;
            let n = group.strip_prefix("Top_")?.strip_suffix("_OfLibrary")?;
            let mut fields = vec![
                ("SP", "TwoPiles"),
                ("Defined", "You"),
                ("DefinedCards", group),
                ("Separator", "Opponent"),
                ("Chooser", "You"),
                ("FaceDown", "One"),
                ("ChosenPile", first.get("ChosenPile")?),
                ("UnchosenPile", first.get("UnchosenPile")?),
            ];
            if let Some(next) = first.get("SubAbility") {
                require_fields(self.sub(next)?, &[("DB", "RingTemptsYou")])?;
                fields.push(("SubAbility", next));
                tempt = true;
            }
            require_fields(first, &fields)?;
            (first, PileSeparator::Opponent, positive_keyword_number(n)?)
        } else {
            let bound = first.head() == Some(("DB", "Pump"));
            let peek = if bound {
                let next = first.get("SubAbility")?;
                require_fields(
                    first,
                    &[
                        ("DB", "Pump"),
                        ("ValidTgts", "Opponent"),
                        ("SubAbility", next),
                    ],
                )?;
                self.sub(next)?
            } else {
                first
            };
            let (kind, "PeekAndReveal") = peek.head()? else {
                return None;
            };
            if bound && kind != "DB" {
                return None;
            }
            let amount = peek.get("PeekAmount")?;
            let next = peek.get("SubAbility")?;
            let split = self.sub(next)?;
            let mut seen = vec![
                (kind, "PeekAndReveal"),
                ("PeekAmount", amount),
                ("RememberPeeked", "True"),
                ("NoReveal", "True"),
                ("SubAbility", next),
            ];
            if peek.get("Defined").is_some() {
                seen.push(("Defined", "You"));
            }
            let mut fields = vec![
                ("DB", "TwoPiles"),
                ("Defined", "You"),
                ("DefinedCards", "Remembered"),
                ("Zone", "Library"),
                ("FaceDown", "One"),
                ("ChosenPile", split.get("ChosenPile")?),
                ("UnchosenPile", split.get("UnchosenPile")?),
            ];
            let separator = match split.get("Separator")? {
                "You" if !bound => {
                    fields.extend([("Separator", "You"), ("Chooser", "Opponent")]);
                    PileSeparator::You
                }
                "Targeted" if bound => {
                    seen.push(("NoPeek", "True"));
                    fields.extend([("Separator", "Targeted"), ("Chooser", "You")]);
                    PileSeparator::TargetOpponent
                }
                "TargetedPlayer" if !bound => {
                    seen.push(("NoPeek", "True"));
                    fields.extend([
                        ("Separator", "TargetedPlayer"),
                        ("Chooser", "You"),
                        ("ValidTgts", "Opponent"),
                    ]);
                    PileSeparator::TargetOpponent
                }
                _ => return None,
            };
            require_fields(peek, &seen)?;
            require_fields(split, &fields)?;
            (split, separator, positive_keyword_number(amount)?)
        };
        for (key, to) in [("ChosenPile", "Hand"), ("UnchosenPile", "Graveyard")] {
            let dest = self.sub(split.get(key)?)?;
            if dest.head() == Some(("DB", "ChangeZoneAll")) {
                require_fields(
                    dest,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("ChangeType", "Card.IsRemembered"),
                        ("Origin", "Library"),
                        ("Destination", to),
                    ],
                )?;
            } else {
                require_fields(
                    dest,
                    &[
                        ("DB", "ChangeZone"),
                        ("Defined", "Remembered"),
                        ("Origin", "Library"),
                        ("Destination", to),
                    ],
                )?;
            }
        }
        let split = Effect::PrivatePiles { count, separator };
        Some(Mode {
            targets: if separator == PileSeparator::TargetOpponent {
                vec![TargetFilter::Opponent]
            } else {
                Vec::new()
            },
            groups: Vec::new(),
            effect: if tempt {
                Effect::Seq(vec![split, Effect::RingTempts])
            } else {
                split
            },
        })
    }

    /// CR 700.3. Bind each pile to exactly one destination.
    pub(super) fn reveal_piles(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("PeekAmount")?;
        let next = first.get("SubAbility")?;
        let (kind, "PeekAndReveal") = first.head()? else {
            return None;
        };
        let mut fields = vec![
            (kind, "PeekAndReveal"),
            ("PeekAmount", amount),
            ("RememberRevealed", "True"),
            ("NoPeek", "True"),
            ("SubAbility", next),
        ];
        if kind == "AB" {
            fields.push(("Cost", first.get("Cost")?));
            if first.get("Planeswalker").is_some() {
                fields.push(("Planeswalker", "True"));
            }
        }
        require_fields(first, &fields)?;
        let split = self.sub(next)?;
        let hand = split.get("ChosenPile")?;
        let rest = split.get("UnchosenPile")?;
        require_fields(
            split,
            &[
                ("DB", "TwoPiles"),
                ("Defined", "You"),
                ("DefinedCards", "Remembered"),
                ("Separator", "Opponent"),
                ("ChosenPile", hand),
                ("UnchosenPile", rest),
            ],
        )?;
        require_fields(
            self.sub(hand)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
            ],
        )?;
        let other = self.sub(rest)?;
        let rest_to_bottom = match other.head()? {
            ("DB", "ChangeZone") => {
                require_fields(
                    other,
                    &[
                        ("DB", "ChangeZone"),
                        ("Defined", "Remembered"),
                        ("Origin", "Library"),
                        ("Destination", "Graveyard"),
                    ],
                )?;
                false
            }
            ("DB", "ChangeZoneAll") => {
                require_fields(
                    other,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("ChangeType", "Card.IsRemembered"),
                        ("Origin", "Library"),
                        ("Destination", "Library"),
                        ("LibraryPosition", "-1"),
                    ],
                )?;
                true
            }
            _ => return None,
        };
        let count = if let Some(n) = positive_keyword_number(amount) {
            Amount::Fixed(n)
        } else if amount == "X" && self.svar(amount)? == "Count$Domain" {
            Amount::Domain
        } else {
            return None;
        };
        let effect = match count {
            // D-471. Preserve the representation of existing spells.
            Amount::Fixed(n) if !rest_to_bottom => Effect::RevealPiles(n),
            _ => Effect::DivideRevealed {
                count,
                rest_to_bottom,
            },
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    // D-1790. All partitions precede the spell controller's choices.
    pub(super) fn opposing_piles(&mut self, first: &'a Record) -> Option<Mode> {
        let divide = first.get("RepeatSubAbility")?;
        let sacrifice = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("RepeatSubAbility", divide),
                ("SubAbility", sacrifice),
            ],
        )?;
        require_fields(
            self.sub(divide)?,
            &[
                ("DB", "TwoPiles"),
                ("Defined", "Remembered"),
                ("Separator", "Remembered"),
                ("Chooser", "You"),
                ("RememberChosen", "True"),
                ("ValidCards", "Creature.RememberedPlayerCtrl"),
                ("Zone", "Battlefield"),
            ],
        )?;
        let sacrifice = self.sub(sacrifice)?;
        let clear = sacrifice.get("SubAbility")?;
        require_fields(
            sacrifice,
            &[
                ("DB", "SacrificeAll"),
                ("Defined", "Remembered"),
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
            effect: Effect::OpponentsDivideCreatures,
        })
    }

    // D-1289. Both piles stay on the battlefield until the target decides.
    pub(super) fn sacrifice_pile(&mut self, first: &'a Record) -> Option<Mode> {
        let chosen = first.get("ChosenPile")?;
        let cost = first.get("Cost")?;
        require_fields(
            first,
            &[
                ("AB", "TwoPiles"),
                ("Cost", cost),
                ("Planeswalker", "True"),
                ("Ultimate", "True"),
                ("ValidTgts", "Player"),
                ("Separator", "You"),
                ("ChosenPile", chosen),
                ("ValidCards", "Permanent"),
                ("Zone", "Battlefield"),
            ],
        )?;
        require_fields(
            self.sub(chosen)?,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", "Permanent.IsRemembered"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::SacrificePile,
        })
    }
}
