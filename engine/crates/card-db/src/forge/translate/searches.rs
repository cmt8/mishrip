//! Compile searches with follow-up choices, restrictions or changes to
//! the searched library.

use super::{Chain, Rd, Record, Tx, card_type, require_fields};
use card_model::{
    Amount, Calc, CardDest, CardType, CardZone, Cmp, Condition, DelayWindow, Effect, HandShown,
    Mode, ObjRef, Picker, PlayerRef, Selector, Supertype, TargetFilter, Trigger, Who,
};

impl<'a> Tx<'a> {
    /// D-2713. The local memory only partitions a single opponent's
    /// finds. Check both entry controllers and both cleanup scopes.
    pub(super) fn share_basic_lands(&mut self, first: &'a Record) -> Option<Mode> {
        // The script nests a shuffle flag inside RepeatEach. The
        // printed instruction defers it until all searches finish.
        if !self.oracle_says("then each player who searched their library this way shuffles") {
            return None;
        }
        let start = first.get("RepeatSubAbility")?;
        let end = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("RepeatSubAbility", start),
                ("ChangeZoneTable", "True"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let search = self.sub(start)?;
        let next = search.get("SubAbility")?;
        let number = search.get("ChangeNum")?;
        let limit = super::positive_keyword_number(number)?;
        require_fields(
            search,
            &[
                ("DB", "ChangeZone"),
                ("DefinedPlayer", "Player.IsRemembered"),
                ("Optional", "True"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("LibraryPosition", "0"),
                ("ChangeType", "Land.Basic+RememberedPlayerCtrl"),
                ("ChangeNum", number),
                ("RememberChanged", "True"),
                ("NoReveal", "True"),
                ("ShuffleNonMandatory", "True"),
                ("SubAbility", next),
            ],
        )?;
        let choose = self.sub(next)?;
        let next = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "Player.IsRemembered"),
                ("Choices", "Card.IsRemembered+RememberedPlayerCtrl"),
                ("ChoiceZone", "Library"),
                ("Amount", "1"),
                ("Mandatory", "True"),
                ("ChoiceTitle", choose.get("ChoiceTitle")?),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", next),
            ],
        )?;
        let give = self.sub(next)?;
        let next = give.get("SubAbility")?;
        require_fields(
            give,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("NoLooking", "True"),
                ("Defined", "ChosenCard"),
                ("GainControl", "True"),
                ("Tapped", "True"),
                ("NoShuffle", "True"),
                ("SubAbility", next),
            ],
        )?;
        let rest = self.sub(next)?;
        let clear = rest.get("SubAbility")?;
        require_fields(
            rest,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Card.IsRemembered+RememberedPlayerCtrl"),
                ("Tapped", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;
        Some(Mode::share_basic_lands(limit))
    }

    /// D-2557. The local imprint is precisely the group exiled
    /// by these searches, consumed during this resolution.
    pub(super) fn search_each_and_cast(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "ChangeZone"),
            ("Cost", first.get("Cost")?),
            ("Origin", "Library"),
            ("Destination", "Exile"),
            ("DefinedPlayer", "Player"),
            ("Chooser", "You"),
            ("ChangeType", "Card.nonLand"),
            ("ChangeNum", "1"),
            ("Imprint", "True"),
            ("Shuffle", "True"),
            ("SubAbility", next),
        ];
        if first.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
            if first.get("Ultimate").is_some() {
                fields.push(("Ultimate", "True"));
            }
        }
        require_fields(first, &fields)?;
        let play = self.sub(next)?;
        let cleanup = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Defined", "Imprinted"),
                ("Amount", "All"),
                ("Controller", "You"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;

        let search = Effect::ChooseCards {
            who: PlayerRef::Each,
            from: CardZone::Library,
            cards: vec![Selector {
                not_types: vec![CardType::Land],
                ..Default::default()
            }],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Exile,
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Player(PlayerRef::You),
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(search)),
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

    /// D-590. CR 400.7, 608.2b–c, 701.23. Keep the card
    /// in exile and the card found in the library in the same
    /// resolution. Move them together, then shuffle.
    pub(super) fn exile_and_search(&mut self, first: &'a Record) -> Option<Mode> {
        let exile = Rd::new(first, "ChangeZone");
        let search = Rd::new(self.sub(exile.get("SubAbility")?)?, "ChangeZone");
        let enter = Rd::new(self.sub(search.get("SubAbility")?)?, "ChangeZone");
        let clear = Rd::new(self.sub(enter.get("SubAbility")?)?, "Cleanup");
        if self.in_effect
            || self.in_delayed
            || exile.get("Origin") != Some("Battlefield")
            || exile.get("Destination") != Some("Exile")
            || exile.get("RememberChanged") != Some("True")
            || first.get("ValidTgts") != Some("Creature.YouOwn")
            || first.get("TargetMin") != Some("0")
            || first.get("TargetMax") != Some("1")
            || search.rec.head() != Some(("DB", "ChangeZone"))
            || search.rec.get("Origin") != Some("Library")
            || search.rec.get("Destination") != Some("Library")
            || search.rec.get("ChangeType") != Some("Land.Basic")
            || search.get("RememberChanged") != Some("True")
            || search.rec.get("ValidTgts").is_some()
            || enter.rec.head() != Some(("DB", "ChangeZone"))
            || enter.get("Defined") != Some("Remembered")
            || enter.get("Origin") != Some("All")
            || enter.get("Destination") != Some("Battlefield")
            || enter.get("GainControl") != Some("True")
            || clear.rec.head() != Some(("DB", "Cleanup"))
            || clear.get("ClearRemembered") != Some("True")
        {
            return None;
        }
        let mut chain = Chain::default();
        let target = self.target(&exile, &mut chain, false)?;
        let mut find = self.choose_cards(&search, &mut Chain::default(), true)?;
        let Effect::ChooseCards {
            from: CardZone::Library,
            by: Picker::Owner,
            who: PlayerRef::You,
            to,
            count: Amount::Fixed(1),
            reveal: false,
            shuffle,
            must: false,
            optional: false,
            search_also,
            ..
        } = &mut find
        else {
            return None;
        };
        if *to != CardDest::LibraryTop || !*shuffle || !search_also.is_empty() {
            return None;
        }
        *to = CardDest::Stay;
        *shuffle = false;
        for rd in [exile, search, enter, clear] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(target),
                })),
                Effect::Note(Box::new(find)),
                Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    controller: Some(PlayerRef::You),
                    shuffle: false,
                    counters: Vec::new(),
                    transformed: false,
                    entering: Vec::new(),
                    below: 0,
                },
                Effect::Shuffle {
                    who: PlayerRef::You,
                },
            ]),
        })
    }

    pub(super) fn copy_found_card(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.permanent() || self.in_effect || self.granting != 0 || self.in_delayed {
            return None;
        }
        let clone = first.get("SubAbility")?;
        let what = first.get("ChangeType")?;
        require_fields(
            first,
            &[
                ("AB", "ChangeZone"),
                ("Cost", first.get("Cost")?),
                ("Origin", "Library"),
                ("Destination", "Graveyard"),
                ("ChangeNum", "1"),
                ("ChangeType", what),
                ("Shuffle", "True"),
                ("SubAbility", clone),
                ("RememberChanged", "True"),
            ],
        )?;
        let kind = what.strip_prefix("Permanent.")?;
        if !card_model::is_creature_type(kind) {
            return None;
        }
        require_fields(
            self.sub(clone)?,
            &[
                ("DB", "Clone"),
                ("Defined", "Remembered"),
                ("Duration", "UntilEndOfTurn"),
            ],
        )?;
        let search = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: vec![self.card_selector(what)?],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Graveyard,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(search)),
                Effect::BecomeCopy {
                    recipient: None,
                    what: ObjRef::Noted,
                    except: Vec::new(),
                    keep_ability: false,
                    until_end_of_turn: true,
                },
                Effect::Shuffle {
                    who: PlayerRef::You,
                },
            ]),
        })
    }

    /// D-1833. A compulsory search combines both zones into
    /// one pool. There is no shuffle and no reveal.
    pub(super) fn search_exile_rest(&mut self, first: &'a Record) -> Option<Mode> {
        let zones = first.get("Origin")?;
        let quantity = first.get("ChangeNum")?;
        let exile = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", zones),
                ("Destination", "Library"),
                ("ChangeType", "Card"),
                ("ChangeNum", quantity),
                ("Shuffle", "False"),
                ("SubAbility", exile),
                ("RememberChanged", "True"),
                ("Mandatory", "True"),
            ],
        )?;
        let count = quantity.parse::<u32>().ok().filter(|&n| n > 0)?;
        let exile = self.sub(exile)?;
        let order = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZoneAll"),
                ("Defined", "You"),
                ("Origin", zones),
                ("Destination", "Exile"),
                ("ChangeType", "Card.!IsRemembered"),
                ("SubAbility", order),
            ],
        )?;
        let order = self.sub(order)?;
        let cards = order.get("NumCards")?;
        let lose = order.get("SubAbility")?;
        require_fields(
            order,
            &[
                ("DB", "RearrangeTopOfLibrary"),
                ("Defined", "You"),
                ("NumCards", cards),
                ("SubAbility", lose),
            ],
        )?;
        let lose = self.sub(lose)?;
        let life = lose.get("LifeAmount")?;
        let clear = lose.get("SubAbility")?;
        require_fields(
            lose,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", life),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(cards)? != "Count$ValidLibrary Card.YouOwn"
            || self.svar(life)? != "Count$YourLifeTotal/HalfUp"
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::SearchExileRest { count },
                Effect::LoseLife {
                    who: PlayerRef::You,
                    amount: Amount::Calc(Box::new(Amount::LifeOf(PlayerRef::You)), Calc::HalfUp),
                },
            ]),
        })
    }

    /// CR 603.12. The player is remembered for searching, not for
    /// moving a card. The counter ability chooses its own target.
    pub(super) fn own_search_trigger(&mut self, first: &'a Record) -> Option<Mode> {
        let change = first.get("ChangeType")?;
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("SP", "ChangeZone"),
            ("Origin", "Library"),
            ("Destination", "Battlefield"),
            ("ChangeType", change),
            ("ChangeNum", "1"),
            ("RememberSearcher", "True"),
            ("SubAbility", next),
        ];
        if first.get("Tapped").is_some() {
            fields.push(("Tapped", "True"));
        }
        require_fields(first, &fields)?;
        let after = self.sub(next)?;
        let action = after.get("Execute")?;
        let clear = after.get("SubAbility")?;
        require_fields(
            after,
            &[
                ("DB", "ImmediateTrigger"),
                ("Execute", action),
                ("ConditionCheckSVar", "Count$RememberedSize"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let effect = self.sub(action)?;
        if effect.head() != Some(("DB", "PutCounter"))
            || effect.get("ValidTgts").is_none()
            || effect.get("SubAbility").is_some()
        {
            return None;
        }
        let search =
            self.choose_cards(&Rd::new(first, "ChangeZone"), &mut Chain::default(), false)?;
        if !matches!(&search,Effect::ChooseCards{
            who:PlayerRef::You,from:CardZone::Library,by:card_model::Picker::Owner,shuffle:true,optional:false,
            cards,to:CardDest::Battlefield{..},..} if !cards.is_empty())
        {
            return None;
        }
        let trigger = self.delayed_tail(
            &Rd::new(after, "ImmediateTrigger"),
            &mut Chain::default(),
            Trigger::Reflexive,
            DelayWindow::ReflexiveSearch,
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![search, trigger]),
        })
    }

    /// D-1211. One search and one public choice. Both destinations
    /// precede the shuffle, regardless of which link asks Forge to
    /// shuffle. For a missing Reveal field, require explicit rules text.
    pub(super) fn found_land_search(&mut self, first: &'a Record) -> Option<Mode> {
        let (root, "ChangeZone") = first.head()? else {
            return None;
        };
        let kinds = first.get("ChangeType")?;
        let number = first.get("ChangeNum")?;
        let land = first.get("SubAbility")?;
        let mut fields = vec![
            (root, "ChangeZone"),
            ("Origin", "Library"),
            ("Destination", "Library"),
            ("ChangeType", kinds),
            ("ChangeNum", number),
            ("RememberChanged", "True"),
            ("Shuffle", "False"),
            ("SubAbility", land),
        ];
        if root == "AB" {
            fields.push(("Cost", first.get("Cost")?));
        }
        if first.get("Reveal").is_some() {
            fields.push(("Reveal", "True"));
        } else if !self.oracle_says("reveal those cards") {
            return None;
        }
        require_fields(first, &fields)?;
        if !self.oracle_says("then shuffle") || !self.oracle_says("onto the battlefield tapped") {
            return None;
        }
        let enter = self.sub(land)?;
        let choose = enter.get("ChangeType")?;
        let hand = enter.get("SubAbility")?;
        let shuffle = enter.get("Shuffle")?;
        // D-1284. The older two-land spelling finds the other
        // card by matching the remembered group still in the library.
        let remaining = enter.get("ForgetChanged").is_none();
        let mut enter_fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Library"),
            ("Destination", "Battlefield"),
            ("Tapped", "True"),
            ("ChangeType", choose),
            ("ChangeNum", "1"),
            ("Mandatory", "True"),
            ("NoLooking", "True"),
            ("Shuffle", shuffle),
            ("SubAbility", hand),
        ];
        if remaining {
            if kinds != "Land.Basic"
                || number != "2"
                || choose != "Land.IsRemembered"
                || shuffle != "False"
                || first.get("Reveal") != Some("True")
            {
                return None;
            }
        } else {
            enter_fields.push(("ForgetChanged", "True"));
        }
        require_fields(enter, &enter_fields)?;
        match kinds {
            "Land.Basic,Gate" if choose == "Land.IsRemembered,Gate.IsRemembered" => {}
            k if (k == "Land.Basic"
                || k.strip_prefix("Land.Basic+")
                    .is_some_and(|kind| card_model::LAND_TYPES.contains(&kind)))
                && matches!(choose, "Card.IsRemembered" | "Land.IsRemembered") => {}
            _ => return None,
        }
        let rest = self.sub(hand)?;
        let clear = rest.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Library"),
            ("Destination", "Hand"),
            ("SubAbility", clear),
        ];
        if remaining {
            fields.extend([("ChangeType", "Land.IsRemembered"), ("Mandatory", "True")]);
        } else {
            fields.push(("Defined", "Remembered"));
        }
        match shuffle {
            "True" => fields.extend([
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ForgetChanged", "True"),
            ]),
            "False" => fields.push(("NoLooking", "True")),
            _ => return None,
        }
        require_fields(rest, &fields)?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let count = if let Ok(n @ 1..) = number.parse::<u32>() {
            Amount::Fixed(n)
        } else {
            let value = self.expr(number)?;
            if !matches!(&value,Amount::IfAtLeast{test,then:1..,otherwise:1..,..}
                if matches!(test.as_ref(),Amount::CardsIn{zone:CardZone::Graveyard,..}))
            {
                return None;
            }
            value
        };
        let search = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: self.card_alts(kinds, true)?,
            count,
            must: false,
            to: CardDest::Stay,
            reveal: true,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(search)),
                Effect::AssignFoundLand,
                Effect::Shuffle {
                    who: PlayerRef::You,
                },
            ]),
        })
    }

    /// D-463, D-1037. The revealed card stays in the library until
    /// the type check or the conditional entry offer is complete.
    pub(super) fn route_search(&mut self, first: &'a Record) -> Option<Mode> {
        let search = Rd::new(first, "ChangeZone");
        let entry = Rd::new(self.sub(search.get("SubAbility")?)?, "ChangeZone");
        let hand = Rd::new(self.sub(entry.get("SubAbility")?)?, "ChangeZone");
        let optional = match (first.head()?.0, entry.get("Optional")) {
            ("AB", Some("True")) => {
                search.get("Cost")?;
                true
            }
            ("SP", Some("True")) => true,
            ("DB", None) => false,
            _ => return None,
        };
        let next = hand.get("SubAbility")?;
        let clear = match hand.get("Shuffle") {
            Some("True") if optional => self.sub(next)?,
            None => {
                let shuffle = Rd::new(self.sub(next)?, "Shuffle");
                if shuffle.rec.head() != Some(("DB", "Shuffle"))
                    || shuffle.get("Defined") != Some("You")
                {
                    return None;
                }
                let clear = self.sub(shuffle.get("SubAbility")?)?;
                shuffle.finish(&mut self.blockers);
                clear
            }
            _ => return None,
        };
        let clear = Rd::new(clear, "Cleanup");
        if search.get("RememberChanged") != Some("True")
            || first.get("Reveal") != Some("True")
            || first.get("Shuffle") != Some("False")
            || entry.rec.head() != Some(("DB", "ChangeZone"))
            || entry.get("Defined") != Some("Remembered")
            || entry.get("Origin") != Some("Library")
            || entry.get("Destination") != Some("Battlefield")
            || entry.get("ForgetChanged") != Some("True")
            || hand.rec.head() != Some(("DB", "ChangeZone"))
            || hand.get("Defined") != Some("Remembered")
            || hand.get("Origin") != Some("Library")
            || hand.get("Destination") != Some("Hand")
            || clear.rec.head() != Some(("DB", "Cleanup"))
            || clear.get("ClearRemembered") != Some("True")
        {
            return None;
        }
        let tapped = match entry.get("Tapped") {
            None => false,
            Some("True") => true,
            _ => return None,
        };
        let kinds = first.get("ChangeType")?;
        let test = if optional {
            if !matches!(
                kinds,
                "Land" | "Land.Basic" | "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
            ) {
                return None;
            }
            if let Some(a) = entry.get("ConditionCheckSVar") {
                let test = self.checked_amount(a, entry.get("ConditionSVarCompare")?, false)?;
                if test
                    != Condition::OpponentControlsMore(Selector {
                        types: vec![CardType::Land],
                        ..Selector::default()
                    })
                {
                    return None;
                }
                test
            } else {
                let what = self.selector(entry.get("ConditionPresent")?)?;
                if what.names.len() != 1
                    || what
                        != (Selector {
                            types: vec![CardType::Land],
                            controller: Who::You,
                            names: what.names.clone(),
                            ..Selector::default()
                        })
                {
                    return None;
                }
                Condition::Control { what, at_least: 1 }
            }
        } else {
            let ty = card_type(entry.get("ConditionPresent")?.strip_prefix("Card.")?)?;
            if !matches!(ty, CardType::Land | CardType::Creature)
                || entry.get("ConditionDefined") != Some("Remembered")
                || kinds.split(',').any(|v| card_type(v.trim()).is_none())
            {
                return None;
            }
            Condition::Compare {
                amount: Amount::Noted(vec![Selector {
                    types: vec![ty],
                    ..Selector::default()
                }]),
                cmp: Cmp::AtLeast,
                n: 1,
            }
        };
        let mut find = self.choose_cards(&search, &mut Chain::default(), false)?;
        let Effect::ChooseCards {
            from: CardZone::Library,
            by: Picker::Owner,
            who: PlayerRef::You,
            to,
            count: Amount::Fixed(1),
            reveal: true,
            shuffle: false,
            must: false,
            optional: false,
            selection: None,
            share_land_type: false,
            ..
        } = &mut find
        else {
            return None;
        };
        if *to != CardDest::LibraryTop {
            return None;
        }
        *to = CardDest::Stay;
        for rd in [search, entry, hand, clear] {
            rd.finish(&mut self.blockers);
        }
        let what = ObjRef::Noted;
        let put = Effect::PutInto {
            what,
            to: CardDest::Battlefield { tapped },
            shuffle: false,
            controller: None,
            counters: Vec::new(),
            transformed: false,
            entering: Vec::new(),
            below: 0,
        };
        let mut steps = vec![Effect::Note(Box::new(find))];
        if optional {
            // The hand fallback sees the original object only if
            // it remains in the library after the entry attempt.
            steps.push(Effect::If {
                test: Condition::Compare {
                    amount: Amount::Noted(Vec::new()),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
                then: Box::new(Effect::If {
                    test,
                    then: Box::new(Effect::May(Box::new(put))),
                }),
            });
            steps.push(Effect::MoveAll {
                from: CardZone::Library,
                whose: PlayerRef::You,
                cards: vec![Selector {
                    noted: Some(true),
                    ..Selector::default()
                }],
                to: CardDest::Hand,
                shuffle: false,
                random_bottom: false,
                controller: None,
                stat: None,
            });
        } else {
            steps.push(Effect::IfElse {
                test,
                then: Box::new(put),
                otherwise: Box::new(Effect::ReturnToHand { what }),
            });
        }
        steps.push(Effect::Shuffle {
            who: PlayerRef::You,
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(steps),
        })
    }

    /// D-627. DefinedPlayer supplies each actual searcher. A new
    /// chooser, card filter, destination or shuffle rule is significant.
    pub(super) fn targeted_searches(&mut self, first: &'a Record) -> Option<Mode> {
        let max = first.get("TargetMax")?;
        let mut fields = vec![
            ("SP", "ChangeZone"),
            ("ValidTgts", "Player"),
            ("DefinedPlayer", "Targeted"),
            ("TargetMax", max),
            ("Origin", "Library"),
            ("ChangeNum", "1"),
        ];
        let (cards, to, optional) = match first.get("TargetMin")? {
            "2" if max == "2" => {
                fields.extend([
                    ("TargetMin", "2"),
                    ("Destination", "Library"),
                    ("LibraryPosition", "0"),
                    ("ChangeType", "Card"),
                ]);
                (Vec::new(), CardDest::LibraryTop, false)
            }
            "0" if self.svar(max)? == "PlayerCountPlayers$Amount" => {
                fields.extend([
                    ("TargetMin", "0"),
                    ("Destination", "Battlefield"),
                    ("ChangeType", "Land.Basic"),
                    ("Optional", "True"),
                    ("ShuffleNonMandatory", "True"),
                ]);
                (
                    vec![self.card_selector("Land.Basic")?],
                    CardDest::Battlefield { tapped: false },
                    true,
                )
            }
            _ => return None,
        };
        require_fields(first, &fields)?;
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "ChangeZone"), &mut chain, false)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ChooseCards {
                who: PlayerRef::TargetedPlayers,
                from: CardZone::Library,
                cards,
                count: Amount::Fixed(1),
                must: !optional,
                to,
                reveal: false,
                shuffle: true,
                optional,
                share_land_type: false,
                selection: None,
                by: Picker::Owner,
                shown: HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            },
        })
    }

    /// D-742. Keep the initial, offered and reward searches
    /// distinct. The Oracle wording establishes one final shuffle.
    pub(super) fn offer_land_search(&mut self, first: &'a Record) -> Option<Mode> {
        let offer = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.YouCtrl"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("NoShuffle", "True"),
                ("SubAbility", offer),
            ],
        )?;
        let offer = self.sub(offer)?;
        let reward = offer.get("SubAbility")?;
        require_fields(
            offer,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land"),
                ("DefinedPlayer", "Opponent"),
                ("RememberSearcher", "True"),
                ("Optional", "True"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("SubAbility", reward),
            ],
        )?;
        let reward = self.sub(reward)?;
        let clear = reward.get("SubAbility")?;
        require_fields(
            reward,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.YouCtrl"),
                ("ChangeNum", "Count$RememberedSize"),
                ("Hidden", "True"),
                ("Shuffle", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if !self.oracle_says("for each opponent who searches a library this way, search your library for a land card")
            || !self.oracle_says("then each player who searched a library this way shuffles"){
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::OfferLandSearch,
        })
    }

    /// CR 118.12, 701.23. The choice and the entire search are
    /// contingent on the single resolution payment.
    pub(super) fn matching_land_search(
        &mut self,
        first: &'a Record,
        cost: card_model::Cost,
    ) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChooseCard"),
                ("Cost", first.get("Cost")?),
                ("Choices", "Land.YouCtrl"),
                ("Mandatory", "True"),
                ("SubAbility", next),
            ],
        )?;
        let search = self.sub(next)?;
        let n = search.get("ChangeNum")?;
        let end = search.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Library"),
            ("Destination", "Battlefield"),
            ("ChangeType", "Land.Basic+sharesNameWith ChosenCard"),
            ("ChangeNum", n),
            ("SubAbility", end),
        ];
        let tapped = search.get("Tapped") == Some("True");
        if tapped {
            fields.push(("Tapped", "True"));
        }
        require_fields(search, &fields)?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;
        let limit = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Pay {
                who: PlayerRef::You,
                cost,
                paid: Box::new(Effect::matching_land_search(limit, tapped)),
                unpaid: Box::new(Effect::Seq(Vec::new())),
            },
        })
    }

    /// D-2506. Recognize the complete three-zone search, including the
    /// running maximum and any hand-only draw. No isolated zone can
    /// succeed if a later link is unsupported.
    pub(super) fn staged_name_search(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let mut next = first.get("SubAbility")?;
        let grave = first.head() == Some(("SP", "Pump"));
        let activated = root == "AB";
        let (target, effect) = if grave {
            require_fields(
                first,
                &[
                    ("SP", "Pump"),
                    ("ValidTgts", "Card.nonBasic"),
                    ("TgtZone", "Graveyard"),
                    ("RememberObjects", "Targeted"),
                    ("SubAbility", next),
                ],
            )?;
            (
                TargetFilter::CardInGraveyard {
                    whose: Who::Any,
                    cards: Selector {
                        not_supertypes: vec![Supertype::Basic],
                        ..Default::default()
                    },
                },
                Effect::SearchGraveyardName,
            )
        } else {
            let mut fields = vec![(root, "NameCard"), ("Defined", "You"), ("SubAbility", next)];
            if activated {
                fields.extend([("Cost", first.get("Cost")?), ("SorcerySpeed", "True")]);
            }
            require_fields(first, &fields)?;
            if self.svar("X")? != "Remembered$Amount"
                || self.svar("Y")? != "SVar$X/NMinus.4"
                || self.svar("Z")? != "Imprinted$Amount"
            {
                return None;
            }
            (TargetFilter::Opponent, Effect::SearchNamedAndDraw(4))
        };
        for zone in ["Graveyard", "Hand", "Library"] {
            let part = self.sub(next)?;
            next = part.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "ChangeZone"),
                ("Origin", zone),
                ("Destination", "Exile"),
                ("Chooser", "You"),
                ("SubAbility", next),
            ];
            if grave {
                let count = part.get("ChangeNum")?;
                if self.svar(count)? != format!("TargetedController$CardsIn{zone}") {
                    return None;
                }
                fields.extend([
                    ("ChangeNum", count),
                    ("ChangeType", "Remembered.sameName"),
                    ("DefinedPlayer", "TargetedController"),
                ]);
            } else {
                fields.extend([
                    ("ChangeType", "Card.NamedCard"),
                    ("RememberChanged", "True"),
                ]);
                if zone == "Graveyard" {
                    fields.push((
                        "ValidTgts",
                        if activated {
                            "Opponent"
                        } else {
                            "Player.Opponent"
                        },
                    ));
                }
                if zone == "Graveyard" && !activated {
                    fields.push(("ChangeNum", "4"));
                } else {
                    fields.extend([("DefinedPlayer", "Targeted"), ("ChangeNum", "Y")]);
                }
                if zone == "Hand" {
                    fields.push(("Imprint", "True"));
                }
            }
            if zone == "Graveyard" {
                fields.push(("Hidden", "True"));
            }
            if zone == "Library" {
                fields.push(("Shuffle", "True"));
            }
            require_fields(part, &fields)?;
        }
        let mut cleanup = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
        if !grave {
            let draw = self.sub(next)?;
            next = draw.get("SubAbility")?;
            require_fields(
                draw,
                &[
                    ("DB", "Draw"),
                    ("Defined", "Targeted"),
                    ("NumCards", "Z"),
                    ("SubAbility", next),
                ],
            )?;
            cleanup.push(("ClearImprinted", "True"));
            if activated {
                cleanup.push(("ClearNamedCard", "True"));
            }
        }
        require_fields(self.sub(next)?, &cleanup)?;
        Some(Mode {
            targets: vec![target],
            groups: Vec::new(),
            effect,
        })
    }

    /// D-2040. One opponent target for the whole spell or ability.
    /// All three zones share one maximum, including the graveyard.
    pub(super) fn search_named_cards(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (first.head()?.0, "NameCard"),
                ("Defined", "You"),
                ("SubAbility", next),
            ],
        )?;
        let find = self.sub(next)?;
        let max = find.get("ChangeNum")?;
        require_fields(
            find,
            &[
                ("DB", "ChangeZone"),
                ("ValidTgts", "Opponent"),
                ("ChangeType", "Card.NamedCard"),
                ("Origin", "Graveyard,Hand,Library"),
                ("DefinedPlayer", "Targeted"),
                ("Chooser", "You"),
                ("Destination", "Exile"),
                ("ChangeNum", max),
                ("Hidden", "True"),
            ],
        )?;
        let max = max.parse::<u32>().ok().filter(|&n| n > 0)?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::SearchNamedCards(max),
        })
    }

    /// D-743. Consume one unrestricted public choice and exactly
    /// the two linked instructions using that name.
    pub(super) fn exile_then_reveal_named(&mut self, first: &'a Record) -> Option<Mode> {
        let exile = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "NameCard"),
                ("Defined", "You"),
                ("SubAbility", exile),
            ],
        )?;
        let exile = self.sub(exile)?;
        let n = exile.get("DigNum")?;
        let reveal = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "Dig"),
                ("Defined", "You"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("SubAbility", reveal),
            ],
        )?;
        let count = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        require_fields(
            self.sub(reveal)?,
            &[
                ("DB", "DigUntil"),
                ("Valid", "Card.NamedCard"),
                ("FoundDestination", "Hand"),
                ("RevealedDestination", "Exile"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileThenRevealNamed(count),
        })
    }

    /// CR 406.3, 702.166. Require the complete linked
    /// instruction, including the fallback for an uncast card.
    pub(super) fn bargain_search(&mut self, first: &'a Record) -> Option<Mode> {
        let find = Rd::new(first, "ChangeZone");
        let cast = Rd::new(self.sub(find.get("SubAbility")?)?, "Play");
        let hand = Rd::new(self.sub(cast.get("SubAbility")?)?, "ChangeZone");
        let clear = Rd::new(self.sub(hand.get("SubAbility")?)?, "Cleanup");
        let max_mana_value = cast
            .get("ValidSA")?
            .strip_prefix("Spell.cmcLE")?
            .parse::<u32>()
            .ok()?;
        if find.get("ChangeNum") != Some("1")
            || find.get("ChangeType") != Some("Card")
            || find.get("Mandatory") != Some("True")
            || find.get("Origin") != Some("Library")
            || find.get("Destination") != Some("Exile")
            || find.get("ExileFaceDown") != Some("True")
            || find.get("RememberChanged") != Some("True")
            || !matches!(find.get("Shuffle"), None | Some("True"))
            || cast.rec.head() != Some(("DB", "Play"))
            || cast.get("Defined") != Some("Remembered")
            || cast.get("Condition") != Some("Bargain")
            || cast.get("ImprintPlayed") != Some("True")
            || cast.get("Controller") != Some("You")
            || cast.get("WithoutManaCost") != Some("True")
            || cast.get("Optional") != Some("True")
            || cast.get("Amount") != Some("All")
            || hand.rec.head() != Some(("DB", "ChangeZone"))
            || hand.get("Origin") != Some("Exile")
            || hand.get("Destination") != Some("Hand")
            || hand.get("Defined") != Some("Remembered")
            || hand.get("Hidden") != Some("True")
            || hand.get("ConditionDefined") != Some("Imprinted")
            || hand.get("ConditionPresent") != Some("Card")
            || hand.get("ConditionCompare") != Some("EQ0")
            || clear.rec.head() != Some(("DB", "Cleanup"))
            || clear.get("ClearRemembered") != Some("True")
            || clear.get("ClearImprinted") != Some("True")
        {
            return None;
        }
        for rd in [find, cast, hand, clear] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::BargainSearch { max_mana_value },
        })
    }

    /// D-2133. This ChangeZone omits its optional marker. The words
    /// distinguish it from a mandatory choice with the same fallback.
    pub(super) fn shared_land_offer(&mut self, first: &'a Record, offer: &str) -> Option<Mode> {
        if !self.oracle_says("each player may put a land card from their hand onto the battlefield")
        {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", "1"),
                ("SubAbility", offer),
            ],
        )?;
        let land = self.sub(offer)?;
        let fallback = land.get("SubAbility")?;
        require_fields(
            land,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land"),
                ("DefinedPlayer", "Player"),
                ("ChangeNum", "1"),
                ("RememberChanged", "True"),
                ("SubAbility", fallback),
            ],
        )?;
        let draw = self.sub(fallback)?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "OppNonRememberedOwner"),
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
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                },
                Effect::EachMayPutLand,
            ]),
        })
    }
}
