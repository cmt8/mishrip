//! Translate effects that change, counter or copy spells on the stack.

use super::{Record, Tx, mana_letter, require_fields};
use card_model::{
    AbilityDef, Amount, Body, CardDest, CardType, Condition, Cost, DelayWindow, Effect, ManaCost,
    Mode, ObjRef, PlaySource, PlayerRef, ReplaceWith, Replaces, TargetFilter, TargetRef, Trigger,
    TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// D-2461. The prevention applies to the targeted spell itself.
    pub(super) fn prevent_spell_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let rule = first.get("StaticAbilities")?;
        require_fields(
            first,
            &[
                ("DB", "Effect"),
                ("ValidTgts", "Instant,Sorcery"),
                ("TgtZone", "Stack"),
                ("StaticAbilities", rule),
                ("ExileOnMoved", "Stack"),
                ("RememberObjects", "TargetedSource"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "Continuous"),
                ("AffectedZone", "Stack"),
                ("Affected", "Card.IsRemembered"),
                (
                    "AddKeyword",
                    "Prevent all damage that would be dealt by CARDNAME.",
                ),
            ],
        )?;
        if !self.oracle_says("spell would deal this turn") {
            return None;
        }
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::prevent_remembered_damage());
        Some(Mode::prevent_spell_damage(index))
    }

    /// D-2338. Check the whole chain. Imprint and Remember
    /// name the two targets' original controllers on this resolution.
    pub(super) fn targeted_spell_exchange(&mut self, first: &'a Record) -> Option<Mode> {
        let second = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Pump"),
                ("TargetType", "Spell"),
                ("TgtZone", "Stack"),
                ("ValidTgts", "Card.nonCreature"),
                ("ImprintCards", "TargetedSource"),
                ("SubAbility", second),
            ],
        )?;
        let creature = self.sub(second)?;
        let remember = creature.get("SubAbility")?;
        require_fields(
            creature,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Creature"),
                ("RememberObjects", "ThisTargetedCard"),
                ("SubAbility", remember),
            ],
        )?;
        let swap = self.sub(remember)?;
        let gain = swap.get("SubAbility")?;
        require_fields(
            swap,
            &[
                ("DB", "Pump"),
                ("RememberObjects", "RememberedController"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", gain),
            ],
        )?;
        let gain = self.sub(gain)?;
        let control = gain.get("SubAbility")?;
        require_fields(
            gain,
            &[
                ("DB", "GainControl"),
                ("Defined", "Remembered.Creature"),
                ("NewController", "ImprintedController"),
                ("ConditionDefined", "Imprinted"),
                ("ConditionPresent", "Card"),
                ("SubAbility", control),
            ],
        )?;
        let control = self.sub(control)?;
        let choose = control.get("SubAbility")?;
        require_fields(
            control,
            &[
                ("DB", "ControlSpell"),
                ("Defined", "Targeted"),
                ("NewController", "Player.IsRemembered"),
                ("Mode", "Gain"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", choose),
            ],
        )?;
        let choice = self.sub(choose)?;
        let cleanup = choice.get("SubAbility")?;
        require_fields(
            choice,
            &[
                ("DB", "ChangeTargets"),
                ("Defined", "Targeted"),
                ("Chooser", "ImprintedController"),
                ("Optional", "True"),
                ("ConditionDefined", "Imprinted"),
                ("ConditionPresent", "Card"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![
                self.spell_target("Card.nonCreature", "ControlSpell", false)?,
                TargetFilter::Creature,
            ],
            groups: Vec::new(),
            effect: Effect::ExchangeSpellAndCreature,
        })
    }

    /// D-1740. No targets on this instruction. Only an exchange
    /// of both objects permits a later choice of new targets.
    pub(super) fn exchange_spell(&mut self, first: &'a Record) -> Option<Mode> {
        let change = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ControlSpell"),
                ("Defined", "TriggeredSpellAbility"),
                ("Mode", "Exchange"),
                ("Remember", "True"),
                ("SubAbility", change),
            ],
        )?;
        let change = self.sub(change)?;
        let cleanup = change.get("SubAbility")?;
        require_fields(
            change,
            &[
                ("DB", "ChangeTargets"),
                ("Defined", "TriggeredSpellAbility"),
                ("Optional", "True"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE2"),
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
            effect: Effect::ExchangeAndRetargetSpell,
        })
    }

    /// D-871. The spell is a target of this casting, even when a
    /// later coin flip determines who will control it.
    pub(super) fn gain_spell(&mut self, first: &'a Record) -> Option<Mode> {
        if first.get("RememberTargets") == Some("True") {
            // D-1752. All links matter. The copy has the original's
            // targets when it appears. Only then are both reselected.
            let copy = first.get("SubAbility")?;
            require_fields(
                first,
                &[
                    ("SP", "ControlSpell"),
                    ("Mode", "Gain"),
                    ("ValidTgts", "Card"),
                    ("TargetType", "Spell.numTargets EQ1"),
                    (
                        "TargetValidTargeting",
                        "Permanent.inRealZoneBattlefield,Player",
                    ),
                    ("RememberTargets", "True"),
                    ("SubAbility", copy),
                ],
            )?;
            let copy = self.sub(copy)?;
            let change = copy.get("SubAbility")?;
            require_fields(
                copy,
                &[
                    ("DB", "CopySpellAbility"),
                    ("Defined", "Targeted"),
                    ("RememberCopies", "True"),
                    ("IgnoreFreeze", "True"),
                    ("SubAbility", change),
                ],
            )?;
            let change = self.sub(change)?;
            let clear = change.get("SubAbility")?;
            require_fields(
                change,
                &[
                    ("DB", "ChangeTargets"),
                    ("Defined", "Remembered"),
                    ("RandomTarget", "True"),
                    (
                        "RandomTargetRestriction",
                        "Player.Other,Permanent.YouDontCtrl,Card.!inRealZoneBattlefield",
                    ),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            return Some(Mode {
                targets: vec![TargetFilter::TargetsOnlyOnePermanentOrPlayer],
                groups: Vec::new(),
                effect: Effect::GainCopyAndReselectSpell,
            });
        }
        let valid = first.get("ValidTgts")?;
        let target = if valid == "Card" {
            TargetFilter::Spell
        } else {
            self.spell_target(valid, "ControlSpell", false)?
        };
        let what = TargetRef::Target(0);
        let gain = Effect::GainAndRetargetSpell { what };
        let (change, effect) = if first.head() == Some(("SP", "FlipCoin")) {
            let win = first.get("WinSubAbility")?;
            let lose = first.get("LoseSubAbility")?;
            require_fields(
                first,
                &[
                    ("SP", "FlipCoin"),
                    ("TargetType", "Spell"),
                    ("TgtZone", "Stack"),
                    ("WinSubAbility", win),
                    ("LoseSubAbility", lose),
                    ("ValidTgts", valid),
                ],
            )?;
            let control = self.sub(win)?;
            let next = control.get("SubAbility")?;
            require_fields(
                control,
                &[
                    ("DB", "ControlSpell"),
                    ("Defined", "Targeted"),
                    ("Mode", "Gain"),
                    ("SubAbility", next),
                ],
            )?;
            require_fields(
                self.sub(lose)?,
                &[("DB", "Counter"), ("Defined", "Targeted")],
            )?;
            (
                next,
                Effect::FlipCoin {
                    who: PlayerRef::You,
                    count: Some(1),
                    no_call: false,
                    won_or_heads: Box::new(gain),
                    lost_or_tails: Box::new(Effect::Counter { what }),
                },
            )
        } else {
            let next = first.get("SubAbility")?;
            require_fields(
                first,
                &[
                    ("SP", "ControlSpell"),
                    ("TargetType", "Spell"),
                    ("Mode", "Gain"),
                    ("ValidTgts", valid),
                    ("SubAbility", next),
                ],
            )?;
            (next, gain)
        };
        require_fields(
            self.sub(change)?,
            &[
                ("DB", "ChangeTargets"),
                ("Defined", "Targeted"),
                ("Optional", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![target],
            groups: Vec::new(),
            effect,
        })
    }

    /// D-1824. A count of actual counters differs from the number
    /// of legal objects. Bind it only to a single immediate reward.
    pub(super) fn counted_stack_counters(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::CounterGroup::*;
        let defined = first.get("Defined")?;
        let (group, key) = match defined {
            "ValidStack Spell.Other" => (OtherSpells, "RememberCountered"),
            "ValidStack Spell.OppCtrl,Activated.OppCtrl,Triggered.OppCtrl" => {
                (OpposingSpellsAndAbilities, "RememberCounteredSA")
            }
            _ => return None,
        };
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("Defined", defined),
                (key, "True"),
                ("SubAbility", next),
            ],
        )?;
        let follow = self.sub(next)?;
        let cleanup = follow.get("SubAbility")?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let reward = match follow.head()? {
            ("DB", "Draw") => {
                let amount = follow.get("NumCards")?;
                require_fields(
                    follow,
                    &[
                        ("DB", "Draw"),
                        ("NumCards", amount),
                        ("SubAbility", cleanup),
                    ],
                )?;
                if self.svar(amount)? != "Remembered$Amount" {
                    return None;
                }
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::X,
                }
            }
            ("DB", "Token") => {
                let amount = follow.get("TokenAmount")?;
                let token = follow.get("TokenScript")?;
                require_fields(
                    follow,
                    &[
                        ("DB", "Token"),
                        ("TokenAmount", amount),
                        ("TokenScript", token),
                        ("SubAbility", cleanup),
                    ],
                )?;
                if self.svar(amount)? != "Count$RememberedSize"
                    || token.is_empty()
                    || token.contains(',')
                    || token == "Chosen"
                {
                    return None;
                }
                self.ordinary_token(token);
                Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Amount::X,
                    token: token.into(),
                }
            }
            _ => return None,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![Effect::CounterStack { group, count: true }, reward]),
        })
    }

    /// D-2043. The source is remembered only after successful
    /// countering. The static rule includes mana abilities.
    pub(super) fn counter_and_prevent_activations(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Activated,Triggered"),
                ("ValidTgts", "Card,Emblem"),
                ("RememberCountered", "True"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let name = grant.get("StaticAbilities")?;
        let end = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", name),
                ("RememberObjects", "Remembered"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.inZoneBattlefield"),
                ("ConditionCompare", "EQ1"),
                ("ExileOnMoved", "Battlefield"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(name)?,
            &[
                ("Mode", "CantBeActivated"),
                ("ValidCard", "Permanent.IsRemembered"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::prevent_activations());
        Some(Mode {
            targets: vec![TargetFilter::AbilityOnStack {
                activated: true,
                triggered: true,
                yours: false,
                from_cards: false,
            }],
            groups: Vec::new(),
            effect: Effect::CounterAndPreventActivations { rule },
        })
    }

    /// CR 614.15. Both branches test exactly the same target.
    /// Lower them to one counter with its own replacement effect.
    pub(super) fn counter_into_play(&mut self, first: &'a Record) -> Option<Mode> {
        let check = first.get("ConditionCheckSVar")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", "Card"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", "EQ0"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "Counter"),
                ("Defined", "Targeted"),
                ("Destination", "Battlefield"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", "GE1"),
            ],
        )?;
        let types = match self.svar(check)?.strip_prefix("Targeted$Valid ")? {
            "Creature" => vec![CardType::Creature],
            "Artifact" => vec![CardType::Artifact],
            "Artifact,Creature" | "Creature,Artifact" => {
                vec![CardType::Artifact, CardType::Creature]
            }
            _ => return None,
        };
        Some(Mode {
            targets: vec![TargetFilter::Spell],
            groups: Vec::new(),
            effect: Effect::CounterToBattlefieldIf(types),
        })
    }

    /// D-2187. The spell that reaches exile can be cast
    /// during resolution, without selecting another target.
    pub(super) fn counter_then_cast(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", "Card"),
                ("RememberCountered", "True"),
                ("Destination", "Exile"),
                ("SubAbility", next),
            ],
        )?;
        let play = self.sub(next)?;
        let clear = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("Valid", "Card.nonLand+IsRemembered"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Exile"),
                ("WithoutManaCost", "True"),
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
            targets: vec![TargetFilter::Spell],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::CounterTo {
                    what: TargetRef::Target(0),
                    to: CardDest::Exile,
                })),
                Effect::PlayNow {
                    from: PlaySource::Objects(ObjRef::Noted),
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: Some(1),
                },
            ]),
        })
    }

    /// CR 701.6. Only the successfully countered ability's source
    /// object is remembered. There is no second target.
    pub(super) fn counter_and_suppress(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Counter"),
                ("TargetType", "Activated,Triggered"),
                ("ValidTgts", "Card,Emblem"),
                ("RememberCountered", "True"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let name = grant.get("StaticAbilities")?;
        let end = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", name),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Battlefield"),
                ("ConditionDefined", "Remembered"),
                (
                    "ConditionPresent",
                    "Artifact.inZoneBattlefield,Creature.inZoneBattlefield,Planeswalker.inZoneBattlefield",
                ),
                ("Duration", "AsLongAsInPlay"),
                ("SubAbility", end),
            ],
        )?;
        self.remove_abilities_rule(name)?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode::counter_and_suppress())
    }

    /// D-1528. Attach the replacement to the triggering spell,
    /// then remember its new exile object only if this rule won.
    pub(super) fn resolving_spell_return(&mut self, first: &'a Record) -> Option<Mode> {
        let replacement = first.get("ReplacementEffects")?;
        require_fields(
            first,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", replacement),
                ("RememberObjects", "TriggeredCard"),
                ("ConditionDefined", "TriggeredCard"),
                ("ConditionPresent", "Card.inZoneStack"),
                ("ExileOnMoved", "Stack"),
            ],
        )?;
        let rule = self.sub(replacement)?;
        let redirect = rule.get("ReplaceWith")?;
        require_fields(
            rule,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Card.IsRemembered+YouOwn"),
                ("Origin", "Stack"),
                ("Destination", "Graveyard"),
                ("Fizzle", "False"),
                ("ReplaceWith", redirect),
            ],
        )?;
        let exile = self.sub(redirect)?;
        let delayed = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ReplacedCard"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", delayed),
            ],
        )?;
        let end = self.sub(delayed)?;
        let back = end.get("Execute")?;
        require_fields(
            end,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", back),
                ("RememberObjects", "Remembered"),
            ],
        )?;
        require_fields(
            self.sub(back)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
            ],
        )?;
        let trigger = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::return_to_hand_at_end_step());
        let replacement = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedSpellToGraveyard,
            with: ReplaceWith::ExileUntilEndStep { trigger },
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Lasting {
                abilities: vec![replacement],
                about: Some(ObjRef::Triggering),
                until_end_of_turn: false,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        })
    }

    /// D-1445. Count opponents who copied the target, even if a
    /// replacement made extra copies for one of them.
    pub(super) fn spell_copy_offer(&mut self, first: &'a Record) -> Option<Mode> {
        let optional = first.get("RepeatSubAbility")?;
        let reward = first.get("SubAbility")?;
        let mut fields = vec![
            ("SP", "RepeatEach"),
            ("ValidTgts", "Instant,Sorcery"),
            ("TgtZone", "Stack"),
            ("RepeatSubAbility", optional),
            ("RepeatPlayers", "Player.Opponent"),
            ("SubAbility", reward),
            ("RepeatOptionalForEachPlayer", "True"),
        ];
        if let Some(prompt) = first.get("RepeatOptionalMessage") {
            fields.push(("RepeatOptionalMessage", prompt));
        }
        require_fields(first, &fields)?;
        require_fields(
            self.sub(optional)?,
            &[
                ("DB", "CopySpellAbility"),
                ("Defined", "Targeted"),
                ("Controller", "Remembered"),
                ("MayChooseTarget", "True"),
                ("RememberCopies", "True"),
            ],
        )?;
        let reward = self.sub(reward)?;
        let clear = reward.get("SubAbility")?;
        require_fields(
            reward,
            &[
                ("DB", "CopySpellAbility"),
                ("Defined", "Targeted"),
                ("Amount", "X"),
                ("MayChooseTarget", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        (self.svar("X")? == "PlayerCountRememberedController$Amount/Plus.1")
            .then(Mode::offer_spell_copies)
    }

    /// D-1075. Capture the targeted spell's payment at resolution,
    /// separately from RememberCounteredCMC (which reads mana value).
    pub(super) fn counter_spent_mana(&mut self, first: &'a Record) -> Option<Mode> {
        let delay = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", "Card"),
                ("RememberForCounter", "True"),
                ("SubAbility", delay),
            ],
        )?;
        let delay = self.sub(delay)?;
        let check = delay.get("ConditionPresent")?;
        let execute = delay.get("Execute")?;
        let clear = delay.get("SubAbility")?;
        require_fields(
            delay,
            &[
                ("DB", "DelayedTrigger"),
                ("ConditionPresent", check),
                ("Mode", "Phase"),
                ("Phase", "Main1,Main2"),
                ("ValidPlayer", "You"),
                ("Execute", execute),
                ("RememberObjects", "RememberedLKI"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let add = self.sub(execute)?;
        let produced = add.get("Produced")?;
        let amount = add.get("Amount")?;
        require_fields(
            add,
            &[("DB", "Mana"), ("Produced", produced), ("Amount", amount)],
        )?;
        if self.svar(amount)? != "TriggerRemembered$CastTotalManaSpent"
            || !check.ends_with(".YouCtrl")
        {
            return None;
        }
        let mana = mana_letter(produced)?;
        let what = self.count_selector(check)?;
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Any(
                [TriggerStep::PrecombatMain, TriggerStep::PostcombatMain]
                    .into_iter()
                    .map(|step| Trigger::BeginningOf {
                        step,
                        whose: Who::You,
                    })
                    .collect(),
            ),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    mana,
                    amount: Amount::TriggeringAmount,
                },
            }),
            once_each_turn: false,
        });
        Some(Mode {
            targets: vec![TargetFilter::Spell],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Counter {
                    what: TargetRef::Target(0),
                },
                Effect::If {
                    test: Condition::Control { what, at_least: 1 },
                    then: Box::new(Effect::DelayedTrigger {
                        ability,
                        window: DelayWindow::Next,
                        player: None,
                        amount: Some(Amount::ManaSpentOnTarget(0)),
                        objects: None,
                        one: false,
                        every_time: false,
                    }),
                },
            ]),
        })
    }

    /// D-2175. Check the target spell before it can leave the stack.
    pub(super) fn counter_with_commander_bonus(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", "Card"),
                ("SubAbility", next),
            ],
        )?;
        let look = self.sub(next)?;
        let count = look.get("ScryNum")?;
        let condition = look.get("ConditionCheckSVar")?;
        let draw = look.get("SubAbility")?;
        require_fields(
            look,
            &[
                ("DB", "Scry"),
                ("ScryNum", count),
                ("ConditionCheckSVar", condition),
                ("SubAbility", draw),
            ],
        )?;
        let cards = self.sub(draw)?;
        let mut fields = vec![
            ("DB", "Draw"),
            ("ConditionCheckSVar", condition),
            ("ConditionSVarCompare", "GE1"),
        ];
        if let Some(n) = cards.get("NumCards") {
            fields.push(("NumCards", n));
        }
        require_fields(cards, &fields)?;
        let checked = self
            .svar(condition)?
            .strip_prefix("Count$Compare ")?
            .strip_suffix(" GE1.1.0")?;
        if self.svar(checked)?
            != "TargetedByTarget$Valid Card.IsCommander+YouCtrl+inZoneBattlefield"
        {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::Spell],
            groups: Vec::new(),
            effect: Effect::CounterWithCommanderBonus {
                scry: count.parse::<u32>().ok().filter(|&n| n > 0)?,
                draw: cards
                    .get("NumCards")
                    .unwrap_or("1")
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| n > 0)?,
            },
        })
    }

    /// D-473. Only a complete counter, random mill, exile,
    /// optional cast and random return has these semantics.
    pub(super) fn counter_different(&mut self, first: &'a Record) -> Option<Mode> {
        let random = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", "Card"),
                ("SubAbility", random),
                ("Destination", "Graveyard"),
                ("RememberForCounter", "True"),
            ],
        )?;
        let random = self.sub(random)?;
        let mill = random.get("SubAbility")?;
        require_fields(
            random,
            &[
                ("DB", "ChooseNumber"),
                ("Min", "1"),
                ("Max", "3"),
                ("Defined", "You"),
                ("Random", "True"),
                ("SubAbility", mill),
            ],
        )?;
        let mill = self.sub(mill)?;
        let count = mill.get("NumCards")?;
        let dig = mill.get("SubAbility")?;
        require_fields(
            mill,
            &[
                ("DB", "Mill"),
                ("NumCards", count),
                ("Defined", "TargetedController"),
                ("SubAbility", dig),
            ],
        )?;
        if self.svar(count)? != "Count$ChosenNumber" {
            return None;
        }
        let dig = self.sub(dig)?;
        let play = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "DigUntil"),
                ("Defined", "TargetedController"),
                ("Valid", "Card.nonLand+doesNotShareNameWith Remembered"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("ForgetOtherRemembered", "True"),
                ("ImprintRevealed", "True"),
                ("SubAbility", play),
            ],
        )?;
        self.play_and_random_bottom(play, "TargetedController", "Card.IsImprinted")?;
        Some(Mode {
            targets: vec![TargetFilter::Spell],
            groups: Vec::new(),
            effect: Effect::CounterDifferent,
        })
    }

    /// D-1440. Keep the triggering spell separate from the library
    /// match. Include both in the random return if still exiled.
    pub(super) fn exile_spell_for_shared_type(&mut self, first: &'a Record) -> Option<Mode> {
        let dig = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("Imprint", "True"),
                ("SubAbility", dig),
            ],
        )?;
        let dig = self.sub(dig)?;
        let play = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "DigUntil"),
                ("Defined", "TriggeredCardController"),
                ("Valid", "Card.sharesCardTypeWith TriggeredCardLKICopy"),
                ("FoundDestination", "Exile"),
                ("RevealedDestination", "Exile"),
                ("RememberFound", "True"),
                ("ImprintRevealed", "True"),
                ("SubAbility", play),
            ],
        )?;
        self.play_and_random_bottom(
            play,
            "TriggeredCardController",
            "Card.IsRemembered,Card.IsImprinted",
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileSpellForSharedType,
        })
    }

    /// D-1735. Choose between fixed costs before inviting the spell's
    /// controller to pay. Neither cost has an X symbol (D-1145).
    pub(super) fn conditional_counter_price(
        &mut self,
        first: &'a Record,
        price: &str,
    ) -> Option<Mode> {
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", "Card"),
                ("UnlessCost", price),
            ],
        )?;
        let Amount::IfAtLeast {
            test,
            at_least,
            then,
            otherwise,
        } = self.expr(price)?
        else {
            return None;
        };
        let Amount::Count(what) = *test else {
            return None;
        };
        if what.controller != Who::You || at_least == 0 || then == 0 || otherwise == 0 {
            return None;
        }
        let pay = |n| {
            Box::new(Effect::Pay {
                who: PlayerRef::ControllerOf(0),
                cost: Cost {
                    mana: Some(ManaCost {
                        symbols: vec![card_model::ManaSymbol::Generic(n)],
                    }),
                    ..Cost::default()
                },
                paid: Box::new(Effect::Seq(vec![])),
                unpaid: Box::new(Effect::Counter {
                    what: TargetRef::Target(0),
                }),
            })
        };
        Some(Mode {
            targets: vec![TargetFilter::Spell],
            groups: vec![],
            effect: Effect::IfElse {
                test: Condition::Control { what, at_least },
                then: pay(then),
                otherwise: pay(otherwise),
            },
        })
    }

    /// D-795. The two Forge links test opposite sides of the
    /// same count. Choose one branch before any payment.
    pub(super) fn conditional_counter(&mut self, first: &'a Record) -> Option<Mode> {
        let check = first.get("ConditionPresent")?;
        check
            .strip_prefix("Creature.YouCtrl+powerGE")?
            .parse::<u32>()
            .ok()?;
        let sub = first.get("SubAbility")?;
        let valid = first.get("ValidTgts")?;
        let price = first.get("UnlessCost")?;
        price.parse::<u16>().ok().filter(|&n| n != 0)?;
        require_fields(
            first,
            &[
                ("SP", "Counter"),
                ("TargetType", "Spell"),
                ("ValidTgts", valid),
                ("UnlessCost", price),
                ("ConditionPresent", check),
                ("ConditionCompare", "EQ0"),
                ("SubAbility", sub),
            ],
        )?;
        require_fields(
            self.sub(sub)?,
            &[
                ("DB", "Counter"),
                ("Defined", "Targeted"),
                ("ConditionPresent", check),
                ("ConditionCompare", "GE1"),
            ],
        )?;
        let counter = Effect::Counter {
            what: TargetRef::Target(0),
        };
        let filter = if valid == "Card" {
            TargetFilter::Spell
        } else {
            self.spell_target(valid, "Counter", false)?
        };
        Some(Mode {
            targets: vec![filter],
            groups: vec![],
            effect: Effect::IfElse {
                test: Condition::Control {
                    what: self.count_selector(check)?,
                    at_least: 1,
                },
                then: Box::new(counter.clone()),
                otherwise: Box::new(Effect::Pay {
                    who: PlayerRef::ControllerOf(0),
                    cost: self.resolution_cost(price)?,
                    paid: Box::new(Effect::Seq(vec![])),
                    unpaid: Box::new(counter),
                }),
            },
        })
    }

    /// D-1367. Verify the reveal in place, then compare the same
    /// spell that triggered this ability with the revealed card.
    pub(super) fn reveal_and_counter(&mut self, rec: &'a Record) -> Option<Body> {
        if !self.optional_trigger || !self.trig.spell {
            return None;
        }
        let name = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("DestinationZone", "Library"),
                ("LibraryPosition", "0"),
                ("LibraryPosition2", "0"),
                ("SubAbility", name),
            ],
        )?;
        let counter = self.sub(name)?;
        let filter = counter.get("ConditionPresent")?;
        let amount = filter.strip_prefix("Card.cmcEQ")?;
        if self.svar(amount)? != "Count$TopOfLibraryCMC" {
            return None;
        }
        require_fields(
            counter,
            &[
                ("DB", "Counter"),
                ("Defined", "TriggeredSpellAbility"),
                ("ConditionPresent", filter),
                ("ConditionDefined", "TriggeredCard"),
                ("ConditionCompare", "GE1"),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RevealAndCounterMatch,
        }))
    }
}
