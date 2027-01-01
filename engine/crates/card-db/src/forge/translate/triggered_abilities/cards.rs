//! Triggered card selection, permissions, hidden zones and card draws.

use super::super::{Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, AffectZone, Amount, BasicLandType, Body, CardDest, CardType, CardZone, Condition,
    DamageBy, Effect, HandShown, Mode, ObjFilter, ObjRef, Picker, PlayerRef, ReplaceWith, Replaces,
    Selector, TargetFilter, TargetRef, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// D-1108. A single group and one draw for the actual
    /// arrivals. The actor choosing from each hand is its owner.
    pub(super) fn manifest_targeted_hands(&mut self, first: &'a Record) -> Option<Body> {
        let amount = first.get("Amount")?;
        let max = first.get("TargetMax")?;
        let draw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Manifest"),
                ("DefinedPlayer", "Targeted"),
                ("ValidTgts", "Player"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("Amount", amount),
                ("Choices", "Card.TargetedPlayerOwn"),
                ("ChoiceZone", "Hand"),
                ("RememberManifested", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let count = amount.parse::<u32>().ok().filter(|n| *n > 0)?;
        let draw = self.sub(draw)?;
        let number = draw.get("NumCards")?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("NumCards", number), ("SubAbility", clear)],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(number)? != "Remembered$Amount" {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Manifest"), &mut chain, false)?;
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Manifest {
                    who: PlayerRef::TargetedPlayers,
                    how: card_model::ManifestMode::Hand { cloak: false },
                    amount: Amount::Fixed(count),
                })),
                Effect::Draw {
                    who: PlayerRef::You,
                    // Only manifested cards, never tokens produced by replacements.
                    amount: Amount::Noted(vec![Selector {
                        token: Some(false),
                        ..Selector::default()
                    }]),
                },
            ]),
        }))
    }

    /// CR 603.6, 608.2d. The matching cards are fixed at the event.
    /// Choose one of the same objects when the trigger resolves.
    pub(super) fn choose_triggered_card(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        let filter = rec.get("ValidCards").unwrap_or("");
        let kind = filter.strip_suffix(".YouOwn").and_then(card_type);
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !matches!(
                kind,
                Some(
                    CardType::Creature
                        | CardType::Artifact
                        | CardType::Land
                        | CardType::Enchantment
                        | CardType::Planeswalker
                        | CardType::Battle
                )
            )
            || require_fields(
                rec,
                &[
                    ("Mode", "ChangesZoneAll"),
                    ("Origin", "Library"),
                    ("Destination", "Graveyard"),
                    ("ValidCards", filter),
                    ("TriggerZones", "Battlefield"),
                    ("Execute", exec),
                ],
            )
            .is_none()
            || require_fields(
                r,
                &[
                    ("DB", "ChangeZone"),
                    ("ChooseFromDefined", "TriggeredCards"),
                    ("ChangeNum", "1"),
                    ("Mandatory", "True"),
                    ("Hidden", "True"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                ],
            )
            .is_none()
        {
            self.block("ChangeZone:unsupported choice from triggering cards");
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Graveyard,
                cards: vec![Selector {
                    noted: Some(true),
                    ..Selector::default()
                }],
                count: Amount::Fixed(1),
                must: true,
                to: CardDest::Battlefield { tapped: false },
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                by: Picker::Owner,
                shown: HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            },
        }))
    }

    /// D-1596. Only a nonland in this group can be exiled and
    /// only that new exile object gets permission to be cast.
    pub(super) fn discard_group_permission(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let grant = r.get("StaticAbilities")?;
        require_fields(
            rec,
            &[
                ("Mode", "DiscardedAll"),
                ("ValidPlayer", "You"),
                ("ValidCard", "Card.nonLand"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        require_fields(
            r,
            &[
                ("AB", "Effect"),
                ("Cost", "ExileFromGrave<1/Card.TriggeredCards>"),
                ("RememberObjects", "ExiledCards"),
                ("StaticAbilities", grant),
                ("ExileOnMoved", "Stack"),
            ],
        )?;
        require_fields(
            self.sub(grant)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("MayPlay", "True"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::exiled_owner_cast());
        let choose = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Graveyard,
            cards: vec![Selector {
                noted: Some(true),
                ..Selector::default()
            }],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Owner,
            shown: HandShown::No,
            from_all: false,
            gain_control: false,
            search_also: Vec::new(),
        };
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(choose)),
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
        }))
    }

    /// D-595. TriggeredCards is the group that reached
    /// a public zone in this event, never all cards there.
    pub(super) fn triggered_land_cards(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || require_fields(
                rec,
                &[
                    ("Mode", "ChangesZoneAll"),
                    ("Origin", "Library"),
                    ("Destination", "Graveyard"),
                    ("ValidCards", "Land.YouOwn"),
                    ("TriggerZones", "Battlefield"),
                    ("Execute", exec),
                ],
            )
            .is_none()
            || require_fields(
                r,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("ChangeType", "Card.TriggeredCards"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("Tapped", "True"),
                ],
            )
            .is_none()
        {
            self.block("ChangeZoneAll:unsupported group of triggered cards");
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: true },
                shuffle: false,
                controller: None,
                counters: Vec::new(),
                transformed: false,
                below: 0,
                entering: Vec::new(),
            },
        }))
    }

    /// D-588. CR 603.6c. TriggeredCardLKICopy denotes the
    /// card that just arrived. Only the complete, untargeted
    /// shuffle of this card or its owner's graveyard is supported.
    pub(super) fn graveyard_shuffle(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || rec.get("Mode") != Some("ChangesZone")
            || !matches!(rec.get("Origin"), Some("Any" | "Library"))
            || rec.get("Destination") != Some("Graveyard")
            || rec.get("ValidCard") != Some("Card.Self")
            || rec.params.len() != 5 + usize::from(rec.get("TriggerDescription").is_some())
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        let action = self.sub(exec)?;
        if action.get("Origin") != Some("Graveyard")
            || action.get("Destination") != Some("Library")
            || action.get("Shuffle") != Some("True")
        {
            return None;
        }
        let library = rec.get("Origin") == Some("Library");
        let effect = match (action.head(), action.get("Defined")) {
            (Some(("DB", "ChangeZone")), Some("TriggeredCardLKICopy"))
                if !library && action.params.len() == 5 =>
            {
                Effect::PutInto {
                    what: ObjRef::ThisCard,
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                }
            }
            // D-1755. "Your" here refers to the trigger's controller,
            // even if a different player copies the triggered ability.
            (Some(("DB", "ChangeZoneAll")), None)
                if library && self.oracle_says("shuffle your graveyard into your library") =>
            {
                require_fields(
                    action,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("Origin", "Graveyard"),
                        ("Destination", "Library"),
                        ("Shuffle", "True"),
                        ("ChangeType", "Card.YouOwn"),
                    ],
                )?;
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Graveyard,
                    whose: PlayerRef::You,
                    random_bottom: false,
                    cards: Vec::new(),
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    controller: None,
                }
            }
            (Some(("DB", "ChangeZoneAll")), Some("TriggeredCardOwner"))
                if !library
                    && action.params.len() == 6
                    && action.get("ChangeType") == Some("Card") =>
            {
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Graveyard,
                    whose: PlayerRef::TriggeringPlayer,
                    random_bottom: false,
                    cards: vec![Selector::default()],
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    controller: None,
                }
            }
            _ => return None,
        };
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::ChangesZone {
                    from: if library {
                        vec![AffectZone::Library]
                    } else {
                        Vec::new()
                    },
                    to: vec![AffectZone::Graveyard],
                    what: ObjFilter::This,
                    one_or_more: false,
                },
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect,
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        ))
    }

    /// D-628. Both probes ask the same live land-count question.
    /// The final shuffle depends on searching, including on a miss.
    pub(super) fn search_while_behind(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 0
            || self.in_delayed
            || self.in_effect
            || !self.permanent()
            || rec.get("Mode") != Some("ChangesZone")
            || rec.get("ValidCard") != Some("Card.Self")
            || !self.oracle_says("if you search your library this way, shuffle")
            || !self.oracle_says(
                "if an opponent controls more lands than you, repeat this process once",
            )
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        let most = rec.get("CheckSVar")?;
        let cmp = rec.get("SVarCompare")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", exec),
                ("CheckSVar", most),
                ("SVarCompare", cmp),
                ("OptionalDecider", "You"),
            ],
        )?;
        if self.svar(most)? != "PlayerCountOpponents$HighestValid Land.YouCtrl"
            || self.svar(cmp.strip_prefix("GT")?)? != "Count$Valid Land.YouCtrl"
        {
            return None;
        }
        let first = self.sub(exec)?;
        let second = first.get("SubAbility")?;
        let filter = first.get("ChangeType")?;
        let kind = match filter {
            "Land.Plains" => BasicLandType::Plains,
            "Land.Island" => BasicLandType::Island,
            "Land.Forest" => BasicLandType::Forest,
            "Land.Mountain" => BasicLandType::Mountain,
            "Land.Swamp" => BasicLandType::Swamp,
            _ => return None,
        };
        let fields = [
            ("DB", "ChangeZone"),
            ("Origin", "Library"),
            ("Destination", "Battlefield"),
            ("ChangeType", filter),
            ("ChangeNum", "1"),
            ("RememberChanged", "True"),
            ("Tapped", "True"),
            ("NoShuffle", "True"),
        ];
        let mut first_fields = fields.to_vec();
        first_fields.push(("SubAbility", second));
        require_fields(first, &first_fields)?;
        let second = self.sub(second)?;
        let shuffle = second.get("SubAbility")?;
        let mut second_fields = fields.to_vec();
        second_fields.extend([
            ("Optional", "True"),
            ("ConditionCheckSVar", most),
            ("ConditionSVarCompare", cmp),
            ("SubAbility", shuffle),
        ]);
        require_fields(second, &second_fields)?;
        let shuffle = self.sub(shuffle)?;
        let clear = shuffle.get("SubAbility")?;
        require_fields(
            shuffle,
            &[
                ("DB", "Shuffle"),
                ("Defined", "You"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                intervening_if: Some(Condition::OpponentControlsMore(Selector {
                    types: vec![CardType::Land],
                    ..Default::default()
                })),
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::SearchWhileBehind(kind),
                }),
            },
        ))
    }

    /// CR 121.6, 614.1a, 616.1. Only this exact chain is an
    /// instruction to replace the first draw, regardless of the
    /// subsequent location of the card put into exile.
    pub(super) fn next_draw_exile(&mut self, rec: &'a Record, exec: &'a str) -> Option<AbilityDef> {
        require_fields(
            rec,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "Opponent"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting!=0
            || !self.face.oracle.as_deref()?.contains("the next time they would draw a card this turn, instead they exile the top card of their library. They may play it this turn")
        {
            return None;
        }
        let effect = self.sub(exec)?;
        let replacement = effect.get("ReplacementEffects")?;
        let play = effect.get("StaticAbilities")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "TriggeredPlayer"),
                ("ReplacementEffects", replacement),
                ("StaticAbilities", play),
                ("ExileOnMoved", "Exile"),
            ],
        )?;
        let draw = self.sub(replacement)?;
        let action = draw.get("ReplaceWith")?;
        require_fields(
            draw,
            &[
                ("Event", "Draw"),
                ("ValidPlayer", "Player.IsRemembered"),
                ("ReplaceWith", action),
                ("IsPresent", "Card.IsRemembered"),
                ("PresentZone", "Exile"),
                ("PresentCompare", "EQ0"),
            ],
        )?;
        require_fields(
            self.sub(action)?,
            &[
                ("DB", "Dig"),
                ("ConditionDefined", "Remembered"),
                ("Defined", "ReplacedPlayer"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayPlayer", "CardOwner"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let permission = self.granted.len() as u16;
        self.granted.push(card_model::play_exiled_cards());
        let rule = self.granted.len() as u16;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::Draw(card_model::DrawCondition::NextOfRemembered),
            with: ReplaceWith::DrawInstead(card_model::DrawAction::ExileForPlay(permission)),
        });
        Some(AbilityDef::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                whose: Who::Opponent,
            },
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ReplaceNextDraw { rule },
            }),
            intervening_if: None,
            once_each_turn: false,
        })
    }

    pub(super) fn exile_hand_to_draw(&self, rec: &Record, exec: &str, r: &Record) -> Option<Body> {
        // CR 118.12. The whole hand can be exiled even
        // when empty. One decision commits both actions.
        if !self.oracle_says("you may exile your hand. if you do, draw ")
            || self.granting != 0
            || self.in_effect
            || self.in_delayed
            || require_fields(
                rec,
                &[
                    ("Mode", "SpellCast"),
                    ("ValidCard", "Card.Self"),
                    ("Execute", exec),
                ],
            )
            .is_none()
        {
            return None;
        }
        let n = r.get("NumCards")?;
        require_fields(
            r,
            &[
                ("AB", "Draw"),
                ("Cost", "ExileFromHand<1/All>"),
                ("Defined", "You"),
                ("NumCards", n),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::Seq(vec![
                Effect::MoveAll {
                    from: CardZone::Hand,
                    whose: PlayerRef::You,
                    cards: Vec::new(),
                    to: CardDest::Exile,
                    controller: None,
                    shuffle: false,
                    random_bottom: false,
                    stat: None,
                },
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(positive_keyword_number(n)?),
                },
            ]))),
        }))
    }

    /// CR 121.2, 607.1. The mandatory reveal and each linked branch
    /// are separate abilities. A nonmatch still reveals the draw.
    pub(super) fn first_draw_reveal(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<Vec<AbilityDef>> {
        use card_model::{PlayerRule, RevealedDraw};
        if !self.permanent()
            || self.granting != 0
            || self.in_effect
            || self.in_delayed
            || self.oracle_says("may reveal the first card")
        {
            return None;
        }
        let own_turn = rec.get("PlayerTurn").is_some();
        if !self.oracle_says(if own_turn {
            "reveal the first card you draw on each of your turns"
        } else {
            "reveal the first card you draw each turn"
        }) {
            return None;
        }
        let mut fields = vec![
            ("Mode", "Drawn"),
            ("ValidCard", "Card.YouOwn"),
            ("Number", "1"),
            ("Static", "True"),
            ("Execute", exec),
            ("ForReveal", "True"),
            ("TriggerZones", "Battlefield"),
        ];
        if own_turn {
            fields.push(("PlayerTurn", "True"));
        }
        require_fields(rec, &fields)?;
        let reveal = self.sub(exec)?;
        let mut next = reveal.get("SubAbility")?;
        require_fields(
            reveal,
            &[
                ("DB", "Reveal"),
                ("Defined", "You"),
                ("RevealDefined", "TriggeredCard"),
                ("RememberRevealed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let mut abilities = vec![AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::RevealFirstDraw { own_turn },
            only_if: None,
        }];
        for _ in 0..2 {
            let row = self.sub(next)?;
            let filter = row.get("ConditionPresent")?;
            let action = row.get("Execute")?;
            next = row.get("SubAbility")?;
            require_fields(
                row,
                &[
                    ("DB", "ImmediateTrigger"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", filter),
                    ("Execute", action),
                    ("SubAbility", next),
                ],
            )?;
            let kind = match filter {
                "Card.Creature+YouCtrl" => RevealedDraw::Creature,
                "Land.Basic+YouCtrl" => RevealedDraw::BasicLand,
                "Card.Land+YouCtrl" => RevealedDraw::Land,
                "Card.nonLand+YouCtrl" => RevealedDraw::Nonland,
                _ => return None,
            };
            let action = self.sub(action)?;
            let (targets, effect) = if kind == RevealedDraw::Nonland {
                let n = action.get("NumDmg")?;
                require_fields(
                    action,
                    &[("DB", "DealDamage"), ("ValidTgts", "Any"), ("NumDmg", n)],
                )?;
                (
                    vec![TargetFilter::AnyTarget],
                    Effect::DealDamage {
                        by: DamageBy::This,
                        to: TargetRef::Target(0),
                        amount: Amount::Fixed(positive_keyword_number(n)?),
                    },
                )
            } else {
                require_fields(action, &[("DB", "Draw")])?;
                (
                    Vec::new(),
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    },
                )
            };
            abilities.push(AbilityDef::Triggered {
                when: Trigger::RevealsFirstDraw(kind),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets,
                    groups: Vec::new(),
                    effect,
                }),
            });
            if kind != RevealedDraw::Land {
                break;
            }
        }
        require_fields(
            self.sub(next)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(abilities)
    }

    /// D-2620, CR 113.6, 603.6a. The event alone cannot supply
    /// the zone for an observer of another permanent. Require one
    /// direct printed ability with this exact event and action.
    pub(super) fn printed_entry_draw(&self, rec: &Record) -> Option<()> {
        if !self.permanent()
            || self.in_delayed
            || self.in_effect
            || self.granting > 0
            || self.face.triggers.len() != 1
        {
            return None;
        }
        let filter = rec.get("ValidCard")?;
        let (kind, properties) = filter.split_once('.')?;
        if !matches!(properties, "Other+YouCtrl" | "YouCtrl+Other")
            || !matches!(
                card_type(kind)?,
                CardType::Artifact
                    | CardType::Battle
                    | CardType::Creature
                    | CardType::Enchantment
                    | CardType::Land
                    | CardType::Planeswalker
            )
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", filter),
                ("Execute", exec),
            ],
        )?;
        let (_, draw) = self.records.iter().find(|(name, _)| name == exec)?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("Defined", "You"), ("NumCards", "1")],
        )?;
        let text = self.face.oracle.as_deref()?.replace("\\n", "\n");
        let (plain, _) = super::super::outright_and_quoted(&text);
        let mut printed = plain
            .lines()
            .map(str::trim)
            .filter(|s| s.starts_with("when ") || s.starts_with("whenever "));
        let kind = kind.to_lowercase();
        (printed.next()? == format!("whenever another {kind} you control enters, draw a card.")
            && printed.next().is_none())
        .then_some(())
    }
}
