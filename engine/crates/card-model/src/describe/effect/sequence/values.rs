//! Quantities shared between actions in a sequence.

use super::super::super::{
    amount, capitalize, continuous, counters_phrase, obj, past_target, player, verb,
};
use super::super::effect;
use crate::{
    Amount, Calc, ContinuousEffect, Cost, CounterKind, DamageBy, Effect, HandShown, Measure, Mode,
    ObjRef, Picker, PlayerRef, TargetFilter, TargetRef, Who,
};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub(super) fn chosen_values(mode: &Mode, v: &[Effect]) -> Option<String> {
    // D-2499. The hand and the discard share one target.
    if let [
        Effect::SetX(n @ Amount::Calc(base, Calc::HalfUp | Calc::HalfDown)),
        Effect::Discard {
            who: who @ PlayerRef::Target(_),
            amount: Amount::X,
            cards,
            by: Picker::Owner,
            shown: HandShown::No,
            unless,
        },
    ] = v
        && **base == Amount::HandOf(*who)
        && cards.is_empty()
        && unless.is_empty()
    {
        return Some(effect(
            mode,
            &Effect::Discard {
                who: *who,
                amount: n.clone(),
                cards: Vec::new(),
                by: Picker::Owner,
                shown: HandShown::No,
                unless: Vec::new(),
            },
        ));
    }
    // D-1020. Name the player target once, whether that
    // player receives the effect or only supplies the count.
    if let [
        choose @ Effect::Choose(_),
        Effect::SetX(Amount::ForTargetedPlayer(_)),
        ..,
    ] = v
    {
        let rest = effect(mode, &Effect::Seq(v[1..].to_vec()));
        return Some(format!("{}. Then {rest}", effect(mode, choose)));
    }
    if matches!(
        v,
        [
            Effect::SetX(Amount::SourceToughness),
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::X
            }
        ]
    ) {
        return Some("draw cards equal to its toughness".into());
    }
    if let [Effect::SetX(a @ Amount::ForTargetedPlayer(_)), rest @ ..] = v {
        match rest {
            [
                Effect::Draw {
                    who,
                    amount: Amount::X,
                },
                Effect::LoseLife {
                    who: other,
                    amount: Amount::X,
                },
            ] if who == other => {
                let subject = player(mode, *who);
                let count = amount(a);
                if *who == PlayerRef::You {
                    return Some(format!(
                        "you draw X cards and lose X life, where X is {}",
                        count.replace("that player", "target player")
                    ));
                }
                if *who == PlayerRef::Target(0) {
                    return Some(format!(
                        "{subject} draws X cards and loses X life, where X is {count}"
                    ));
                }
            }
            [
                Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::X,
                },
            ] => {
                return Some(format!(
                    "{} loses life equal to {}",
                    player(mode, PlayerRef::Target(0)),
                    amount(a)
                ));
            }
            [
                Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::X,
                },
                destroy @ Effect::DestroyAll(_),
            ] => {
                return Some(format!(
                    "{} loses life equal to {}. Then {}",
                    player(mode, PlayerRef::Target(0)),
                    amount(a),
                    effect(mode, destroy)
                ));
            }
            [
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::X,
                },
            ] => {
                return Some(format!(
                    "draw X cards, where X is {}",
                    amount(a).replace("that player", &player(mode, PlayerRef::Target(0)))
                ));
            }
            [
                Effect::DealDamage {
                    to: TargetRef::Target(0),
                    by: DamageBy::This,
                    amount: Amount::X,
                },
            ] => {
                return Some(format!(
                    "this permanent deals damage to {} equal to {}",
                    player(mode, PlayerRef::Target(0)),
                    amount(a)
                ));
            }
            _ => {}
        }
    }
    if let [
        Effect::SetX(a @ Amount::AtCast(_)),
        Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::X,
        },
        Effect::GainLife {
            who: PlayerRef::You,
            amount:
                Amount::IfCastFrom {
                    zone: crate::AffectZone::Exile,
                    then,
                    otherwise: 0,
                },
        },
    ] = v
        && matches!(then.as_ref(), Amount::Calc(base, Calc::Times(2)) if **base == Amount::X)
    {
        return Some(format!(
            "draw X cards, where X is {}. If this spell was cast from exile, you gain twice X life",
            amount(a)
        ));
    }
    // The temporary X used by an instruction need not be
    // identical to the X announced for the spell.
    if let [
        Effect::SetX(a @ Amount::Calc(base, Calc::Times(_))),
        Effect::Mill {
            who,
            amount: Amount::X,
        },
    ] = v
        && **base == Amount::X
    {
        return Some(format!(
            "{} {} cards",
            verb(&player(mode, *who), "mill", "mills"),
            amount(a)
        ));
    }
    if let [
        Effect::SetX(a @ Amount::Calc(base, Calc::Times(_))),
        Effect::DealDamage {
            to,
            amount: Amount::X,
            by,
        },
    ] = v
        && **base == Amount::X
    {
        return Some(effect(
            mode,
            &Effect::DealDamage {
                to: *to,
                amount: a.clone(),
                by: *by,
            },
        ));
    }
    if let [
        Effect::SetX(a @ Amount::Calc(base, Calc::Times(_))),
        Effect::RemoveCounters {
            from,
            kind,
            count: Some(Amount::X),
            up_to,
        },
    ] = v
        && **base == Amount::X
    {
        return Some(effect(
            mode,
            &Effect::RemoveCounters {
                from: from.clone(),
                kind: *kind,
                count: Some(a.clone()),
                up_to: *up_to,
            },
        ));
    }
    // Name the count at its use, including inside a "you may".
    if let [
        Effect::SetX(a @ Amount::CreaturesRelativeToTrigger { .. }),
        then,
    ] = v
    {
        match then {
            Effect::AddMana {
                who,
                mana,
                amount: Amount::X,
            } => {
                return Some(format!(
                    "{} an amount of {} equal to {}",
                    verb(&player(mode, *who), "add", "adds"),
                    mana.symbol(),
                    amount(a)
                ));
            }
            Effect::Apply { .. } => {
                return Some(format!("{}, where X is {}", effect(mode, then), amount(a)));
            }
            _ => {}
        }
    }
    None
}

