//! Animation, transformation, goad, phasing, tapping and combat.

use super::super::{Record, Tx, require_fields};
use super::{ModeInput, ModeMatch};
use card_model::{
    ActivationZone, Amount, CardType, ContinuousEffect, CounterKind, Effect, Mode, ObjRef,
    PlayerRef, TargetFilter,
};
use core::ops::ControlFlow::{Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn initial_combat(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && !self.memory
            && self.optional_trigger
            && self.granting == 0
            && self.permanent()
            && first.head() == Some(("DB", "SetState"))
            && first.get("Mode") == Some("Transform")
            && first.get("RememberChanged") == Some("True")
        {
            let mode = self.transform_for_reward(first);
            if mode.is_none() {
                self.block("SetState:unsupported remembered transformation reward");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Tap"))
            && first.get("UnlessPayer") == Some("Player.Opponent")
        {
            let mode = self.sacrifice_to_tap(first);
            if mode.is_none() {
                self.block("Tap:unsupported opposing sacrifice");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn linked_combat(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Untap"))
            && first.get("UnlessPayer") == Some("DefendingPlayer")
            && first
                .get("UnlessCost")
                .is_some_and(|cost| cost.starts_with("Draw<"))
        {
            let result = self.defender_draw_payment(first);
            if result.is_none() {
                self.block("Untap:unsupported defending player draw payment");
            }
            return Break(result);
        }
        if !triggered
            && !priced_mode
            && root == "SP"
            && first.head() == Some(("SP", "UntapAll"))
            && first.get("Defined") == Some("TargetedAndYou")
        {
            let mode = self.temporary_control_groups(first);
            if mode.is_none() {
                self.block("UntapAll:unsupported two-player control change");
            }
            return Break(mode);
        }
        if !priced_mode
            && triggered
            && root == "DB"
            && self.trig.entered
            && self.trig.it_is_this
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("DB", "Tap"))
            && first
                .get("SubAbility")
                .and_then(|key| self.sub(key))
                .is_some_and(|link| {
                    link.head() == Some(("DB", "Effect"))
                        && link.get("ConditionDefined") == Some("Targeted")
                        && link.get("ConditionPresent") == Some("Card")
                        && link.get("Duration") == Some("AsLongAsInPlay")
                })
        {
            let mode = self.tap_and_suppress(first);
            if mode.is_none() {
                self.block("Tap:unsupported temporary ability loss");
            }
            return Break(mode);
        }
        self.remembered_group_mode(input)?;
        if !priced_mode
            && !self.in_effect
            && !self.in_delayed
            && self.permanent()
            && ((triggered && root == "DB" && self.trig.entered && self.trig.it_is_this)
                || (!triggered && root == "AB" && self.from_zone == ActivationZone::Battlefield))
            && let Some(phase) = match first.head() {
                Some(("DB", "Phases")) => Some(first),
                Some(("DB", "UntapAll") | ("AB", "Untap")) => first
                    .get("SubAbility")
                    .and_then(|name| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r)),
                _ => None,
            }
            && phase.head() == Some(("DB", "Phases"))
            && phase.get("WontPhaseInNormal") == Some("True")
        {
            let mode = self.phase_until_source(first);
            if mode.is_none() {
                self.block("Phases:unsupported return or duration");
            }
            return Break(mode);
        }
        Continue(())
    }

    pub(super) fn remaining_combat(&mut self, input: ModeInput<'a, '_>) -> ModeMatch {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if !priced_mode
            && !triggered
            && root == "SP"
            && self.in_spell
            && first.head() == Some(("SP", "Animate"))
            && first.get("RememberAnimated").is_some()
        {
            let mode = self.animate_and_grow(first, false);
            if mode.is_none() {
                self.block("Animate:unsupported follow-up on animated permanents");
            }
            return Break(mode);
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && first.head() == Some(("DB", "Goad"))
            && first.get("RememberGoaded").is_some()
        {
            let mode = self.goad_for_power(first);
            if mode.is_none() {
                self.block("Goad:unsupported remembered target group or payoff");
            }
            return Break(mode);
        }
        if !triggered
            && root == "SP"
            && !priced_mode
            && first.head() == Some(("SP", "RemoveFromCombat"))
            && first.get("RememberRemovedFromCombat").is_some()
        {
            let mode = self.redirect_combat(first);
            if mode.is_none() {
                self.block("RemoveFromCombat:unsupported group or additional combat");
            }
            return Break(mode);
        }
        Continue(())
    }

    /// CR 118.12, 701.27g. The remembered permanent is the source
    /// itself. The four later instructions all share one cost.
    fn transform_for_reward(&mut self, first: &'a Record) -> Option<Mode> {
        use super::super::positive_keyword_number;
        if first.get("Defined").is_none() {
            return self.transform_for_return(first);
        }
        let gain = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "SetState"),
                ("Defined", "Self"),
                ("Mode", "Transform"),
                ("RememberChanged", "True"),
                ("SubAbility", gain),
            ],
        )?;
        let gain = self.sub(gain)?;
        let life = gain.get("LifeAmount")?;
        let draw = gain.get("SubAbility")?;
        require_fields(
            gain,
            &[
                ("DB", "GainLife"),
                ("Defined", "You"),
                ("LifeAmount", life),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let cards = draw.get("NumCards")?;
        let put = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("NumCards", cards),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", put),
            ],
        )?;
        let put = self.sub(put)?;
        let counters = put.get("CounterNum")?;
        let damage = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", "P1P1"),
                ("CounterNum", counters),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", damage),
            ],
        )?;
        let damage = self.sub(damage)?;
        let n = damage.get("NumDmg")?;
        let cleanup = damage.get("SubAbility")?;
        // The redundant counter field can only repeat the damage amount.
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Player.Opponent"),
                ("NumDmg", n),
                ("CounterNum", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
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
            effect: Effect::IfDone {
                first: Box::new(Effect::Transform { what: ObjRef::This }),
                then: Box::new(Effect::Seq(vec![
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(positive_keyword_number(life)?),
                    },
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(positive_keyword_number(cards)?),
                    },
                    Effect::PutCounters {
                        what: ObjRef::This,
                        kind: CounterKind::PlusOne,
                        count: Amount::Fixed(positive_keyword_number(counters)?),
                    },
                    Effect::DealDamage {
                        to: card_model::TargetRef::Players(PlayerRef::EachOpponent),
                        amount: Amount::Fixed(positive_keyword_number(n)?),
                        by: card_model::DamageBy::This,
                    },
                ])),
            },
        })
    }

    /// D-658. CR 205.1b, 611.2c. Remember the affected set before
    /// animation changes which objects match the selector.
    pub(in super::super) fn animate_and_grow(
        &mut self,
        first: &'a Record,
        overloaded: bool,
    ) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let valid = "Artifact.nonCreature+YouCtrl";
        require_fields(
            first,
            &[
                ("SP", "Animate"),
                ("ValidTgts", valid),
                ("Types", "Artifact,Creature"),
                ("Duration", "Permanent"),
                ("Power", "0"),
                ("Toughness", "0"),
                ("RememberAnimated", "True"),
                ("SubAbility", next),
            ],
        )?;
        let put = self.sub(next)?;
        let end = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Remembered"),
                ("CounterType", "P1P1"),
                ("CounterNum", "4"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let affected = self.selector(valid)?;
        let effects = vec![
            ContinuousEffect::AddTypes {
                card_types: vec![CardType::Artifact, CardType::Creature],
                subtypes: Vec::new(),
                land_types: Vec::new(),
            },
            ContinuousEffect::SetPT(0, 0),
        ];
        let (targets, animate, what) = if overloaded {
            (
                Vec::new(),
                Effect::Note(Box::new(Effect::ApplyAll {
                    affected,
                    effects,
                    until_end_of_turn: false,
                })),
                ObjRef::Noted,
            )
        } else {
            let what = ObjRef::Target(0);
            (
                vec![TargetFilter::Permanent(vec![affected])],
                Effect::Apply {
                    what,
                    effects,
                    until_end_of_turn: false,
                },
                what,
            )
        };
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                animate,
                Effect::PutCounters {
                    what,
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(4),
                },
            ]),
        })
    }

    /// CR 608.2b–c, 611.2b. Tapping an already tapped creature
    /// has no effect but the next instruction still applies to it.
    fn tap_and_suppress(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Tap"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("ValidTgts", "Creature"),
                ("SubAbility", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let name = grant.get("StaticAbilities")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", name),
                ("RememberObjects", "Targeted"),
                ("ForgetOnMoved", "Battlefield"),
                ("ConditionDefined", "Targeted"),
                ("ConditionPresent", "Card"),
                ("Duration", "AsLongAsInPlay"),
            ],
        )?;
        self.remove_abilities_rule(name)?;
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: vec![card_model::TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None,
            }],
            effect: Effect::Seq(vec![
                Effect::Tap {
                    what: ObjRef::Target(0),
                },
                Effect::ApplyUntil {
                    what: ObjRef::Target(0),
                    effects: vec![ContinuousEffect::LoseAllAbilities],
                    until: card_model::EffectBoundary::WhileSourceOnBattlefield,
                },
            ]),
        })
    }
}
