//! Checks and shared bindings that need the complete list of targets.

use super::super::{Chain, Tx};
use card_model::{
    Amount, CardType, Condition, ContinuousEffect, Effect, ObjRef, PlayerRef, TargetFilter,
};

/// CR 608.2b–c. Bind both instructions to one repeated slot,
/// so the engine untaps the entire set before one layer timestamp.
fn untap_land_group(chain: &mut Chain) {
    let [group] = chain.groups.as_mut_slice() else {
        return;
    };
    if group.first != 0
        || group.min != 0
        || group.count < 2
        || group.variable.is_some()
        || group.pair.is_some()
        || group.division.is_some()
        || group.one_graveyard
        || chain.referenced_group.is_some()
        || !chain.refers_to_targets.get()
        || chain.targets.len() != usize::from(group.count)
    {
        return;
    }
    let TargetFilter::Permanent(filters) = &chain.targets[0] else {
        return;
    };
    if !matches!(filters.as_slice(), [s] if s.types == [CardType::Land])
        || !chain.targets.iter().all(|f| *f == chain.targets[0])
    {
        return;
    }
    let [
        Effect::Together(untaps),
        Effect::Apply {
            what: ObjRef::Target(slot),
            effects,
            until_end_of_turn,
        },
    ] = chain.effects.as_slice()
    else {
        return;
    };
    // Targeted initially refers to the last printed slot. Only
    // rebind it if the untaps cover the entire group once each.
    if *slot != group.count - 1
        || untaps.len() != chain.targets.len()
        || !untaps.iter().enumerate().all(|(i, e)| {
            matches!(e, Effect::Untap { what: ObjRef::Target(slot) } if usize::from(*slot) == i)
        })
    {
        return;
    }
    let animation = Effect::Apply {
        what: ObjRef::Target(0),
        effects: effects.clone(),
        until_end_of_turn: *until_end_of_turn,
    };
    if animation.creature_animation().is_none() {
        return;
    }
    group.variable = Some(card_model::VariableTargets::UpToFixed(group.count));
    group.count = 1;
    chain.targets.truncate(1);
    chain.effects = vec![
        Effect::EachTarget(Box::new(untaps[0].clone())),
        Effect::EachTarget(Box::new(animation)),
    ];
    chain.refers_to_targets.set(false);
}

/// D-2816. CR 509.1b, 608.2b, 611.2c. An evasion rule and
/// a subsequent trigger grant share one complete group. Retain
/// separate effects so a later ability loss leaves the rule intact.
fn evasion_and_trigger_group(chain: &mut Chain, granted: &[card_model::AbilityDef]) {
    use card_model::{AbilityDef, Affected, CombatRule, VariableTargets};
    let [group] = chain.groups.as_slice() else {
        return;
    };
    if group.variable != Some(VariableTargets::ExactlyX)
        || group.first != 0
        || group.count != 1
        || group.division.is_some()
        || group.pair.is_some()
        || group.one_graveyard
        || chain.targets != [TargetFilter::Creature]
        || chain.referenced_group.is_some()
        || !chain.refers_to_targets.get()
    {
        return;
    }
    let [Effect::EachTarget(rule), change] = chain.effects.as_mut_slice() else {
        return;
    };
    if let Effect::Lasting {
        about: Some(ObjRef::Target(0)),
        abilities,
        until_end_of_turn: true,
        ..
    } = rule.as_ref()
        && let [block] = abilities.as_slice()
        && matches!(
            granted.get(usize::from(*block)),
            Some(AbilityDef::CombatRule {
                affected: Affected::Remembered,
                rule: CombatRule::CantBeBlocked { by: None }
            })
        )
        && let Effect::Apply {
            what: ObjRef::Target(0),
            effects,
            until_end_of_turn: true,
        } = change
        && let [ContinuousEffect::GrantAbilities(list)] = effects.as_slice()
        && let [trigger] = list.as_slice()
        && matches!(
            granted.get(usize::from(*trigger)),
            Some(AbilityDef::Triggered { .. })
        )
    {
        *change = Effect::EachTarget(Box::new(change.clone()));
        chain.refers_to_targets.set(false);
    }
}

