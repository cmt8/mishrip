//! Translate sacrifices linked to further actions or alternatives.

use super::{Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields, shape};
use card_model::{
    AbilityDef, Amount, Calc, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect,
    Effect, Mode, ObjRef, PlayerRef, PlayerRule, ReplaceWith, Replaces, Selector, Who,
};

impl<'a> Tx<'a> {
    // D-2250. Both conditions refer to the same resolution cost.
    // The choice is made from the hand after the draw.
    pub(super) fn sacrifice_for_hand_entry(&mut self, first: &'a Record) -> Option<Mode> {
        let draw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Sacrifice"),
                ("SacValid", "Creature"),
                ("RememberSacrificed", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let n = draw.get("NumCards")?;
        let enter = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.Creature"),
                ("SubAbility", enter),
            ],
        )?;
        let enter = self.sub(enter)?;
        let kinds = enter.get("ChangeType")?;
        let cleanup = enter.get("SubAbility")?;
        require_fields(
            enter,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", kinds),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.Creature"),
                ("Optional", "True"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let cards = kinds
            .strip_prefix("EACH ")?
            .split('&')
            .map(|kind| {
                let ty = card_type(kind.trim())?;
                card_model::KeepByType::PERMANENT_TYPES
                    .contains(&ty)
                    .then(|| Selector {
                        types: vec![ty],
                        ..Default::default()
                    })
            })
            .collect::<Option<Vec<_>>>()?;
        if !(2..=5).contains(&cards.len()) || !self.oracle_says("if you do") {
            return None;
        }
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::IfDone {
                first: Box::new(Effect::SacrificeChoice {
                    who: PlayerRef::You,
                    cards: vec![self.selector("Creature")?],
                    amount: Some(Amount::Fixed(1)),
                    up_to: false,
                    greatest_mana_value: false,
                }),
                then: Box::new(Effect::Seq(vec![
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(positive_keyword_number(n)?),
                    },
                    Effect::ChooseCards {
                        who: PlayerRef::You,
                        from: CardZone::Hand,
                        to: CardDest::Battlefield { tapped: false },
                        by: card_model::Picker::Owner,
                        shown: card_model::HandShown::No,
                        count: Amount::Fixed(cards.len() as u32),
                        cards,
                        selection: Some(card_model::CardSelectionRule::OnePerFilter),
                        search_also: vec![],
                        must: false,
                        reveal: false,
                        optional: false,
                        shuffle: false,
                        from_all: false,
                        gain_control: false,
                        share_land_type: false,
                    },
                ])),
            },
        })
    }

    // D-2200. The first action refers back to the dealer, even
    // if this Aura has moved or left since the combat damage.
    pub(super) fn sacrifice_and_reattach(&mut self, first: &'a Record) -> Option<Mode> {
        let attach = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", "Card.EnchantedBy"),
                ("SubAbility", attach),
            ],
        )?;
        let attach = self.sub(attach)?;
        let untap = attach.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Attach"),
            ("Object", "Self"),
            ("Choices", "Creature.YouCtrl"),
            ("RememberAttached", "True"),
            ("SubAbility", untap),
        ];
        if let Some(title) = attach.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(attach, &fields)?;
        let untap = self.sub(untap)?;
        let phase = untap.get("SubAbility")?;
        require_fields(
            untap,
            &[
                ("DB", "UntapAll"),
                ("ValidCards", "Creature.YouCtrl"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", phase),
            ],
        )?;
        let phase = self.sub(phase)?;
        let end = phase.get("SubAbility")?;
        require_fields(
            phase,
            &[
                ("DB", "AddPhase"),
                ("ExtraPhase", "Combat"),
                ("AfterPhase", "EndCombat"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;

        // CR 118.12, 701.3 (2026-11-06). Test each action separately.
        // Sacrificing the dealer alone cannot grant another combat.
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::IfDone {
                first: Box::new(Effect::SacrificeIt {
                    what: ObjRef::Triggering,
                }),
                then: Box::new(Effect::IfDone {
                    first: Box::new(Effect::AttachToControlledCreature),
                    then: Box::new(Effect::Seq(vec![
                        Effect::UntapAll(self.selector("Creature.YouCtrl")?),
                        Effect::ExtraPhases {
                            phase: card_model::AddedPhase::Combat,
                            after: card_model::PhaseBoundary::Combat,
                            count: Amount::Fixed(1),
                            followed_by_main: false,
                            untap_trigger: None,
                        },
                    ])),
                }),
            },
        })
    }

    /// CR 701.21a (2026-11-06). No player chooses: SacrificeAllEffect
    /// sacrifices the named permanents or every match on the battlefield.
    /// Controller restricts that set after updating last known objects.
    pub(super) fn sacrifice_all(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let controller = match rd.get("Controller") {
            None | Some("Player") => Who::Any,
            Some("You") => Who::You,
            Some("Opponent" | "Player.Opponent") => Who::Opponent,
            Some(_) => {
                self.block("param:SacrificeAll.Controller");
                return None;
            }
        };
        let Some(defined) = rd.get("Defined") else {
            let mut cards = self.card_alts(rd.get("ValidCards").unwrap_or("Permanent"), false)?;
            if controller != Who::Any {
                if cards.is_empty() {
                    cards.push(Selector::default());
                }
                for s in &mut cards {
                    if s.controller != Who::Any && s.controller != controller {
                        self.block("SacrificeAll:conflicting controllers");
                        return None;
                    }
                    s.controller = controller;
                }
            }
            return Some(Effect::SacrificeAll(cards));
        };
        // Leave independent filters and additional instructions unread.
        let what = match defined {
            // CR 701.21a, D-2178. The controller of the one targeted
            // permanent sacrifices it. Keep its slot for later links.
            "Targeted" if controller == Who::Any && rd.rec.get("ValidTgts").is_some() => {
                ObjRef::Target(self.target(rd, chain, false)?)
            }
            "Self" if !self.in_effect && !self.in_spell => ObjRef::This,
            "Enchanted" if triggered && self.trig.named("Enchanted").is_some() => {
                if controller == Who::Any {
                    return Some(Effect::TriggeringPlayerSacrifices);
                }
                self.block("SacrificeAll:conflicting enchanted upkeep controller");
                return None;
            }
            "Enchanted" if self.enchant.is_some() => ObjRef::Host,
            "Equipped" if self.equipment => ObjRef::Host,
            name if self.is_remembered(name) && chain.noted_at == Some("Battlefield") => {
                self.object(rd, chain, triggered)?
            }
            _ => {
                self.block(format!("SacrificeAll:Defined {}", shape(defined)));
                return None;
            }
        };
        match (controller, what) {
            (Who::You, ObjRef::This) => Some(Effect::SacrificeThis),
            (Who::You, _) => Some(Effect::SacrificeIt { what }),
            (Who::Any, ObjRef::This) => Some(Effect::ControllerSacrificesThis),
            (Who::Any, _) => Some(Effect::ControllerSacrifices { what }),
            _ => {
                self.block("SacrificeAll:Controller of a named object");
                None
            }
        }
    }

    // D-1322. The sacrifice choice belongs to resolution. No memory
    // escapes the two draws, even when a replacement changes the move.
    pub(super) fn commander_loyalty(&mut self, first: &'a Record) -> Option<Mode> {
        let cost = first.get("Cost")?;
        let next = first.get("SubAbility")?;
        let commander = Selector {
            commander: Some(true),
            ..Selector::default()
        };
        let effects = match first.head()? {
            ("AB", "Sacrifice") => {
                require_fields(
                    first,
                    &[
                        ("AB", "Sacrifice"),
                        ("Cost", cost),
                        ("Planeswalker", "True"),
                        ("SacValid", "Creature.Other,Planeswalker.Other"),
                        ("SacMessage", first.get("SacMessage")?),
                        ("Optional", "True"),
                        ("RememberSacrificed", "True"),
                        ("SubAbility", next),
                    ],
                )?;
                let draw = self.sub(next)?;
                let bonus = draw.get("SubAbility")?;
                require_fields(
                    draw,
                    &[
                        ("DB", "Draw"),
                        ("Defined", "You"),
                        ("NumCards", "2"),
                        ("ConditionDefined", "Remembered"),
                        ("ConditionPresent", "Card"),
                        ("ConditionCompare", "GE1"),
                        ("SubAbility", bonus),
                    ],
                )?;
                require_fields(
                    self.sub(bonus)?,
                    &[
                        ("DB", "Draw"),
                        ("Defined", "You"),
                        ("NumCards", "1"),
                        ("ConditionDefined", "Remembered"),
                        ("ConditionPresent", "Card.IsCommander"),
                        ("ConditionCompare", "GE1"),
                    ],
                )?;
                let draw_if = |cards, n| Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(cards),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(n),
                    }),
                };
                vec![
                    Effect::Note(Box::new(Effect::SacrificeChoice {
                        who: PlayerRef::You,
                        cards: vec![Selector {
                            types: vec![CardType::Creature, CardType::Planeswalker],
                            other: true,
                            ..Selector::default()
                        }],
                        amount: Some(Amount::Fixed(1)),
                        up_to: true,
                        greatest_mana_value: false,
                    })),
                    draw_if(Vec::new(), 2),
                    draw_if(vec![commander], 1),
                ]
            }
            ("AB", "GainControl") => {
                require_fields(
                    first,
                    &[
                        ("AB", "GainControl"),
                        ("Cost", cost),
                        ("Planeswalker", "True"),
                        ("Ultimate", "True"),
                        ("AllValid", "Card.IsCommander"),
                        ("NewController", "You"),
                        ("SubAbility", next),
                    ],
                )?;
                require_fields(
                    self.sub(next)?,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("ChangeType", "Card.IsCommander"),
                        ("Origin", "Command"),
                        ("Destination", "Battlefield"),
                        ("GainControl", "True"),
                    ],
                )?;
                vec![
                    Effect::ApplyAll {
                        affected: commander.clone(),
                        effects: vec![ContinuousEffect::GainControl],
                        until_end_of_turn: false,
                    },
                    Effect::MoveAll {
                        from: CardZone::Command,
                        whose: PlayerRef::Each,
                        cards: vec![commander],
                        to: CardDest::Battlefield { tapped: false },
                        controller: Some(PlayerRef::You),
                        shuffle: false,
                        random_bottom: false,
                        stat: None,
                    },
                ]
            }
            _ => return None,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(effects),
        })
    }

    // D-1324. The two quantities are independent. A miss on the
    // sacrifice still grants X plays and changes how lands enter.
    pub(super) fn land_sacrifice_plays(&mut self, first: &'a Record) -> Option<Mode> {
        let draw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Sacrifice"),
                ("SacValid", "Land"),
                ("Amount", "X"),
                ("RememberSacrificed", "True"),
                ("SubAbility", draw),
            ],
        )?;
        if self.svar("X")? != "Count$xPaid" {
            return None;
        }
        let read = self.sub(draw)?;
        let n = read.get("NumCards")?;
        let grant = read.get("SubAbility")?;
        require_fields(
            read,
            &[("DB", "Draw"), ("NumCards", n), ("SubAbility", grant)],
        )?;
        if self.svar(n)? != "Count$RememberedSize" {
            return None;
        }
        let effect = self.sub(grant)?;
        let play = effect.get("StaticAbilities")?;
        let replace = effect.get("ReplacementEffects")?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("SetChosenNumber", "X"),
                ("StaticAbilities", play),
                ("ReplacementEffects", replace),
                ("SubAbility", clear),
            ],
        )?;
        let rule = self.sub(play)?;
        let allowance = rule.get("AdjustLandPlays")?;
        require_fields(
            rule,
            &[
                ("Mode", "Continuous"),
                ("Affected", "You"),
                ("AdjustLandPlays", allowance),
            ],
        )?;
        if self.svar(allowance)? != "Count$ChosenNumber" {
            return None;
        }
        let entry = self.sub(replace)?;
        let tap = entry.get("ReplaceWith")?;
        require_fields(
            entry,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Land.YouCtrl"),
                ("Destination", "Battlefield"),
                ("ReplaceWith", tap),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        require_fields(
            self.sub(tap)?,
            &[("DB", "Tap"), ("ETB", "True"), ("Defined", "ReplacedCard")],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let land = Selector {
            types: vec![CardType::Land],
            ..Default::default()
        };
        let abilities = self.give(vec![
            AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::AdditionalLandPlaysX,
                only_if: None,
            },
            AbilityDef::Replacement {
                replaces: Replaces::OtherEnters(Selector {
                    controller: Who::You,
                    ..land.clone()
                }),
                with: ReplaceWith::EntersTapped,
            },
        ]);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Sacrifice {
                    who: PlayerRef::You,
                    what: land,
                    amount: Amount::X,
                })),
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Noted(Vec::new()),
                },
                Effect::Lasting {
                    abilities,
                    about: None,
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ]),
        })
    }

    /// CR 101.4, 118.12. Every opponent can pay, and one
    /// successful payment suffices for the entire follow-up.
    pub(super) fn sacrifice_to_tap(&mut self, first: &'a Record) -> Option<Mode> {
        let payment = first.get("UnlessCost")?;
        let name = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Tap"),
                ("Defined", "Self"),
                ("UnlessPayer", "Player.Opponent"),
                ("UnlessCost", payment),
                ("UnlessSwitched", "True"),
                ("UnlessResolveSubs", "WhenPaid"),
                ("SubAbility", name),
            ],
        )?;
        let filter = payment.strip_prefix("Sac<1/")?.strip_suffix('>')?;
        let what = card_type(filter)?;
        if !card_model::KeepByType::PERMANENT_TYPES.contains(&what) {
            return None;
        }
        let life = self.sub(name)?;
        let amount = life.get("LifeAmount")?;
        let next = life.get("SubAbility")?;
        require_fields(
            life,
            &[
                ("DB", "GainLife"),
                ("LifeAmount", amount),
                ("SubAbility", next),
            ],
        )?;
        let gain = positive_keyword_number(amount)?;
        let cards = self.sub(next)?;
        let mut fields = vec![("DB", "Draw"), ("Defined", "You")];
        let draw = if let Some(n) = cards.get("NumCards") {
            fields.push(("NumCards", n));
            positive_keyword_number(n)?
        } else {
            1
        };
        require_fields(cards, &fields)?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::SacrificeToTap { what, gain, draw },
        })
    }

    /// CR 118.12, 608.2h. The second instruction looks at
    /// the ability controller's graveyard *after* all sacrifices.
    pub(super) fn sacrifice_or_lose(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("SacValid")?;
        let follow = first.get("SubAbility")?;
        // D-1881. Unlike a voluntary payment, this first
        // instruction must be followed whenever possible.
        if first.get("Optional").is_none() {
            require_fields(
                first,
                &[
                    ("DB", "Sacrifice"),
                    ("Defined", "Opponent"),
                    ("SacValid", valid),
                    ("RememberSacrificed", "True"),
                    ("SubAbility", follow),
                ],
            )?;
            let discard = self.sub(follow)?;
            let cleanup = discard.get("SubAbility")?;
            require_fields(
                discard,
                &[
                    ("DB", "Discard"),
                    ("Mode", "TgtChoose"),
                    ("Defined", "OppNonRememberedController"),
                    ("SubAbility", cleanup),
                ],
            )?;
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            let mut filters = Vec::new();
            for name in valid.split(',') {
                if !card_type(name)
                    .is_some_and(|kind| card_model::KeepByType::PERMANENT_TYPES.contains(&kind))
                    && !self.known.subtypes.contains(name)
                {
                    return None;
                }
                let item = self.permanent_selector(name)?;
                if filters.contains(&item) {
                    return None;
                }
                filters.push(item);
            }
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::OpponentsSacrificeOrDiscard(filters),
            });
        }
        require_fields(
            first,
            &[
                ("DB", "Sacrifice"),
                ("Defined", "Opponent"),
                ("SacValid", valid),
                ("RememberSacrificed", "True"),
                ("Optional", "True"),
                ("SubAbility", follow),
            ],
        )?;
        let loss = self.sub(follow)?;
        let value = loss.get("LifeAmount")?;
        let cleanup = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "OppNonRememberedController"),
                ("LifeAmount", value),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let what = self.permanent_selector(valid)?;
        let amount = self.expr(value)?;
        let base = match &amount {
            Amount::Calc(base, Calc::Times(1..)) => base.as_ref(),
            other => other,
        };
        if !matches!(base,Amount::CardsIn{zone:CardZone::Graveyard,cards}
            if !cards.is_empty() && cards.iter().all(|s|s.controller==Who::You))
        {
            return None;
        }
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::OpponentsSacrificeOrLose { what, amount },
        })
    }
}