pub(super) fn payments_and_targets(mode: &Mode, v: &[Effect]) -> Option<String> {
    // CR 701.66. Earthbend itself specifies the target and the
    // delayed return. Keep those in reminder text just as a
    // printed card does, including when it omits the reminder.
    if let Some((what, count, _)) = Effect::earthbend_parts(v) {
        let n = match count {
            Amount::Fixed(_) | Amount::X => amount(count),
            _ => format!("X, where X is {}", amount(count)),
        };
        let counters = counters_phrase(count, CounterKind::PlusOne);
        return Some(format!(
            "earthbend {n} ({} becomes a 0/0 creature with haste that's still a land. Put {counters} on it. When it dies or is exiled, return it to the battlefield tapped under your control.)",
            capitalize(&obj(mode, what))
        ));
    }
    if let [
        Effect::SetX(Amount::OfTarget {
            slot: 0,
            what: Measure::ManaValue,
        }),
        Effect::Pay {
            who: PlayerRef::You,
            cost: c,
            paid,
            unpaid,
        },
    ] = v
        && matches!(
            mode.targets.as_slice(),
            [TargetFilter::CardInGraveyard {
                whose: Who::You,
                ..
            }]
        )
        && matches!(
            &**paid,
            Effect::ReturnToBattlefield {
                what: ObjRef::Target(0)
            }
        )
        && matches!(&**unpaid,Effect::Seq(nothing) if nothing.is_empty())
        && *c
            == (Cost {
                mana: Some(crate::ManaCost {
                    symbols: alloc::vec![crate::ManaSymbol::X],
                }),
                ..Cost::default()
            })
    {
        let card = obj(mode, ObjRef::Target(0)).replace(
            "from your graveyard",
            "with mana value X from your graveyard",
        );
        return Some(format!(
            "you may pay {{X}}. If you do, return {card} to the battlefield"
        ));
    }
    if let [
        Effect::SetX(Amount::HandOf(PlayerRef::TriggeringPlayer)),
        Effect::Pay {
            who: PlayerRef::TriggeringPlayer,
            cost: c,
            paid,
            unpaid,
        },
    ] = v
        && matches!(&**paid, Effect::Seq(nothing) if nothing.is_empty())
        && matches!(&**unpaid, Effect::CombatLasting { about: None, .. })
        && *c
            == (Cost {
                mana: Some(crate::ManaCost {
                    symbols: alloc::vec![crate::ManaSymbol::X],
                }),
                ..Cost::default()
            })
    {
        return Some(format!(
            "that player may pay {{X}}, where X is the number of cards in their hand. If they don't, {}",
            effect(mode, unpaid)
        ));
    }
    // CR 608.2h. A later payment measures the battlefield
    // after the earlier instruction consumed the announced X.
    if let [
        first,
        Effect::SetX(value),
        Effect::Pay {
            who: PlayerRef::ControllerOf(slot),
            cost: c,
            paid,
            unpaid,
        },
    ] = v
        && matches!(&**paid, Effect::Seq(nothing) if nothing.is_empty())
        && matches!(&**unpaid,Effect::Counter{what:TargetRef::Target(i)} if i==slot)
        && *c
            == (Cost {
                mana: Some(crate::ManaCost {
                    symbols: alloc::vec![crate::ManaSymbol::X],
                }),
                ..Cost::default()
            })
    {
        return Some(format!(
            "{}. Then {} unless its controller pays mana equal to {}",
            effect(mode, first),
            effect(mode, unpaid),
            amount(value)
        ));
    }
    if let Some(text) = past_target(mode, v) {
        return Some(text);
    }
    // CR 608.2b–c. The later instructions act on the
    // same set even though those targets have changed control.
    if matches!(mode.variable_targets(),Some(crate::VariableTargets::PerOpponent{..}))
                && let [first @ Effect::EachTarget(control),rest @ ..]=v
                && matches!(**control,Effect::Apply{ ref effects,.. } if effects.as_slice()==[ContinuousEffect::GainControl])
                && !rest.is_empty()
                && rest.iter().all(|e|matches!(e,Effect::EachTarget(inner) if matches!(**inner,Effect::Untap{..}|Effect::Apply{until_end_of_turn:true,..}))){
                let mut text=effect(mode,first);
                for step in rest {
                    let Effect::EachTarget(inner)=step else{unreachable!()};
                    match &**inner{
                        Effect::Untap{..}=>text.push_str(". Untap those permanents"),
                        Effect::Apply{effects,..}=>text.push_str(&format!(". Those permanents {} until end of turn",continuous(effects,true))),
                        _=>unreachable!()
                    }
                }
                return Some(text);
            }
    None
}
