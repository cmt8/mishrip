//! Compile choices across multiple objects or players, preserving who
//! chooses and when all choices take effect.

use super::{Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Affected, Amount, Body, CardDest, CardType, CardZone, Cmp, CombatRule, Condition,
    ContinuousEffect, CounterKind, Effect, Mode, ObjRef, Picker, PlayerRef, Selector, Supertype,
    TargetFilter, Who,
};

impl<'a> Tx<'a> {
    /// D-2479. The survivor filter in the final instruction must
    /// exclude exactly the same class of permanents as the choice.
    pub(super) fn choose_survivors_before_destruction(
        &mut self,
        first: &'a Record,
    ) -> Option<Mode> {
        let choose = first.get("RepeatSubAbility")?;
        let destroy = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", choose),
                ("SubAbility", destroy),
            ],
        )?;
        let pick = self.sub(choose)?;
        let amount = pick.get("Amount")?;
        let count = u8::try_from(positive_keyword_number(amount)?).ok()?;
        let filter = pick.get("Choices")?;
        let (cards, destroyed) = match filter {
            "Permanent.nonLand+RememberedPlayerCtrl" => (
                card_model::SurvivorPool::NonlandPermanents,
                "Permanent.nonLand+!IsRemembered",
            ),
            "Creature.RememberedPlayerCtrl" => (
                card_model::SurvivorPool::Creatures,
                "Creature.!IsRemembered",
            ),
            "Land.RememberedPlayerCtrl" => (card_model::SurvivorPool::Lands, "Land.!IsRemembered"),
            _ => return None,
        };
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Defined", "Remembered"),
            ("Choices", filter),
            ("Amount", amount),
            ("Mandatory", "True"),
            ("RememberChosen", "True"),
        ];
        if let Some(title) = pick.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(pick, &fields)?;
        let destroy = self.sub(destroy)?;
        let end = destroy.get("SubAbility")?;
        require_fields(
            destroy,
            &[
                ("DB", "DestroyAll"),
                ("ValidCards", destroyed),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::KeepSome(card_model::KeepSome {
                cards,
                count,
                each: true,
                up_to: false,
                rest: card_model::RemainingAction::Destroy,
            }),
        })
    }

    /// D-2479. The spell controller makes all of these choices
    /// after damage. Both instructions must test the same cast origin.
    pub(super) fn destroy_opposing_after_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let damage = first.get("NumDmg")?;
        let repeat = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DamageAll"),
                ("ValidCards", "Creature"),
                ("NumDmg", damage),
                ("SubAbility", repeat),
            ],
        )?;
        let damage = positive_keyword_number(damage)?;
        let repeat = self.sub(repeat)?;
        let choose = repeat.get("RepeatSubAbility")?;
        let destroy = repeat.get("SubAbility")?;
        let condition = repeat.get("ConditionCheckSVar")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player.Opponent"),
                ("RepeatSubAbility", choose),
                ("ConditionCheckSVar", condition),
                ("SubAbility", destroy),
            ],
        )?;
        let pick = self.sub(choose)?;
        let choices = pick.get("Choices")?;
        require_fields(
            pick,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "You"),
                ("Choices", choices),
                ("Mandatory", "True"),
                ("RememberChosen", "True"),
            ],
        )?;
        let mut types = Vec::new();
        for filter in choices.split(',') {
            let kind = card_type(filter.strip_suffix(".ControlledBy Remembered")?)?;
            if !card_model::KeepByType::PERMANENT_TYPES.contains(&kind) || types.contains(&kind) {
                return None;
            }
            types.push(kind);
        }
        let destroy = self.sub(destroy)?;
        let clear = destroy.get("SubAbility")?;
        require_fields(
            destroy,
            &[
                ("DB", "DestroyAll"),
                ("ValidCards", "Permanent.IsRemembered"),
                ("ConditionCheckSVar", condition),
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
        let cast = self.svar(condition)?;
        if cast != "Count$wasCastFromExile.1.0" {
            return None;
        }
        let amount = self.expr_text(cast, 0)?;
        let choice = Effect::ChooseCards {
            who: PlayerRef::EachOpponent,
            from: CardZone::Battlefield,
            cards: vec![Selector {
                types,
                ..Selector::default()
            }],
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Stay,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Player(PlayerRef::You),
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::DamageEach {
                    each: Selector {
                        types: vec![CardType::Creature],
                        ..Selector::default()
                    },
                    amount: Amount::Fixed(damage),
                },
                Effect::If {
                    test: Condition::Compare {
                        amount,
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::Seq(vec![
                        Effect::Note(Box::new(choice)),
                        Effect::DestroyAll(Selector {
                            noted: Some(true),
                            ..Selector::default()
                        }),
                    ])),
                },
            ]),
        })
    }

    /// CR 614.10. The opponent's choice applies to every matching
    /// draw step or phase, even those added later this turn.
    pub(super) fn skip_turn_part(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{ReplaceWith, Replaces, TurnPart};
        let choices = first.get("Choices")?;
        require_fields(
            first,
            &[
                ("DB", "GenericChoice"),
                ("Defined", "TriggeredPlayer"),
                ("Choices", choices),
                ("ShowChoice", "ExceptSelf"),
            ],
        )?;
        let mut names = choices.split(',');
        let mut options = Vec::new();
        for (field, value, part) in [
            ("Step", "Draw", TurnPart::Draw),
            ("Phase", "Main", TurnPart::Main),
            ("Phase", "BeginCombat", TurnPart::Combat),
        ] {
            require_fields(
                self.sub(names.next()?)?,
                &[
                    ("DB", "SkipPhase"),
                    ("Defined", "TriggeredPlayer"),
                    (field, value),
                    ("Duration", "EndOfTurn"),
                ],
            )?;
            let abilities = self.give(vec![AbilityDef::Replacement {
                replaces: Replaces::TurnPart(part),
                with: ReplaceWith::Skip,
            }]);
            options.push(Effect::Lasting {
                abilities,
                about: None,
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            });
        }
        names.next().is_none().then_some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseOne {
                who: PlayerRef::TriggeringPlayer,
                options,
            },
        })
    }

    /// D-2579. Compare the highest individual loss for token creation.
    /// Use the same threshold on each opponent for the subsequent choice.
    pub(super) fn villainous_after_loss(&mut self, first: &'a Record) -> Option<Mode> {
        let token = first.get("TokenScript")?;
        let test = first.get("ConditionCheckSVar")?;
        let comparison = first.get("ConditionSVarCompare")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Token"),
                ("TokenOwner", "You"),
                ("TokenScript", token),
                ("ConditionCheckSVar", test),
                ("ConditionSVarCompare", comparison),
                ("SubAbility", next),
            ],
        )?;
        if token.is_empty() || token.contains(',') {
            return None;
        }
        let (true, at_least) = self.individual_life_loss(test, comparison)? else {
            return None;
        };
        let choice = self.sub(next)?;
        let defined = choice.get("Defined")?;
        let options = choice.get("Choices")?;
        require_fields(
            choice,
            &[
                ("DB", "VillainousChoice"),
                ("Defined", defined),
                ("Choices", options),
            ],
        )?;
        if self.compare(defined.strip_prefix("Opponent.LostLifeThisTurn ")?)?
            != (Cmp::AtLeast, at_least)
            || !self.oracle_says(&format!(
                "if an opponent lost {at_least} or more life this turn. then each opponent who lost {at_least} or more life this turn faces a villainous choice"
            ))
        {
            return None;
        }
        let (draw, discard) = options.split_once(',')?;
        require_fields(
            self.sub(draw)?,
            &[("DB", "Draw"), ("Defined", "You"), ("NumCards", "1")],
        )?;
        require_fields(
            self.sub(discard)?,
            &[
                ("DB", "Discard"),
                ("Defined", "Remembered"),
                ("NumCards", "1"),
                ("Mode", "TgtChoose"),
            ],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::If {
                    test: Condition::PlayerComparison(
                        card_model::PlayerComparison::LostLifeThisTurn {
                            opponent: true,
                            at_least,
                        },
                    ),
                    then: Box::new(Effect::CreateToken {
                        who: PlayerRef::You,
                        token: token.to_string(),
                        count: Amount::Fixed(1),
                    }),
                },
                Effect::VillainousChoice(card_model::VillainousChoice::DrawOrDiscardAfterLoss {
                    at_least,
                }),
            ]),
        })
    }

    /// CR 701.55a–b. A targeted opponent may choose discard even
    /// with fewer than the required number of cards in hand.
    pub(super) fn villainous_discard_or_cast(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("NumCards")?;
        let draw = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Draw"),
                ("NumCards", n),
                ("Defined", "You"),
                ("SubAbility", next),
            ],
        )?;
        let choice = self.sub(next)?;
        let options = choice.get("Choices")?;
        require_fields(
            choice,
            &[
                ("DB", "VillainousChoice"),
                ("Choices", options),
                ("ValidTgts", "Opponent"),
            ],
        )?;
        let (discard, cast) = options.split_once(',')?;
        let discard = self.sub(discard)?;
        let n = discard.get("NumCards")?;
        let count = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Defined", "Targeted"),
                ("NumCards", n),
                ("Mode", "TgtChoose"),
            ],
        )?;
        require_fields(
            self.sub(cast)?,
            &[
                ("DB", "Play"),
                ("Valid", "Card.YouCtrl"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Hand"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(draw),
                },
                Effect::VillainousChoice(card_model::VillainousChoice::DiscardOrCast { count }),
            ]),
        })
    }

    /// CR 701.12c. Bind the remembered number and its single
    /// consumer together, with no memory left after resolution.
    pub(super) fn life_exchange_followup(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::LifeExchange;
        let next = first.get("SubAbility")?;
        let follow = self.sub(next)?;
        let clear = follow.get("SubAbility")?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        let rule = match first.head()? {
            ("SP", "ExchangeLife") => {
                require_fields(
                    first,
                    &[
                        ("SP", "ExchangeLife"),
                        ("TargetMin", "2"),
                        ("TargetMax", "2"),
                        ("ValidTgts", "Player"),
                        ("RememberDifference", "True"),
                        ("SubAbility", next),
                    ],
                )?;
                let token = follow.get("TokenScript")?;
                let n = follow.get("TokenPower")?;
                require_fields(
                    follow,
                    &[
                        ("DB", "Token"),
                        ("TokenScript", token),
                        ("TokenOwner", "You"),
                        ("TokenPower", n),
                        ("TokenToughness", n),
                        ("SubAbility", clear),
                    ],
                )?;
                if self.svar(n)? != "Count$RememberedNumber/Abs"
                    || !self.known.sized_tokens.contains(token)
                    || self.known.aura_tokens.contains(token)
                {
                    return None;
                }
                self.append_targets(&mut chain, TargetFilter::Player, 2, 2)?;
                self.token_script(token);
                LifeExchange::TokenForDifference {
                    token: token.into(),
                }
            }
            ("DB", "ExchangeLife") if self.optional_trigger && self.trig.entered => {
                require_fields(
                    first,
                    &[
                        ("DB", "ExchangeLife"),
                        ("ValidTgts", "Opponent"),
                        ("RememberOwnLoss", "True"),
                        ("SubAbility", next),
                    ],
                )?;
                let n = follow.get("NumCards")?;
                require_fields(
                    follow,
                    &[
                        ("DB", "Draw"),
                        ("Defined", "You"),
                        ("NumCards", n),
                        ("SubAbility", clear),
                    ],
                )?;
                if self.svar(n)? != "Count$RememberedNumber" {
                    return None;
                }
                self.append_targets(&mut chain, TargetFilter::Opponent, 1, 1)?;
                LifeExchange::DrawForLoss
            }
            _ => return None,
        };
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ExchangeLifeTotals(rule),
        })
    }

    /// CR 701.9, 121.2. A separate discard count per friend,
    /// then a single damage instruction for the foes.
    fn redraw_and_damage(&mut self, friend: &'a Record, foe: &'a Record) -> Option<()> {
        let discard = friend.get("RepeatSubAbility")?;
        require_fields(
            friend,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Remembered"),
                ("ClearRememberedBeforeLoop", "True"),
                ("RepeatSubAbility", discard),
            ],
        )?;
        let discard = self.sub(discard)?;
        let draw = discard.get("SubAbility")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Defined", "Player.IsRemembered"),
                ("Mode", "Hand"),
                ("RememberDiscarded", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let amount = draw.get("NumCards")?;
        let reset = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "Player.IsRemembered"),
                ("NumCards", amount),
                ("SubAbility", reset),
            ],
        )?;
        if self.svar(amount)? != "Remembered$Amount/Plus.1" {
            return None;
        }
        require_fields(
            self.sub(reset)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let damage = foe.get("RepeatSubAbility")?;
        require_fields(
            foe,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Remembered"),
                ("ClearRememberedBeforeLoop", "True"),
                ("RepeatSubAbility", damage),
                ("DamageMap", "True"),
            ],
        )?;
        let damage = self.sub(damage)?;
        let count = damage.get("NumDmg")?;
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Player.IsRemembered"),
                ("NumDmg", count),
            ],
        )?;
        (self.svar(count)? == "Count$ValidHand Card.RememberedPlayerCtrl").then_some(())
    }

    /// CR 101.4. Each player acts on their own creatures. The
    /// friend places the counters or creates their copy personally.
    fn creature_groups(
        &mut self,
        friend: &'a Record,
        foe: &'a Record,
    ) -> Option<card_model::FriendOrFoe> {
        use card_model::FriendOrFoe;
        if friend.head() == Some(("DB", "PutCounterAll")) {
            require_fields(
                friend,
                &[
                    ("DB", "PutCounterAll"),
                    ("ValidCards", "Creature.RememberedPlayerCtrl"),
                    ("CounterType", "P1P1"),
                    ("CounterNum", "1"),
                    ("Placer", "Controller"),
                ],
            )?;
            let tap = foe.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "ChooseCard"),
                ("Defined", "Remembered"),
                ("Choices", "Creature.untapped"),
                ("ControlledByPlayer", "Chooser"),
                ("Amount", "1"),
                ("Mandatory", "True"),
                ("Reveal", "True"),
                ("SubAbility", tap),
            ];
            if let Some(title) = foe.get("ChoiceTitle") {
                fields.push(("ChoiceTitle", title));
            }
            require_fields(foe, &fields)?;
            require_fields(
                self.sub(tap)?,
                &[
                    ("DB", "TapAll"),
                    ("ValidCards", "Creature.nonChosenCard+RememberedPlayerCtrl"),
                    ("TapperController", "True"),
                ],
            )?;
            return Some(FriendOrFoe::GrowOrTap);
        }
        let copy = friend.get("RepeatSubAbility")?;
        require_fields(
            friend,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Remembered"),
                ("RepeatSubAbility", copy),
                ("ClearRememberedBeforeLoop", "True"),
                ("ChangeZoneTable", "True"),
            ],
        )?;
        require_fields(
            self.sub(copy)?,
            &[
                ("DB", "CopyPermanent"),
                ("Choices", "Creature.RememberedPlayerCtrl"),
                ("Chooser", "Remembered"),
                ("Controller", "Remembered"),
            ],
        )?;
        require_fields(
            foe,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("ChangeType", "Creature"),
                ("Mandatory", "True"),
                ("Hidden", "True"),
                ("DefinedPlayer", "Remembered"),
            ],
        )?;
        Some(FriendOrFoe::CopyOrReturn)
    }

    /// CR 608.2d. Both actions refer only to the group they
    /// receive. The order comes from the Choices parameter.
    pub(super) fn friend_or_foe(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::FriendOrFoe;
        let choices = first.get("Choices")?;
        require_fields(
            first,
            &[
                ("SP", "AssignGroup"),
                ("Defined", "Player"),
                ("Choices", choices),
            ],
        )?;
        let (friend, foe) = choices.split_once(',')?;
        let friend = self.sub(friend)?;
        let foe = self.sub(foe)?;
        if friend.head() == Some(("DB", "PutCounterAll"))
            || foe.head() == Some(("DB", "ChangeZone"))
        {
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::FriendOrFoe(self.creature_groups(friend, foe)?),
            });
        }
        if friend.head() == Some(("DB", "RepeatEach")) {
            self.redraw_and_damage(friend, foe)?;
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::FriendOrFoe(FriendOrFoe::RedrawOrDamage),
            });
        }
        let rule = match (friend.get("Origin")?, foe.get("SacValid")?) {
            ("Library", "Artifact,Enchantment") => {
                require_fields(
                    friend,
                    &[
                        ("DB", "ChangeZone"),
                        ("DefinedPlayer", "Remembered"),
                        ("Origin", "Library"),
                        ("Destination", "Battlefield"),
                        ("ChangeType", "Land"),
                        ("ChangeNum", "1"),
                        ("Tapped", "True"),
                    ],
                )?;
                FriendOrFoe::SearchOrSacrifice
            }
            ("Graveyard", "Creature") => {
                require_fields(
                    friend,
                    &[
                        ("DB", "ChangeZone"),
                        ("DefinedPlayer", "Remembered"),
                        ("Origin", "Graveyard"),
                        ("Destination", "Hand"),
                        ("ChangeType", "Creature"),
                        ("Hidden", "True"),
                        ("Mandatory", "True"),
                    ],
                )?;
                FriendOrFoe::RecoverOrSacrifice
            }
            _ => return None,
        };
        require_fields(
            foe,
            &[
                ("DB", "Sacrifice"),
                ("Defined", "Remembered"),
                ("SacValid", foe.get("SacValid")?),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::FriendOrFoe(rule),
        })
    }

    /// CR 601.2c, 608.2b. Bind each optional slot to its player.
    /// Only actual departures pay out, using the last controller.
    pub(super) fn cloak_for_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let max = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        let valid = first.get("ValidTgts")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("TargetsForEachPlayer", "True"),
                ("RememberLKI", "True"),
                ("SubAbility", next),
            ],
        )?;
        if valid != "Permanent.nonLand" || self.svar(max)? != "PlayerCountPlayers$Amount" {
            return None;
        }
        let cloak = self.sub(next)?;
        let end = cloak.get("SubAbility")?;
        require_fields(
            cloak,
            &[
                ("DB", "Cloak"),
                ("Amount", "1"),
                ("Defined", "TopOfLibrary"),
                ("DefinedPlayer", "RememberedController"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        chain.groups.first_mut()?.variable = Some(card_model::VariableTargets::PerPlayer);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::EachTarget(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                })))),
                Effect::CloakForExiled,
            ]),
        })
    }

    /// D-2142. The script tallies decisions. The explicit condition
    /// requires the same permanents to still be on the battlefield.
    pub(super) fn offer_target_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let max = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Pump"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("TargetsForEachPlayer", "True"),
                ("SubAbility", next),
            ],
        )?;
        if self.svar(max)? != "PlayerCountOpponents$Amount"
            || !self
                .oracle_says("if one or more of the chosen permanents are still on the battlefield")
            || !self.oracle_says("up to that many land cards")
        {
            return None;
        }
        let repeat = self.sub(next)?;
        let decide = repeat.get("RepeatSubAbility")?;
        let exile = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "TargetedController"),
                ("RepeatSubAbility", decide),
                ("SubAbility", exile),
            ],
        )?;
        let choice = self.sub(decide)?;
        let options = choice.get("Choices")?;
        require_fields(
            choice,
            &[
                ("DB", "GenericChoice"),
                ("Choices", options),
                ("Defined", "Remembered"),
                ("ShowChoice", "ExceptSelf"),
            ],
        )?;
        let (take, leave) = options.split_once(',')?;
        require_fields(
            self.sub(take)?,
            &[
                ("DB", "Pump"),
                ("Defined", "Targeted.RememberedPlayerCtrl"),
                ("RememberPumped", "True"),
            ],
        )?;
        let add = self.sub(leave)?;
        let count = add.get("SVar")?;
        require_fields(
            add,
            &[
                ("DB", "StoreSVar"),
                ("SVar", count),
                ("Type", "CountSVar"),
                ("Expression", &format!("{count}/Plus.1")),
            ],
        )?;
        if self.svar(count)? != "Number$0" {
            return None;
        }
        let batch = self.sub(exile)?;
        let find = batch.get("SubAbility")?;
        require_fields(
            batch,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", "Card.IsRemembered"),
                ("SubAbility", find),
            ],
        )?;
        let search = self.sub(find)?;
        let end = search.get("SubAbility")?;
        require_fields(
            search,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land"),
                ("Tapped", "True"),
                ("ChangeNum", count),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        if !matches!(chain.targets.as_slice(),[f @ TargetFilter::Permanent(_)] if f.for_opponent())
        {
            return None;
        }
        chain.groups.first_mut()?.variable =
            Some(card_model::VariableTargets::PerOpponent { required: false });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::OfferTargetExileForLands,
        })
    }

    /// CR 601.2c, 603.3d, 701.15. Preserve the opponent chosen
    /// for each optional slot, with one reward for the entire group.
    pub(super) fn goad_for_power(&mut self, first: &'a Record) -> Option<Mode> {
        if !(self.trig.entered && self.trig.it_is_this && self.permanent())
            || self.in_delayed
            || self.in_effect
        {
            return None;
        }
        let max = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Goad"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("ValidTgts", "Creature.OppCtrl"),
                ("TargetsForEachPlayer", "True"),
                ("RememberGoaded", "True"),
                ("SubAbility", next),
            ],
        )?;
        if self.svar(max)? != "PlayerCountOpponents$Amount" {
            return None;
        }
        let counters = self.sub(next)?;
        let power = counters.get("CounterNum")?;
        let end = counters.get("SubAbility")?;
        require_fields(
            counters,
            &[
                ("DB", "PutCounter"),
                ("CounterType", "P1P1"),
                ("CounterNum", power),
                ("SubAbility", end),
            ],
        )?;
        if self.svar(power)? != "Remembered$CardPower" {
            return None;
        }
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Goad"), &mut chain, false)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::GoadForPower,
        })
    }

    /// D-1414. Note the whole batch. Only the source's controller
    /// checks for a successful destruction and only once.
    pub(super) fn destroy_per_controller(&mut self, first: &'a Record) -> Option<Mode> {
        if !(self.trig.entered && self.trig.it_is_this && self.permanent()) {
            return None;
        }
        let max = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Destroy"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("TargetsForEachPlayer", "True"),
                ("RememberLKI", "True"),
                ("SubAbility", next),
            ],
        )?;
        let reward = self.sub(next)?;
        let number = reward.get("CounterNum")?;
        let end = reward.get("SubAbility")?;
        require_fields(
            reward,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", "P1P1"),
                ("CounterNum", number),
                ("ConditionDefined", "RememberedLKI"),
                ("ConditionPresent", "Creature.YouCtrl"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let count = positive_keyword_number(number)?;
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Destroy"), &mut chain, false)?;
        let mode = Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::EachTarget(Box::new(Effect::Destroy {
                    what: ObjRef::Target(0),
                })))),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(vec![Selector {
                            types: vec![CardType::Creature],
                            controller: Who::You,
                            ..Default::default()
                        }]),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::PutCounters {
                        what: ObjRef::This,
                        kind: CounterKind::PlusOne,
                        count: Amount::Fixed(count),
                    }),
                },
            ]),
        };
        mode.destroy_each_player_reward()?;
        Some(mode)
    }

    /// D-1070. Choose a public number during resolution and
    /// use it in the following creature instruction only.
    pub(super) fn choose_sweep_number(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::NumberedSweep;
        let lo = first.get("Min")?;
        let hi = first.get("Max")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChooseNumber"),
                ("Defined", "You"),
                ("Min", lo),
                ("Max", hi),
                ("SubAbility", next),
            ],
        )?;
        let min = lo.parse::<u8>().ok()?;
        let max = hi.parse::<u8>().ok()?;
        if min > max || self.svar("X")? != "Count$ChosenNumber" {
            return None;
        }
        let then = self.sub(next)?;
        let action = match then.head()? {
            ("DB", "DestroyAll") => {
                require_fields(
                    then,
                    &[("DB", "DestroyAll"), ("ValidCards", "Creature.powerGEX")],
                )?;
                NumberedSweep::DestroyByPower
            }
            ("DB", "Sacrifice") => {
                require_fields(
                    then,
                    &[
                        ("DB", "Sacrifice"),
                        ("Defined", "Player"),
                        ("SacValid", "Creature"),
                        ("Amount", "X"),
                    ],
                )?;
                NumberedSweep::Sacrifice
            }
            _ => return None,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseSweepNumber { min, max, action },
        })
    }

    /// D-777. Tied highest and tied lowest choices have
    /// separate instructions. The same numbers determine both.
    pub(super) fn secret_numbers(&mut self, first: &'a Record) -> Option<Mode> {
        let high = first.get("Highest")?;
        let rest = first.get("NotLowest")?;
        require_fields(
            first,
            &[
                ("SP", "ChooseNumber"),
                ("Defined", "Player"),
                ("Secretly", "True"),
                ("Highest", high),
                ("NotLowest", rest),
            ],
        )?;
        require_fields(
            self.sub(high)?,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Remembered"),
                ("NumDmg", "Count$ChosenNumber"),
            ],
        )?;
        let discard = self.sub(rest)?;
        let key = discard.get("SubAbility")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Defined", "Remembered"),
                ("Mode", "Hand"),
                ("SubAbility", key),
            ],
        )?;
        let draw = self.sub(key)?;
        let count = draw.get("NumCards")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "Remembered"),
                ("NumCards", count),
            ],
        )?;
        let draws = count.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::SecretNumbers { draws },
        })
    }

    /// A whole chain (an ability and its `SubAbility$` descendants) as one mode.
    pub(super) fn distribute_benefits(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let choose = |r: &'a Record, choices: &str, test: Option<&str>| -> Option<&'a str> {
            let next = r.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", choices),
                ("RememberChosen", "True"),
                ("SubAbility", next),
            ];
            if let Some(t) = r.get("ChoiceTitle") {
                fields.push(("ChoiceTitle", t));
            }
            if let Some(check) = test {
                fields.extend([
                    ("ConditionCheckSVar", check),
                    ("ConditionSVarCompare", "GE3"),
                ]);
            }
            require_fields(r, &fields)?;
            Some(next)
        };
        let r = self.sub(choose(first, "Player", None)?)?;
        let second = r.get("SubAbility")?;
        let mut put = vec![
            ("DB", "PutCounter"),
            ("Defined", "ChosenPlayer"),
            ("Choices", "Creature.ControlledBy ChosenPlayer"),
            ("Chooser", "ChosenPlayer"),
            ("Placer", "ChosenPlayer"),
            ("CounterType", "P1P1"),
            ("CounterNum", "2"),
            ("SubAbility", second),
        ];
        if let Some(t) = r.get("ChoiceTitle") {
            put.push(("ChoiceTitle", t));
        }
        require_fields(r, &put)?;
        let draw = choose(self.sub(second)?, "Player.!IsRemembered", None)?;
        let r = self.sub(draw)?;
        let third = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "Draw"),
                ("Defined", "ChosenPlayer"),
                ("SubAbility", third),
            ],
        )?;
        let r = self.sub(third)?;
        let test = r.get("ConditionCheckSVar")?;
        if self.svar(test)? != "PlayerCountPlayers$Amount" {
            return None;
        }
        let make = self.sub(choose(r, "Player.!IsRemembered", Some(test))?)?;
        let token = make.get("TokenScript")?;
        let cleanup = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("ConditionCheckSVar", test),
                ("ConditionSVarCompare", "GE3"),
                ("TokenAmount", "2"),
                ("TokenOwner", "ChosenPlayer"),
                ("TokenScript", token),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DistributeBenefits {
                token: token.into(),
            },
        })
    }

    /// D-1415. Each player chooses, but "opponent" stays relative
    /// to the resolving ability. Exile the selection in one batch.
    pub(super) fn each_choose_exile(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let choose = first.get("RepeatSubAbility")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (root, "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("StartingWith", "You"),
                ("RepeatSubAbility", choose),
                ("SubAbility", next),
            ],
        )?;
        let pick = self.sub(choose)?;
        let choices = pick.get("Choices")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("MinAmount", "0"),
            ("Amount", "1"),
            ("Defined", "Remembered"),
            ("Choices", choices),
            ("RememberChosen", "True"),
        ];
        if let Some(title) = pick.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(pick, &fields)?;
        let min_mana_value = choices
            .strip_prefix("Permanent.cmcGE")?
            .strip_suffix("+OppCtrl")?
            .parse()
            .ok()?;
        let move_group = self.sub(next)?;
        let clear = move_group.get("SubAbility")?;
        require_fields(
            move_group,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("Defined", "Remembered"),
                ("SubAbility", clear),
            ],
        )?;
        let last = self.sub(clear)?;
        let mut fields = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
        if last.get("ClearChosenCard").is_some() {
            fields.push(("ClearChosenCard", "True"));
        }
        require_fields(last, &fields)?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::EachMayChoose(card_model::PermanentChoice::ExileOpposing {
                min_mana_value,
            }),
        })
    }

    /// CR 608.2c,g. Validate the full choose, pay and accumulate
    /// chain. The following action uses this resolution's total.
    pub(super) fn join_forces(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let choose = first.get("RepeatSubAbility")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (root, "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("StartingWith", "You"),
                ("RepeatSubAbility", choose),
                ("SubAbility", next),
            ],
        )?;
        let choice = self.sub(choose)?;
        let store = choice.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseNumber"),
            ("Defined", "Player.IsRemembered"),
            ("ChooseAnyNumber", "True"),
            ("SubAbility", store),
        ];
        if let Some(title) = choice.get("ListTitle") {
            fields.push(("ListTitle", title));
        }
        require_fields(choice, &fields)?;
        let add = self.sub(store)?;
        let total = add.get("SVar")?;
        let amount = add.get("UnlessCost")?;
        require_fields(
            add,
            &[
                ("DB", "StoreSVar"),
                ("SVar", total),
                ("Type", "CountSVar"),
                ("Expression", &format!("{total}/Plus.{amount}")),
                ("UnlessCost", amount),
                ("UnlessPayer", "Player.IsRemembered"),
                ("UnlessSwitched", "True"),
            ],
        )?;
        if self.svar(total)? != "Number$0" || self.svar(amount)? != "Count$ChosenNumber" {
            return None;
        }
        let then = self.sub(next)?;
        let mut fields = Vec::new();
        if let Some(reset) = then.get("SubAbility") {
            fields.push(("SubAbility", reset));
            require_fields(
                self.sub(reset)?,
                &[
                    ("DB", "StoreSVar"),
                    ("Type", "Number"),
                    ("SVar", total),
                    ("Expression", "0"),
                ],
            )?;
        }
        let power = format!("+{total}");
        let action = match then.get("DB")? {
            "ChangeZone" => {
                fields.extend([
                    ("DB", "ChangeZone"),
                    ("DefinedPlayer", "Player"),
                    ("ChangeType", "Land.Basic"),
                    ("ChangeNum", total),
                    ("Origin", "Library"),
                    ("Destination", "Battlefield"),
                    ("Tapped", "True"),
                ]);
                Effect::ChooseCards {
                    who: PlayerRef::Each,
                    from: CardZone::Library,
                    cards: vec![Selector {
                        types: vec![CardType::Land],
                        supertypes: vec![Supertype::Basic],
                        ..Selector::default()
                    }],
                    count: Amount::X,
                    must: false,
                    to: CardDest::Battlefield { tapped: true },
                    reveal: false,
                    shuffle: true,
                    optional: false,
                    share_land_type: false,
                    selection: None,
                    by: card_model::Picker::Owner,
                    shown: card_model::HandShown::No,
                    from_all: false,
                    gain_control: false,
                    search_also: Vec::new(),
                }
            }
            "Draw" => {
                fields.extend([("DB", "Draw"), ("Defined", "Player"), ("NumCards", total)]);
                Effect::Draw {
                    who: PlayerRef::Each,
                    amount: Amount::X,
                }
            }
            "Mill" => {
                fields.extend([("DB", "Mill"), ("Defined", "Player"), ("NumCards", total)]);
                Effect::Mill {
                    who: PlayerRef::Each,
                    amount: Amount::X,
                }
            }
            "Token" => {
                let token = then.get("TokenScript")?;
                fields.extend([
                    ("DB", "Token"),
                    ("TokenOwner", "Player"),
                    ("TokenAmount", total),
                    ("TokenScript", token),
                ]);
                self.ordinary_token(token);
                Effect::CreateToken {
                    who: PlayerRef::Each,
                    count: Amount::X,
                    token: token.to_string(),
                }
            }
            "Pump" if root == "DB" && self.permanent() => {
                fields.extend([
                    ("DB", "Pump"),
                    ("Defined", "Self"),
                    ("NumAtt", power.as_str()),
                ]);
                let signed = |amount| {
                    Box::new(card_model::Signed {
                        negative: false,
                        amount,
                    })
                };
                Effect::Apply {
                    what: ObjRef::This,
                    until_end_of_turn: true,
                    effects: vec![ContinuousEffect::ModifyPTBy {
                        power: signed(Amount::X),
                        toughness: signed(Amount::Fixed(0)),
                    }],
                }
            }
            _ => return None,
        };
        require_fields(then, &fields)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![Effect::JoinForces, action]),
        })
    }

    /// D-1820. Keep the direction, not a fixed list of opponents.
    /// The nearest living opponent can change before an attack.
    pub(super) fn nearest_defender(&mut self, first: &'a Record) -> Option<Mode> {
        let sub = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChooseDirection"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("SubAbility", sub),
            ],
        )?;
        let effect = self.sub(sub)?;
        let name = effect.get("StaticAbilities")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("Duration", "UntilYourNextTurn"),
                ("StaticAbilities", name),
            ],
        )?;
        require_fields(
            self.sub(name)?,
            &[
                ("Mode", "CantAttack"),
                ("DefenderNotNearestToYouInChosenDirection", "True"),
            ],
        )?;
        let options = [false, true]
            .into_iter()
            .map(|right| {
                let abilities = self.give(vec![AbilityDef::CombatRule {
                    affected: Affected::All(Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    }),
                    rule: CombatRule::NearestDefender { right },
                }]);
                Effect::Lasting {
                    abilities,
                    about: None,
                    until_end_of_turn: false,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: true,
                    until_your_next_end_step: false,
                }
            })
            .collect();
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseOne {
                who: PlayerRef::You,
                options,
            },
        })
    }

    /// D-1331. A single common direction, chosen on resolution.
    pub(super) fn take_from_neighbor(&mut self, first: &'a Record) -> Option<Mode> {
        let sub = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChooseDirection"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("Ultimate", "True"),
                ("SubAbility", sub),
            ],
        )?;
        require_fields(
            self.sub(sub)?,
            &[
                ("DB", "GainControlVariant"),
                ("AllValid", "Permanent.nonLand+Other"),
                ("ChangeController", "NextPlayerInChosenDirection"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::TakeFromNeighbor,
        })
    }

    /// D-1317. Keep each chosen color tied to the player who chose it.
    pub(super) fn exile_except_chosen_colors(&mut self, first: &'a Record) -> Option<Mode> {
        let choose = first.get("RepeatSubAbility")?;
        let exile = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", choose),
                ("SubAbility", exile),
            ],
        )?;
        let choice = self.sub(choose)?;
        let filter = choice.get("SubAbility")?;
        require_fields(
            choice,
            &[
                ("DB", "ChooseColor"),
                ("Defined", "Remembered"),
                ("SubAbility", filter),
            ],
        )?;
        require_fields(
            self.sub(filter)?,
            &[
                ("DB", "Pump"),
                (
                    "RememberObjects",
                    "Valid Permanent.RememberedPlayerCtrl+MonoColor+ChosenColor",
                ),
            ],
        )?;
        let remove = self.sub(exile)?;
        let cleanup = remove.get("SubAbility")?;
        require_fields(
            remove,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ChangeType", "Card.nonColorless+!IsRemembered"),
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
            effect: Effect::ExileExceptChosenColors,
        })
    }

    /// D-1664. Each player chooses once. Then one batch moves all
    /// choices and a separate condition guards one damage map.
    pub(super) fn exile_greatest_power(&mut self, first: &'a Record) -> Option<Mode> {
        let choose = first.get("RepeatSubAbility")?;
        let exile = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player.Opponent"),
                ("RepeatSubAbility", choose),
                ("SubAbility", exile),
            ],
        )?;
        let choose = self.sub(choose)?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "Player.IsRemembered"),
                ("Choices", "Creature.greatestPowerControlledByRemembered"),
                ("ChoiceTitle", choose.get("ChoiceTitle")?),
                ("Mandatory", "True"),
                ("RememberChosen", "True"),
            ],
        )?;
        let exile = self.sub(exile)?;
        let each = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsRemembered"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("SubAbility", each),
            ],
        )?;
        let each = self.sub(each)?;
        let hit = each.get("RepeatSubAbility")?;
        let clear = each.get("SubAbility")?;
        let filter = each.get("ConditionPresent")?;
        let comparison = each.get("ConditionCompare")?;
        require_fields(
            each,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player.Opponent"),
                ("DamageMap", "True"),
                ("RepeatSubAbility", hit),
                ("ConditionZone", "Graveyard"),
                ("ConditionPresent", filter),
                ("ConditionCompare", comparison),
                ("SubAbility", clear),
            ],
        )?;
        let hit = self.sub(hit)?;
        let power = hit.get("NumDmg")?;
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Player.IsRemembered"),
                ("NumDmg", power),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(power)? != "RememberedLKI$Valid Card.RememberedPlayerCtrl$CardPower"
            || !filter.split(',').all(|s| {
                s.trim()
                    .strip_suffix(".YouOwn")
                    .is_some_and(|name| name == "Card" || card_type(name).is_some())
            })
        {
            return None;
        }
        let (cmp, n) = self.compare(comparison)?;
        let cards = self.card_alts(filter, true)?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::OpponentsExileStrongest)),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::CardsIn {
                            zone: CardZone::Graveyard,
                            cards,
                        },
                        cmp,
                        n,
                    },
                    then: Box::new(Effect::DamageByExiledPower),
                },
            ]),
        })
    }

    /// D-759. Every branch of the choice must contribute to
    /// the same per-player maximum. The sacrifice itself is a
    /// single batch after every choice.
    pub(super) fn greatest_sacrifice(&mut self, first: &'a Record) -> Option<Mode> {
        let each = Rd::new(first, "RepeatEach");
        let choose = Rd::new(self.sub(each.get("RepeatSubAbility")?)?, "ChooseCard");
        let all = Rd::new(self.sub(each.get("SubAbility")?)?, "SacrificeAll");
        if choose.rec.head() != Some(("DB", "ChooseCard"))
            || all.rec.head() != Some(("DB", "SacrificeAll"))
        {
            return None;
        }
        choose.get("ChoiceTitle");
        if choose.get("Defined") != Some("Player.IsRemembered")
            || choose.get("Mandatory") != Some("True")
            || choose.get("Reveal") != Some("True")
        {
            return None;
        }
        // D-1682. The imprint is the selection, the remembered
        // cards are only the creatures actually sacrificed.
        if choose.rec.get("ImprintChosen").is_some() {
            if first.head() != Some(("DB", "RepeatEach"))
                || each.get("RepeatPlayers") != Some("Player.Opponent")
                || choose.get("ImprintChosen") != Some("True")
                || choose.get("Choices") != Some("Creature.greatestPowerControlledByRemembered")
                || all.get("ValidCards") != Some("Card.IsImprinted")
                || all.get("RememberSacrificed") != Some("True")
            {
                return None;
            }
            let gain = self.sub(all.get("SubAbility")?)?;
            let amount = gain.get("LifeAmount")?;
            let cleanup = gain.get("SubAbility")?;
            require_fields(
                gain,
                &[
                    ("DB", "GainLife"),
                    ("Defined", "You"),
                    ("LifeAmount", amount),
                    ("SubAbility", cleanup),
                ],
            )?;
            if self.svar(amount)? != "RememberedLKI$GreatestCardPower" {
                return None;
            }
            require_fields(
                self.sub(cleanup)?,
                &[
                    ("DB", "Cleanup"),
                    ("ClearRemembered", "True"),
                    ("ClearImprinted", "True"),
                    ("ClearChosenCard", "True"),
                ],
            )?;
            for reader in [each, choose, all] {
                reader.finish(&mut self.blockers);
            }
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::OpponentsSacrificeStrongest)),
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::GreatestPowerSacrificed,
                    },
                ]),
            });
        }
        if choose.get("RememberChosen") != Some("True")
            || all.get("ValidCards") != Some("Card.IsRemembered")
        {
            return None;
        }
        let after = self.sub(all.get("SubAbility")?)?;
        // D-1032. The loss concerns the entire legal target set, including
        // opponents who did not (or could not) sacrifice a creature.
        if let Some(targeted) = each.get("RepeatTargeted") {
            if targeted != "TargetedPlayer"
                || each.get("ValidTgts") != Some("Opponent")
                || each.get("TargetMin") != Some("0")
                || self.svar(each.get("TargetMax")?)? != "PlayerCountOpponents$Amount"
                || choose.get("Choices") != Some("Creature.greatestPowerControlledByRemembered")
            {
                return None;
            }
            let amount = after.get("LifeAmount")?;
            let clear = after.get("SubAbility")?;
            require_fields(
                after,
                &[
                    ("DB", "LoseLife"),
                    ("Defined", "TargetedPlayer"),
                    ("LifeAmount", amount),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            for reader in [each, choose, all] {
                reader.finish(&mut self.blockers);
            }
            let mut chain = Chain::default();
            self.target_slots_of("Opponent", 0, 1, &mut chain, false, false)?;
            chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
            return Some(Mode {
                targets: chain.targets,
                groups: chain.groups,
                effect: Effect::Seq(vec![
                    Effect::TargetedSacrificeStrongest,
                    Effect::LoseLife {
                        who: PlayerRef::TargetedPlayers,
                        amount: Amount::Fixed(amount.parse().ok()?),
                    },
                ]),
            });
        }
        let lost_life_only = each.rec.get("RepeatPlayers") == Some("Opponent.LostLifeThisTurn");
        if first.head() == Some(("AB", "RepeatEach")) {
            each.get("Cost")?;
            if !matches!(
                (each.get("Planeswalker"), each.get("RepeatPlayers")),
                (Some("True"), Some("Opponent")) | (None, Some("Opponent.LostLifeThisTurn"))
            ) || choose.get("Choices") != Some("Creature.greatestPowerControlledByRemembered")
            {
                return None;
            }
            require_fields(
                after,
                &[
                    ("DB", "Cleanup"),
                    ("ClearRemembered", "True"),
                    ("ClearChosenCard", "True"),
                ],
            )?;
        } else {
            if each.get("RepeatPlayers") != Some("Player.Opponent") {
                return None;
            }
            let mut fields = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
            if after.get("ClearChosenCard").is_some() {
                fields.push(("ClearChosenCard", "True"));
            }
            require_fields(after, &fields)?;
        }
        if choose.get("Choices") == Some("Creature.greatestPowerControlledByRemembered") {
            for reader in [each, choose, all] {
                reader.finish(&mut self.blockers);
            }
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: if lost_life_only {
                    Effect::OpponentsWhoLostLifeSacrificeStrongest
                } else {
                    Effect::OpponentsSacrificeStrongest
                },
            });
        }
        let effect =
            self.greatest_mana_sacrifice(choose.get("Choices")?, PlayerRef::EachOpponent)?;
        for reader in [each, choose, all] {
            reader.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-759, D-2488. The same player must control every branch of
    /// the mana-value comparison and the final sacrifice choices.
    pub(super) fn greatest_mana_sacrifice(
        &mut self,
        valid: &str,
        who: PlayerRef,
    ) -> Option<Effect> {
        let mut cards = Vec::new();
        let mut eligible = Vec::new();
        for branch in valid.split(',') {
            let (name, filter) = match who {
                PlayerRef::EachOpponent => {
                    let filter = branch.strip_suffix("+cmcEQX")?;
                    (
                        filter.strip_suffix(".RememberedPlayerCtrl")?,
                        filter.to_owned(),
                    )
                }
                PlayerRef::Target(0) => {
                    let name = branch.strip_suffix(".cmcEQX")?;
                    (name, format!("{name}.TargetedPlayerCtrl"))
                }
                _ => return None,
            };
            let kind = card_type(name)?;
            if !matches!(
                kind,
                CardType::Creature
                    | CardType::Planeswalker
                    | CardType::Artifact
                    | CardType::Land
                    | CardType::Enchantment
            ) || eligible.contains(&filter)
            {
                return None;
            }
            eligible.push(filter);
            cards.push(Selector {
                types: vec![kind],
                ..Selector::default()
            });
        }
        if self.svar("X")? != format!("Count$Valid {}$GreatestCardManaCost", eligible.join(",")) {
            return None;
        }
        Some(Effect::SacrificeChoice {
            who,
            cards,
            amount: Some(Amount::Fixed(1)),
            up_to: false,
            greatest_mana_value: true,
        })
    }

    /// D-1595. One choice per opponent. All chosen creatures
    /// return together after the last choice.
    pub(super) fn greatest_mana_return(&mut self, first: &'a Record) -> Option<Mode> {
        let chosen = self.sub(first.get("RepeatSubAbility")?)?;
        let move_key = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player.Opponent"),
                ("RepeatSubAbility", first.get("RepeatSubAbility")?),
                ("SubAbility", move_key),
            ],
        )?;
        let pick = Rd::new(chosen, "greatest mana value choice");
        pick.get("ChoiceTitle");
        if chosen.head() != Some(("DB", "ChooseCard"))
            || pick.get("Defined") != Some("Remembered")
            || pick.get("Choices") != Some("Creature.greatestCMC_CreatureControlledByRemembered")
            || pick.get("Mandatory") != Some("True")
            || pick.get("RememberChosen") != Some("True")
        {
            return None;
        }
        pick.finish(&mut self.blockers);
        let mv = self.sub(move_key)?;
        let clear = mv.get("SubAbility")?;
        require_fields(
            mv,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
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
            effect: Effect::ReturnOpponentsGreatestManaCreatures,
        })
    }

    /// CR 608.2e. This closed chain has two scopes of memory. The
    /// first sacrifice supplies the eligible types for every opponent.
    /// Each opponent's own choice determines their later consequence.
    pub(super) fn matching_sacrifices(&mut self, first: &'a Record) -> Option<Mode> {
        let own = Rd::new(first, "Sacrifice");
        let each = Rd::new(self.sub(own.get("SubAbility")?)?, "RepeatEach");
        let other = Rd::new(self.sub(each.get("RepeatSubAbility")?)?, "Sacrifice");
        let lose = Rd::new(self.sub(other.get("SubAbility")?)?, "LoseLife");
        let draw = Rd::new(self.sub(lose.get("SubAbility")?)?, "Draw");
        let clear = Rd::new(self.sub(each.get("SubAbility")?)?, "Cleanup");
        let declined = lose.get("ConditionCheckSVar")?;
        if !self.memory
            || self.delayed_noted.is_some()
            || own.get("Optional") != Some("True")
            || own.get("Amount").unwrap_or("1") != "1"
            || own.get("RememberSacrificed") != Some("True")
            || each.rec.head() != Some(("DB", "RepeatEach"))
            || each.get("ConditionDefined") != Some("Remembered")
            || each.get("ConditionPresent") != Some("Card")
            || !matches!(
                each.get("RepeatPlayers"),
                Some("Player.Opponent" | "Opponent")
            )
            || other.rec.head() != Some(("DB", "Sacrifice"))
            || other.get("Defined") != Some("Player.IsRemembered")
            || other.get("SacValid") != Some("Permanent.sharesCardTypeWith RememberedCard")
            || other.get("Optional") != Some("True")
            || other.get("Amount").unwrap_or("1") != "1"
            || other.get("RememberSacrificed") != Some("True")
            || lose.rec.head() != Some(("DB", "LoseLife"))
            || lose.get("Defined") != Some("Player.IsRemembered")
            || lose.get("ConditionSVarCompare") != Some("EQ0")
            || draw.rec.head() != Some(("DB", "Draw"))
            || draw.get("Defined") != Some("You")
            || draw.get("ConditionCheckSVar") != Some(declined)
            || draw.get("ConditionSVarCompare") != Some("EQ0")
            || self.svar(declined)? != "Remembered$Valid Card.RememberedPlayerCtrl"
            || clear.rec.head() != Some(("DB", "Cleanup"))
            || clear.get("ClearRemembered") != Some("True")
        {
            return None;
        }
        let effect = Effect::MatchingSacrifices {
            types: own
                .get("SacValid")?
                .split(',')
                .map(|t| card_type(t.trim()))
                .collect::<Option<_>>()?,
            life_loss: lose.get("LifeAmount")?.parse().ok()?,
            draw: draw.get("NumCards")?.parse().ok()?,
        };
        for reader in [own, each, other, lose, draw, clear] {
            reader.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-2480. A choice applies to only its own instruction, so
    /// the controller chooses a second time after the draws.
    pub(super) fn shared_draw_and_untap(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::OpponentAction;
        let draw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", "Player.Opponent"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let number = draw.get("NumCards")?;
        let second = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", ".Chosen,You"),
                ("NumCards", number),
                ("SubAbility", second),
            ],
        )?;
        let count = positive_keyword_number(number)?;
        let second = self.sub(second)?;
        let untap = second.get("SubAbility")?;
        require_fields(
            second,
            &[
                ("DB", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", "Player.Opponent"),
                ("SubAbility", untap),
            ],
        )?;
        require_fields(
            self.sub(untap)?,
            &[
                ("DB", "UntapAll"),
                (
                    "ValidCards",
                    "Permanent.nonLand+YouCtrl,Permanent.nonLand+ChosenCtrl",
                ),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::ChooseOpponent(OpponentAction::ShareDraw(count)),
                Effect::ChooseOpponent(OpponentAction::ShareUntapNonlands),
            ]),
        })
    }

    /// D-374. Keep the choice and its consumer together. Nothing after
    /// this closed tail can observe a stale chosen player.
    pub(super) fn opponent_action(&mut self, rec: &'a Record) -> Option<Effect> {
        use card_model::OpponentAction;
        let choice = Rd::new(rec, "ChoosePlayer");
        choice.get("ChoiceTitle");
        if !matches!(choice.get("Defined"), None | Some("You"))
            || choice.get("Choices") != Some("Player.Opponent")
        {
            return None;
        }
        let effect = self.sub(choice.get("SubAbility")?)?;
        // D-1783. The random flag belongs to ChoosePlayer, not to
        // DealDamage. The ability controller chooses the recipient.
        if rec.get("Random") == Some("True") {
            choice.get("Random");
            choice.finish(&mut self.blockers);
            let n = effect.get("NumDmg")?;
            let clear = effect.get("SubAbility")?;
            require_fields(
                effect,
                &[
                    ("DB", "DealDamage"),
                    ("PlayerChoices", "ChosenPlayer"),
                    ("CardChoices", "Planeswalker.ControlledBy ChosenPlayer"),
                    ("NumDmg", n),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")],
            )?;
            let amount = if let Ok(value) = n.parse() {
                Amount::Fixed(value)
            } else {
                let Amount::TriggeringSpellManaValue = self.expr(n)? else {
                    return None;
                };
                Amount::TriggeringSpellManaValue
            };
            return Some(Effect::DamageRandomOpponentOrWalker(amount));
        }
        choice.finish(&mut self.blockers);
        let rd = Rd::new(effect, "chosen opponent");
        let action = match effect.head()? {
            ("DB", "Sacrifice")
                if rd.get("Defined") == Some("ChosenPlayer")
                    && rd.get("SacValid") == Some("Creature") =>
            {
                OpponentAction::SacrificeCreature
            }
            ("DB", "Draw")
                if rd.get("Defined") == Some("You")
                    && rd.get("ConditionSVarCompare") == Some("GE1")
                    && rd.get("ConditionCheckSVar") == rd.get("NumCards") =>
            {
                let yours = self
                    .svar(rd.get("NumCards")?)?
                    .strip_prefix("Count$ValidHand Card.ChosenCtrl/Minus.")?;
                if !matches!(
                    self.svar(yours)?,
                    "Count$ValidHand Card.YouOwn" | "Count$CardsInYourHand"
                ) {
                    return None;
                }
                OpponentAction::DrawHandDifference
            }
            ("DB", "GainControl")
                if rd.get("Defined") == Some("Self")
                    && matches!(
                        rd.get("NewController"),
                        Some("ChosenPlayer" | "Player.Chosen")
                    ) =>
            {
                OpponentAction::GainControl
            }
            ("DB", "ChangeZone")
                if rd.get("Hidden") == Some("True")
                    && rd.get("Mandatory") == Some("True")
                    && rd.get("ChangeType") == Some("Card.ChosenCtrl")
                    && rd.get("DefinedPlayer") == Some("ChosenPlayer")
                    && rd.get("Chooser") == Some("ChosenPlayer")
                    && rd.get("ChangeNum") == Some("1")
                    && rd.get("Origin") == Some("Graveyard")
                    && rd.get("Destination") == Some("Hand") =>
            {
                OpponentAction::ReturnCard
            }
            _ => return None,
        };
        if let Some(cleanup) = rd.get("SubAbility") {
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")],
            )?;
        }
        rd.finish(&mut self.blockers);
        Some(Effect::ChooseOpponent(action))
    }

    /// D-741. The spell controller chooses in every graveyard.
    /// All choices precede the common move. The new type applies to
    /// the creatures controlled after that move, including earlier ones.
    pub(super) fn graveyard_choices(&mut self, first: &'a Record) -> Option<Mode> {
        let each = first.get("SubAbility")?;
        let number = first.get("NumCards")?;
        let n = number.parse::<u32>().ok().filter(|n| *n > 0)?;
        require_fields(
            first,
            &[
                ("SP", "Mill"),
                ("NumCards", number),
                ("Defined", "Player"),
                ("SubAbility", each),
            ],
        )?;
        let each = self.sub(each)?;
        let pick = each.get("RepeatSubAbility")?;
        let next = each.get("SubAbility")?;
        require_fields(
            each,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", pick),
                ("SubAbility", next),
            ],
        )?;
        let choose = self.sub(pick)?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Defined", "You"),
            ("ChoiceZone", "Graveyard"),
            (
                "Choices",
                "Creature.RememberedPlayerCtrl,Planeswalker.RememberedPlayerCtrl",
            ),
            ("Mandatory", "True"),
            ("Amount", "1"),
            ("ImprintChosen", "True"),
        ];
        if let Some(prompt) = choose.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", prompt));
        }
        require_fields(choose, &fields)?;
        let put = self.sub(next)?;
        let animate = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Imprinted"),
                ("GainControl", "True"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("SubAbility", animate),
            ],
        )?;
        let animate = self.sub(animate)?;
        let clear = animate.get("SubAbility")?;
        let kind = animate.get("Types")?;
        if !card_model::is_creature_type(kind) {
            return None;
        }
        require_fields(
            animate,
            &[
                ("DB", "AnimateAll"),
                ("ValidCards", "Creature.YouCtrl"),
                ("Types", kind),
                ("Duration", "Permanent"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearChosenCard", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        let choose = Effect::ChooseCards {
            who: PlayerRef::Each,
            from: CardZone::Graveyard,
            cards: vec![Selector {
                types: vec![CardType::Creature, CardType::Planeswalker],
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
            by: Picker::Player(PlayerRef::You),
            shown: card_model::HandShown::No,
            from_all: false,
            gain_control: true,
            search_also: Vec::new(),
        };
        let animate = Effect::ApplyAll {
            affected: Selector {
                controller: Who::You,
                types: vec![CardType::Creature],
                ..Selector::default()
            },
            effects: vec![ContinuousEffect::AddTypes {
                card_types: Vec::new(),
                subtypes: vec![kind.into()],
                land_types: Vec::new(),
            }],
            until_end_of_turn: false,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![Effect::MillEach(n), choose, animate]),
        })
    }

    /// CR 608.2c. The resolving ability's controller chooses for all
    /// players. Only creatures are sacrificed after every choice.
    pub(super) fn keep_creatures(&mut self, rec: &'a Record) -> Option<Body> {
        let choose = rec.get("RepeatSubAbility")?;
        let rest = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "RepeatEach"),
                ("Planeswalker", "True"),
                ("Cost", rec.get("Cost")?),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", choose),
                ("SubAbility", rest),
            ],
        )?;
        let choice = self.sub(choose)?;
        require_fields(
            choice,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "You"),
                ("Choices", "Creature"),
                ("ControlledByPlayer", "Remembered"),
                ("ChoiceTitle", choice.get("ChoiceTitle")?),
                ("Mandatory", "True"),
                ("Reveal", "True"),
                ("ImprintChosen", "True"),
            ],
        )?;
        let sac = self.sub(rest)?;
        let cleanup = sac.get("SubAbility")?;
        require_fields(
            sac,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", "Creature.!IsImprinted"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearChosenCard", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::KeepByType(card_model::KeepByType::one_creature_each(false)),
        }))
    }

    /// D-1873. Each chosen creature identifies one controller's
    /// group. The imprinted sacrifice pool is built before any move.
    pub(super) fn keep_shared_creatures(&mut self, rec: &'a Record) -> Option<Body> {
        let pick = rec.get("RepeatSubAbility")?;
        let each = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", pick),
                ("SubAbility", each),
            ],
        )?;
        require_fields(
            self.sub(pick)?,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "You"),
                ("Choices", "Creature"),
                ("ControlledByPlayer", "Remembered"),
                ("RememberChosen", "True"),
                ("Mandatory", "True"),
                ("Reveal", "True"),
            ],
        )?;
        let each = self.sub(each)?;
        let mark = each.get("RepeatSubAbility")?;
        let sacrifice = each.get("SubAbility")?;
        require_fields(
            each,
            &[
                ("DB", "RepeatEach"),
                ("DefinedCards", "Remembered"),
                ("ClearRemembered", "True"),
                ("RepeatSubAbility", mark),
                ("SubAbility", sacrifice),
            ],
        )?;
        require_fields(
            self.sub(mark)?,
            &[
                ("DB", "Pump"),
                (
                    "ImprintCards",
                    "Valid Creature.!IsRemembered+ControlledBy RememberedController+!sharesCreatureTypeWith Remembered",
                ),
            ],
        )?;
        let sacrifice = self.sub(sacrifice)?;
        let clear = sacrifice.get("SubAbility")?;
        require_fields(
            sacrifice,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", "Creature.IsImprinted"),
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
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::KeepByType(card_model::KeepByType::one_creature_each(true)),
        }))
    }

    /// D-703. Distinguish choosing for everyone from each
    /// player choosing, and the scope of each sacrifice.
    pub(super) fn keep_by_type(&mut self, rec: &'a Record, root: &str) -> Option<Body> {
        let mut sub = rec.get("SubAbility")?;
        let choose_for_all = rec.head() == Some(("SP", "RepeatEach"));
        let mut paid = None;
        let choice = if choose_for_all {
            let name = rec.get("RepeatSubAbility")?;
            let mut fields = vec![
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", name),
                ("SubAbility", sub),
            ];
            if let Some(colors) = rec.get("ConditionManaSpent") {
                if root != "SP" || !self.in_spell || self.in_trigger || self.permanent() {
                    return None;
                }
                fields.push(("ConditionManaSpent", colors));
                paid = Some(colors);
            }
            require_fields(rec, &fields)?;
            self.sub(name)?
        } else {
            rec
        };
        let each = choice.get("ChooseEach")?;
        let kinds = each
            .split(" & ")
            .map(card_type)
            .collect::<Option<Vec<_>>>()?;
        let choices = choice.get("Choices")?;
        let players = choice.get("Defined")?;
        let nonland_choices = match choices {
            "Permanent" => false,
            "Permanent.nonLand" => true,
            _ => return None,
        };
        let opponents_only = match (choose_for_all, players) {
            (false, "Opponent") => true,
            (false, "Player") | (true, "You") => false,
            _ => return None,
        };
        let mut fields = vec![
            (if choose_for_all { "DB" } else { root }, "ChooseCard"),
            ("Defined", players),
            ("Choices", choices),
            ("ChooseEach", each),
            (
                "ControlledByPlayer",
                if choose_for_all {
                    "Remembered"
                } else {
                    "Chooser"
                },
            ),
            ("Mandatory", "True"),
            ("Reveal", "True"),
        ];
        if root == "AB" {
            fields.push(("Cost", choice.get("Cost")?));
            if choice.get("Planeswalker").is_some() {
                fields.push(("Planeswalker", "True"));
            }
            if choice.get("Ultimate").is_some() {
                fields.push(("Ultimate", "True"));
            }
        }
        if choose_for_all {
            fields.push(("RememberChosen", "True"));
        } else {
            fields.push(("SubAbility", sub));
        }
        require_fields(choice, &fields)?;
        // CR 601.2h, 608.2c. Both branches must choose from the same
        // nonlands and feed the same simultaneous sacrifice.
        if let Some(colors) = paid {
            if !nonland_choices {
                return None;
            }
            let individual = self.sub(sub)?;
            sub = individual.get("SubAbility")?;
            require_fields(
                individual,
                &[
                    ("DB", "ChooseCard"),
                    ("ConditionManaNotSpent", colors),
                    ("Defined", "Player"),
                    ("Choices", choices),
                    ("ChooseEach", each),
                    ("ControlledByPlayer", "Chooser"),
                    ("Mandatory", "True"),
                    ("Reveal", "True"),
                    ("RememberChosen", "True"),
                    ("SubAbility", sub),
                ],
            )?;
        }
        let sac = self.sub(sub)?;
        let valid = sac.get("ValidCards")?;
        let spare_lands = match (choose_for_all, opponents_only, nonland_choices, valid) {
            (true, false, true, "Permanent.nonLand+!IsRemembered") if paid.is_some() => true,
            (true, false, false, "Permanent.nonLand+!IsRemembered")
            | (false, true, true, "Permanent.nonLand+OppCtrl+nonChosenCard")
            | (false, false, true, "Permanent.nonLand+nonChosenCard") => true,
            (false, true, false, "Permanent.nonChosenCard+OppCtrl")
            | (false, false, false, "Permanent.nonChosenCard") => false,
            _ => return None,
        };
        let mut fields = vec![("DB", "SacrificeAll"), ("ValidCards", valid)];
        if let Some(clear) = sac.get("SubAbility") {
            fields.push(("SubAbility", clear));
            let key = if choose_for_all {
                "ClearRemembered"
            } else {
                "ClearChosenCard"
            };
            require_fields(self.sub(clear)?, &[("DB", "Cleanup"), (key, "True")])?;
        } else if choose_for_all {
            return None;
        }
        require_fields(sac, &fields)?;
        let spec = card_model::KeepByType {
            kinds,
            opponents_only,
            choose_for_all,
            nonland_choices,
            spare_lands,
            sacrifice_only: None,
            spare_shared_creatures: false,
        };
        let effect = if let Some(colors) = paid {
            Effect::IfElse {
                test: self.payment_test(Some(colors), None)?,
                then: Box::new(Effect::KeepByType(spec.clone())),
                otherwise: Box::new(Effect::KeepByType(card_model::KeepByType {
                    choose_for_all: false,
                    ..spec
                })),
            }
        } else {
            Effect::KeepByType(spec)
        };
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }))
    }

    /// D-704. Preserve both the counter placer and the object
    /// identity of each separate attack restriction.
    pub(super) fn vow_choice(&mut self, rec: &Record) -> Option<Body> {
        let each = rec.get("RepeatSubAbility")?;
        let sub = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", each),
                ("SubAbility", sub),
            ],
        )?;
        let put = self.sub(each)?;
        let rest = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Choices", "Creature.ControlledBy Player.IsRemembered"),
                ("ChoiceTitle", put.get("ChoiceTitle")?),
                ("Chooser", "Player.IsRemembered"),
                ("Placer", "Player.IsRemembered"),
                ("CounterType", "VOW"),
                ("CounterNum", "1"),
                ("RememberCards", "True"),
                ("SubAbility", rest),
            ],
        )?;
        require_fields(
            self.sub(rest)?,
            &[
                ("DB", "SacrificeAll"),
                (
                    "ValidCards",
                    "Creature.!IsRemembered+ControlledBy Player.IsRemembered",
                ),
            ],
        )?;
        let effect = self.sub(sub)?;
        let ability = effect.get("StaticAbilities")?;
        let cleanup = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", ability),
                ("ForgetOnMoved", "Battlefield"),
                ("ForgetCounter", "VOW"),
                ("Duration", "Permanent"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(ability)?,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Card.IsRemembered"),
                ("Target", "You,Planeswalker.YouCtrl"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let restriction = self.granted.len() as u16;
        self.granted.push(card_model::vow_restriction());
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::KeepCreatureWithVow { restriction },
        }))
    }

    /// D-1042, D-2121. Public selections made by each player.
    /// The chooser and the controller of the ability are distinct.
    pub(super) fn each_permanent_choice(&mut self, rec: &'a Record, root: &str) -> Option<Body> {
        use card_model::PermanentChoice;
        let next = rec.get("SubAbility")?;
        let choices = rec.get("Choices")?;
        let action = self.sub(next)?;
        let mut fields = vec![
            (root, "ChooseCard"),
            ("Defined", "Player"),
            ("Choices", choices),
            ("SubAbility", next),
        ];
        if let Some(title) = rec.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        let effect = match action.get("DB")? {
            "Destroy" | "DestroyAll" => {
                let mut types = Vec::new();
                for desc in choices.split(',') {
                    let ty = card_type(desc.strip_suffix(".YouDontCtrl")?)?;
                    if !card_model::KeepByType::PERMANENT_TYPES.contains(&ty) || types.contains(&ty)
                    {
                        return None;
                    }
                    types.push(ty);
                }
                if action.get("DB") == Some("DestroyAll") {
                    fields.extend([
                        ("StartingWith", "Opponent"),
                        ("Mandatory", "True"),
                        ("Reveal", "True"),
                    ]);
                    require_fields(
                        action,
                        &[("DB", "DestroyAll"), ("ValidCards", "Card.ChosenCard")],
                    )?;
                    Effect::EachMayChoose(PermanentChoice::MustDestroyOthers(types))
                } else {
                    fields.extend([("StartingWith", "You"), ("Optional", "True")]);
                    let clear = action.get("SubAbility")?;
                    require_fields(
                        action,
                        &[
                            ("DB", "Destroy"),
                            ("Defined", "ChosenCard"),
                            ("SubAbility", clear),
                        ],
                    )?;
                    require_fields(
                        self.sub(clear)?,
                        &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
                    )?;
                    Effect::EachMayChoose(PermanentChoice::DestroyOthers(types))
                }
            }
            "PutCounterAll" if choices == "Creature" => {
                fields.extend([
                    ("Amount", "1"),
                    ("MinAmount", "0"),
                    ("ControlledByPlayer", "Chooser"),
                ]);
                let counter = action.get("CounterType")?;
                let n = action.get("CounterNum")?;
                let follow = action.get("SubAbility")?;
                let mut placement = vec![
                    ("DB", "PutCounterAll"),
                    ("Placer", "Controller"),
                    ("ValidCards", "Creature.ChosenCard"),
                    ("CounterType", counter),
                    ("CounterNum", n),
                    ("SubAbility", follow),
                ];
                let kind = self.counter_kind(Some(counter))?;
                let count = n.parse().ok().filter(|&count| count > 0)?;
                let effect = self.sub(follow)?;
                if effect.get("DB")? == "Effect" {
                    // CR 118.12. This branch remembers players, not recipients.
                    require_fields(action, &placement)?;
                    let name = effect.get("StaticAbilities")?;
                    let clear = effect.get("SubAbility")?;
                    require_fields(
                        effect,
                        &[
                            ("DB", "Effect"),
                            ("RememberObjects", "ChosenCardController"),
                            ("StaticAbilities", name),
                            ("Duration", "UntilYourNextTurn"),
                            ("SubAbility", clear),
                        ],
                    )?;
                    require_fields(
                        self.sub(name)?,
                        &[
                            ("Mode", "CantAttack"),
                            ("ValidCard", "Creature.RememberedPlayerCtrl"),
                            ("Target", "You,Planeswalker.YouCtrl"),
                        ],
                    )?;
                    require_fields(
                        self.sub(clear)?,
                        &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
                    )?;
                    let rule = u16::try_from(self.granted.len()).ok()?;
                    self.granted.push(card_model::chosen_attack_restriction());
                    Effect::EachMayChoose(PermanentChoice::CountersWithAttackRestriction {
                        kind,
                        count,
                        rule,
                    })
                } else {
                    placement.push(("RememberPut", "True"));
                    require_fields(action, &placement)?;
                    let goad = effect;
                    let clear = goad.get("SubAbility")?;
                    require_fields(
                        goad,
                        &[
                            ("DB", "Goad"),
                            ("Defined", "Remembered"),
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
                    Effect::Seq(vec![
                        Effect::EachMayChoose(PermanentChoice::PutCounters { kind, count }),
                        Effect::Goad {
                            what: ObjRef::Noted,
                        },
                    ])
                }
            }
            _ => return None,
        };
        require_fields(rec, &fields)?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }))
    }

    /// D-705. One combined survivor pool, then one batch of
    /// removals. A following instruction uses the resulting game.
    pub(super) fn keep_some(
        &mut self,
        rec: &'a Record,
        root: &str,
        triggered: bool,
    ) -> Option<Body> {
        use card_model::{KeepSome, RemainingAction, SurvivorPool};
        let next = rec.get("SubAbility")?;
        let who = rec.get("Defined")?;
        // D-1031. WithTotalPower selects only the chooser's creatures.
        // Validate the matching scope of the subsequent sacrifice.
        if root == "SP"
            && let Some(limit) = rec.get("WithTotalPower")
        {
            require_fields(
                rec,
                &[
                    (root, "ChooseCard"),
                    ("Defined", "Player"),
                    ("WithTotalPower", limit),
                    ("Reveal", "True"),
                    ("SubAbility", next),
                ],
            )?;
            require_fields(
                self.sub(next)?,
                &[
                    ("DB", "SacrificeAll"),
                    ("ValidCards", "Creature.!ChosenCard"),
                ],
            )?;
            return Some(Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::KeepSome(KeepSome {
                    cards: SurvivorPool::CreaturesByPower,
                    count: limit.parse().ok()?,
                    each: true,
                    up_to: true,
                    rest: RemainingAction::Sacrifice,
                }),
            }));
        }
        let choices = rec.get("Choices")?;
        let mut fields = vec![
            (root, "ChooseCard"),
            ("Choices", choices),
            ("Defined", who),
            ("SubAbility", next),
        ];
        if root == "AB" {
            fields.push(("Cost", rec.get("Cost")?));
            if rec.get("SorcerySpeed").is_some() {
                fields.push(("SorcerySpeed", "True"));
            }
        }
        if let Some(title) = rec.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        if rec.get("Reveal").is_some() {
            fields.push(("Reveal", "True"));
        }
        let count = if let Some(n) = rec.get("Amount") {
            fields.push(("Amount", n));
            n.parse::<u8>().ok().filter(|&n| n > 0)?
        } else {
            1
        };
        let (each, up_to) = match who {
            "Player" => {
                fields.push(("ControlledByPlayer", "Chooser"));
                fields.push(("Mandatory", "True"));
                (true, false)
            }
            "TriggeredPlayer"
                if triggered && self.trig.is_player(who) && !self.trig.player_is_you =>
            {
                fields.extend([("ControlledByPlayer", "Chooser"), ("MinAmount", "0")]);
                (true, true)
            }
            // Forge's optional selection with no MinAmount can
            // suggest either all N or none. Check the printed range.
            "You" if self.oracle_says("choose up to") => (false, true),
            _ => return None,
        };
        require_fields(rec, &fields)?;
        let cards = match choices {
            "Creature" => SurvivorPool::Creatures,
            "Creature,Planeswalker" => SurvivorPool::CreaturesOrPlaneswalkers,
            "Land" => SurvivorPool::Lands,
            "Permanent.nonLand" => SurvivorPool::NonlandPermanents,
            _ => return None,
        };
        let remove = self.sub(next)?;
        let mut fields = Vec::new();
        let rest = match remove.get("DB")? {
            "SacrificeAll" if who == "TriggeredPlayer" => {
                fields.push(("Controller", who));
                RemainingAction::EventPlayerSacrifice
            }
            _ if who == "TriggeredPlayer" => return None,
            "SacrificeAll" if each => RemainingAction::Sacrifice,
            "DestroyAll" => RemainingAction::Destroy,
            "ChangeZoneAll" if each => {
                fields.extend([("Origin", "Battlefield"), ("Destination", "Hand")]);
                RemainingAction::ReturnToHand
            }
            _ => return None,
        };
        let key = if rest == RemainingAction::ReturnToHand {
            "ChangeType"
        } else {
            "ValidCards"
        };
        let valid = remove.get(key)?;
        let same_scope = valid
            .split(',')
            .map(|s| {
                s.strip_suffix(".nonChosenCard")
                    .or_else(|| s.strip_suffix(".!ChosenCard"))
                    .or_else(|| s.strip_suffix("+!ChosenCard"))
            })
            .eq(choices.split(',').map(Some));
        if !same_scope {
            return None;
        }
        fields.extend([("DB", remove.get("DB")?), (key, valid)]);
        let tail = remove.get("SubAbility");
        if let Some(next) = tail {
            fields.push(("SubAbility", next));
        }
        require_fields(remove, &fields)?;
        let mut effect = Effect::KeepSome(KeepSome {
            cards,
            count,
            each,
            up_to,
            rest,
        });
        if let Some(next) = tail {
            let last = self.sub(next)?;
            match last.get("DB")? {
                "Cleanup" => {
                    require_fields(last, &[("DB", "Cleanup"), ("ClearChosenCard", "True")])?
                }
                "DamageAll" | "Effect" | "Draw" if last.get("SubAbility").is_none() => {
                    let mode = self.mode(last, triggered, "DB", false)?;
                    if !mode.groups.is_empty() || !mode.targets.is_empty() {
                        return None;
                    }
                    effect = Effect::Seq(vec![effect, mode.effect]);
                }
                _ => return None,
            }
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }))
    }

    /// D-811. A choice labels a group. Its consequences appear
    /// only after all the opponents have replied.
    pub(super) fn opponents_choose(&mut self, rec: &'a Record, root: &str) -> Option<Body> {
        use card_model::OpponentChoices;
        // D-2138. A standalone payment round has its own fallback.
        if root == "DB" && rec.get("FallbackAbility").is_some() {
            return Some(Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::LossUnlessPayment {
                    who: PlayerRef::EachOpponent,
                    life: self.payment_round(rec)?,
                },
            }));
        }
        let labels = rec.get("Choices")?;
        let next = rec.get("SubAbility")?;
        let secret = rec.get("Secretly").is_some();
        let visibility = match (secret, rec.get("ShowChoice")) {
            (true, None) if root == "SP" => ("Secretly", "True"),
            (false, Some(show @ ("True" | "ExceptSelf"))) => ("ShowChoice", show),
            _ => return None,
        };
        require_fields(
            rec,
            &[
                (root, "GenericChoice"),
                ("Defined", "Opponent"),
                ("TempRemember", "Chooser"),
                ("Choices", labels),
                visibility,
                ("SubAbility", next),
            ],
        )?;
        let mut words: Vec<&str> = Vec::new();
        for name in labels.split(',') {
            let note = self.sub(name)?;
            let word = note.get("NoteCardsFor")?;
            if word.is_empty()
                || !word.bytes().all(|c| c.is_ascii_alphabetic())
                || note.get("SpellDescription") != Some(word)
                || words.iter().any(|old| word.eq_ignore_ascii_case(old))
            {
                return None;
            }
            require_fields(
                note,
                &[
                    ("DB", "Pump"),
                    ("Defined", "Remembered"),
                    ("NoteCards", "Self"),
                    ("NoteCardsFor", word),
                ],
            )?;
            words.push(word);
        }
        if !(2..=usize::from(u8::MAX)).contains(&words.len()) {
            return None;
        }
        let (choices, finish) = if secret {
            let [first, second] = words.as_slice() else {
                return None;
            };
            let (yes, no) = self.unanimous_test(next, first)?;
            let (other, mixed) = self.unanimous_test(no, second)?;
            let mut hits = [0; 3];
            let mut cleanup = None;
            let split = format!("Opponent.NotedFor{first}");
            for (slot, (link, who)) in hits.iter_mut().zip([
                (yes, "Opponent"),
                (other, "Opponent"),
                (mixed, split.as_str()),
            ]) {
                let damage = self.sub(link)?;
                let done = damage.get("SubAbility")?;
                let amount = damage.get("NumDmg")?;
                require_fields(
                    damage,
                    &[
                        ("DB", "DealDamage"),
                        ("Defined", who),
                        ("NumDmg", amount),
                        ("SubAbility", done),
                    ],
                )?;
                if cleanup.replace(done).is_some_and(|prev| prev != done) {
                    return None;
                }
                *slot = amount.parse::<u32>().ok().filter(|&n| n > 0)?;
            }
            (
                OpponentChoices::SecretDamage {
                    words: [(*first).into(), (*second).into()],
                    unanimous: [hits[0], hits[1]],
                    split: hits[2],
                },
                cleanup,
            )
        } else {
            let mut link = Some(next);
            let mut groups = Vec::new();
            for &word in &words {
                let repeat = self.sub(link?)?;
                let action = repeat.get("RepeatSubAbility")?;
                let players = format!("Player.NotedFor{word}");
                let mut fields = vec![
                    ("DB", "RepeatEach"),
                    ("RepeatPlayers", players.as_str()),
                    ("RepeatSubAbility", action),
                    ("ClearRememberedBeforeLoop", "True"),
                ];
                link = repeat.get("SubAbility");
                if let Some(then) = link {
                    fields.push(("SubAbility", then));
                }
                require_fields(repeat, &fields)?;
                groups.push((word.into(), self.group_reward(action)?));
            }
            (OpponentChoices::Public(groups), link)
        };
        if let Some(done) = finish {
            require_fields(
                self.sub(done)?,
                &[
                    ("DB", "Pump"),
                    ("Defined", "Player"),
                    ("ClearNotedCardsFor", &words.join(",")),
                ],
            )?;
        } else if root != "SP" {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::OpponentsChoose(choices),
        }))
    }

    fn unanimous_test(&mut self, link: &str, word: &str) -> Option<(&'a str, &'a str)> {
        let branch = self.sub(link)?;
        let yes = branch.get("TrueSubAbility")?;
        let no = branch.get("FalseSubAbility")?;
        require_fields(
            branch,
            &[
                ("DB", "Branch"),
                (
                    "BranchConditionSVar",
                    &format!("PlayerCountOpponents$HasPropertyNotedFor{word}"),
                ),
                (
                    "BranchConditionSVarCompare",
                    "EQPlayerCountOpponents$Amount",
                ),
                ("TrueSubAbility", yes),
                ("FalseSubAbility", no),
            ],
        )?;
        Some((yes, no))
    }

    fn group_reward(&mut self, link: &str) -> Option<card_model::GroupReward> {
        use card_model::GroupReward;
        let action = self.sub(link)?;
        match action.get("DB")? {
            "GainControl" => {
                require_fields(
                    action,
                    &[
                        ("DB", "GainControl"),
                        ("Choices", "Creature.RememberedPlayerCtrl"),
                        ("LoseControl", "EOT"),
                        ("Untap", "True"),
                        ("AddKWs", "Haste"),
                    ],
                )?;
                Some(GroupReward::BorrowCreatures)
            }
            "Draw" => {
                let then = action.get("SubAbility")?;
                require_fields(action, &[("DB", "Draw"), ("SubAbility", then)])?;
                let create = self.sub(then)?;
                let token = create.get("TokenScript")?;
                require_fields(create, &[("DB", "Token"), ("TokenScript", token)])?;
                self.ordinary_token(token);
                Some(GroupReward::DrawAndToken(token.into()))
            }
            "Pump" => {
                let then = action.get("SubAbility")?;
                require_fields(
                    action,
                    &[
                        ("DB", "Pump"),
                        ("RememberObjects", "You"),
                        ("SubAbility", then),
                    ],
                )?;
                let reward = self.sub(then)?;
                match reward.get("DB")? {
                    "Token" => {
                        let token = reward.get("TokenScript")?;
                        require_fields(
                            reward,
                            &[
                                ("DB", "Token"),
                                ("TokenOwner", "Remembered"),
                                ("TokenScript", token),
                            ],
                        )?;
                        self.ordinary_token(token);
                        Some(GroupReward::SharedToken(token.into()))
                    }
                    "Draw" => {
                        require_fields(reward, &[("DB", "Draw"), ("Defined", "Remembered")])?;
                        Some(GroupReward::SharedDraw)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// CR 118.12. The first instruction sets up the optional
    /// target. Match the sacrifice to that same permanent exactly.
    pub(super) fn target_sacrifice_or_damage(&mut self, rec: &'a Record) -> Option<Body> {
        let valid = rec.get("ValidTgts")?;
        let sub = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "Pump"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("SubAbility", sub),
            ],
        )?;
        let damage = self.sub(sub)?;
        let n = damage.get("NumDmg")?;
        let amount = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let cost = damage.get("UnlessCost")?;
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("Defined", "TargetedController"),
                ("NumDmg", n),
                ("UnlessCost", cost),
            ],
        )?;
        let sacrifice = cost.strip_prefix("Sac<1/")?.strip_suffix('>')?;
        let sacrifice = if let Some((filter, label)) = sacrifice.split_once('/') {
            if label.is_empty() || label.contains(['<', '>', '/']) {
                return None;
            }
            filter
        } else {
            sacrifice
        };
        let suffix = if valid.contains('.') {
            "+targetedBy"
        } else {
            ".targetedBy"
        };
        if valid.contains(',') || sacrifice.strip_suffix(suffix) != Some(valid) {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Creature | TargetFilter::Permanent(_)]
        ) {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::SacrificeTargetOrDamage { amount },
        }))
    }

    /// D-815. The sacrifice happens on failure, including when
    /// the optional target is absent or has become illegal.
    pub(super) fn exchange_or_sacrifice(&mut self, rec: &'a Record) -> Option<Body> {
        let valid = rec.get("ValidTgts")?;
        let sub = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "ExchangeControl"),
                ("Defined", "Self"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("CantFizzle", "True"),
                ("SubAbility", sub),
            ],
        )?;
        require_fields(
            self.sub(sub)?,
            &[
                ("DB", "Sacrifice"),
                ("ConditionDefined", "Self"),
                ("ConditionPresent", "Card.YouCtrl"),
            ],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Creature | TargetFilter::Permanent(_)]
        ) {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ExchangeOrSacrifice,
        }))
    }
}
