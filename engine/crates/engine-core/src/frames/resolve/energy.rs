//! D-1482. Convert one payment into ordinary instructions without
//! changing X, the spell's targets, or the triggering event's facts.
use super::Work;
use alloc::{boxed::Box, vec};
use card_model::{
    Amount, CardType, ContinuousEffect, Cost, CounterKind, DamageBy, Effect, EnergyUse, ManaCost,
    ManaSymbol, ObjRef, PlayerRef, Selector, TargetRef,
};

pub(super) fn after_payment(item: Work, n: u32) -> Option<Effect> {
    let action = match item {
        Work::SpendEnergy { action, .. } => action,
        Work::PayEnergyForToken { token, .. } => {
            return (n > 0).then(|| Effect::CreateSizedToken {
                token,
                count: Amount::Fixed(1),
                stats: Box::new((Amount::Fixed(n), Amount::Fixed(n))),
                who: PlayerRef::You,
                tapped: false,
                attacking: false,
            });
        }
        _ => unreachable!(),
    };
    Some(match action {
        // These instructions still happen when the payment is zero.
        EnergyUse::DestroyThroughManaValue => Effect::DestroyAll(Selector {
            types: vec![
                CardType::Artifact,
                CardType::Creature,
                CardType::Enchantment,
            ],
            mana_value_max: Some(n),
            ..Default::default()
        }),
        EnergyUse::CounterUnlessPaid => Effect::Pay {
            who: PlayerRef::ControllerOf(0),
            cost: Cost {
                mana: Some(ManaCost {
                    symbols: vec![ManaSymbol::Generic(n)],
                }),
                ..Default::default()
            },
            paid: Box::new(Effect::Seq(vec![])),
            unpaid: Box::new(Effect::Counter {
                what: TargetRef::Target(0),
            }),
        },
        _ if n == 0 => return None,
        EnergyUse::DamageCreature | EnergyUse::DamageCreatureOrPlaneswalker => Effect::DealDamage {
            to: TargetRef::Target(0),
            amount: Amount::Fixed(n),
            by: DamageBy::This,
        },
        EnergyUse::Weaken => {
            let change = -i32::try_from(n).unwrap_or(i32::MAX);
            Effect::Apply {
                what: ObjRef::Target(0),
                effects: vec![ContinuousEffect::ModifyPT(change, change)],
                until_end_of_turn: true,
            }
        }
        EnergyUse::Grow => Effect::PutCounters {
            what: ObjRef::This,
            kind: CounterKind::PlusOne,
            count: Amount::Fixed(n),
        },
    })
}