impl<'a> Tx<'a> {
    /// A bad link can still leave meaningful target diagnostics.
    pub(super) fn check_chain_targets(&mut self, chain: &mut Chain, mut ok: bool) -> Option<()> {
        // D-291. Two payment checks within one damage instruction.
        // A single event if both pass. Never apply this encoding to
        // overlapping groups, which could hit one recipient twice.
        if let [
            Effect::If {
                test: Condition::ManaSpent { paid: true, .. },
                then: left,
            },
            Effect::If {
                test: Condition::ManaSpent { paid: true, .. },
                then: right,
            },
        ] = chain.effects.as_slice()
            && let (Effect::DamageEach { each: a, .. }, Effect::DamageEach { each: b, .. }) =
                (left.as_ref(), right.as_ref())
        {
            let disjoint = a.not_keywords.iter().any(|k| b.keywords.contains(k))
                || b.not_keywords.iter().any(|k| a.keywords.contains(k));
            let oracle = self.face.oracle.as_deref().unwrap_or("");
            if !disjoint
                || !oracle.contains(" was spent to cast this spell and ")
                || oracle.matches(" deals ").count() != 1
            {
                self.block("condition:ambiguous damage groups");
                return None;
            }
            let hits = std::mem::take(&mut chain.effects);
            chain.effects.push(Effect::Together(hits));
        }
        // D-1409. “Those players” after milling means this
        // whole group, even players with empty libraries.
        if chain.refers_to_targets.get()
            && chain.referenced_group.is_none()
            && matches!(
                chain.targets.as_slice(),
                [TargetFilter::Player | TargetFilter::Opponent]
            )
            && chain.groups.first().and_then(|g| g.variable)
                == Some(card_model::VariableTargets::AnyNumber)
            && let [
                Effect::EachTarget(mill),
                loss @ Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(1..),
                },
            ] = chain.effects.as_mut_slice()
            && matches!(
                mill.as_ref(),
                Effect::Mill {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(1..)
                }
            )
        {
            *loss = Effect::EachTarget(Box::new(loss.clone()));
            chain.refers_to_targets.set(false);
        }
        // D-734. Reuse the entire player group for a subsequent
        // sacrifice, keeping any controller rewards outside the group.
        if chain.refers_to_targets.get()
            && chain.referenced_group.is_none()
            && matches!(
                chain.targets.as_slice(),
                [TargetFilter::Player | TargetFilter::Opponent]
            )
            && chain.groups.first().and_then(|g| g.variable)
                == Some(card_model::VariableTargets::AnyNumber)
            && let [
                Effect::EachTarget(loss),
                sacrifice @ Effect::Sacrifice {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(_),
                    ..
                },
                tail @ ..,
            ] = chain.effects.as_mut_slice()
            && matches!(
                loss.as_ref(),
                Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(_)
                }
            )
            && tail.iter().all(|e| {
                matches!(
                    e,
                    Effect::AddMana {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(_),
                        ..
                    } | Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(_)
                    }
                )
            })
        {
            *sacrifice = Effect::EachTarget(Box::new(sacrifice.clone()));
            chain.refers_to_targets.set(false);
        }
        untap_land_group(chain);
        evasion_and_trigger_group(chain, &self.granted);
        // `Defined$ Targeted` means every target of the chain; with exactly one target slot
        // that is unambiguous.
        if chain.groups.iter().any(|g| g.variable.is_some())
            && (chain.targets.len() != 1
                || chain.refers_to_targets.get()
                || chain.referenced_group.is_some())
        {
            self.block("targets:variable group with other target references");
            ok = false;
        }
        if (chain.refers_to_targets.get() && chain.targets.len() != 1)
            || chain
                .referenced_group
                .is_some_and(|n| n != chain.targets.len())
        {
            self.block("defined:Targeted-with-several-targets");
            ok = false;
        }
        if !ok {
            return None;
        }

        Some(())
    }
}
