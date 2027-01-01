//! Target relationships, alternative text and references to costs and zones.

use super::{AbilityCheck, Origin, Slot};
use crate::rules::Rules;
use crate::validation::costs::mana_sacrifice_value;
use crate::validation::face::{CastingCosts, FaceFacts, Grants};
use crate::validation::links::{
    delayed_aura_choice, delayed_aura_return, discard_shortfall, discarded_card_types,
    hidden_delayed_return, hidden_hand_return,
};
use crate::validation::targets::{per_player_misplaced, resolving_selectors};
use card_model as cm;
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardType, Cost, Effect, Layout, Mode, ObjRef,
    PlayerRef, Replaces, TargetFilter, TargetRef, Trigger, Who,
};

impl AbilityCheck<'_> {
    pub(super) fn targets(&self, changed_text: bool, p: &mut Vec<String>) -> bool {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts {
            c,
            land,
            instant_or_sorcery,
            ..
        } = self.face.facts;
        let CastingCosts { card_has_x, .. } = self.face.costs;
        let Grants {
            delayed_amount,
            every_time,
            reflexive,
            ..
        } = &self.face.grants;
        // D-202, D-213. Relationships require a battlefield target
        // or resolving instruction. TriggeringPlayer (checked below)
        // also covers ControlledByTriggeringPlayer and hand counts.
        let combat = rules.count(|item| {
            matches!(
                item,
                cm::Selector {
                    combat_relation: Some(_),
                    ..
                }
            )
        });
        if combat > 0 {
            let allowed: usize = match a {
                // D-1084. Current attacks are available to a continuous
                // effect on the battlefield. No event bindings exist here.
                AbilityDef::Static {
                    affected: card_model::Affected::All(s),
                    ..
                } if s.combat_relation == Some(card_model::CombatRelation::AttackingOpponent) => 1,
                AbilityDef::Static {
                    affected: cm::Affected::All(s),
                    ..
                } if s.combat_relation == Some(cm::CombatRelation::AttackingEnchantedPlayer)
                    && !granted
                    && matches!(
                        c.enchant(),
                        Some(TargetFilter::Player | TargetFilter::Opponent)
                    ) =>
                {
                    1
                }
                AbilityDef::Gift { promised: b, .. }
                | AbilityDef::KickedSpell(b)
                | AbilityDef::Spell(b)
                | AbilityDef::Activated { body: b, .. }
                | AbilityDef::Triggered { body: b, .. } => b
                    .modes()
                    .iter()
                    .map(|m| {
                        let targeted = m
                            .targets
                            .iter()
                            .flat_map(|t| match t {
                                TargetFilter::Permanent(v)
                                | TargetFilter::PlayerOr(v)
                                | TargetFilter::OpponentOr(v) => v.as_slice(),
                                _ => &[],
                            })
                            .filter(|s| s.combat_relation.is_some())
                            .count();
                        targeted + resolving_selectors(&m.effect, true)
                    })
                    .sum(),
                _ => 0,
            };
            // Ninjutsu and sneak test the unblocked status of
            // one payment candidate. Check the exact shape below.
            let returns_attacker = a.is_ninjutsu()
                || matches!(
                    a,
                    AbilityDef::AlternativeCost(card_model::AltCost {
                        kind: card_model::AltKind::Sneak,
                        ..
                    })
                );
            let required = matches!(a, AbilityDef::Triggered {
                when: Trigger::Damage { by: Some(card_model::ObjFilter::Matching(s)), combat:Some(true), .. }, ..
            } if s.combat_relation == Some(card_model::CombatRelation::RequiredToAttack));
            // D-2559. The event must bind a single declared attacker.
            // The declaring controller and the trigger's controller may differ.
            let attacking = match a {
                AbilityDef::Triggered { when, body, .. }
                    if when.events().iter().all(|event| {
                        matches!(
                            event,
                            Trigger::Attacks(_)
                                | Trigger::AttacksAlone(_)
                                | Trigger::AttacksWhen { .. }
                        )
                    }) =>
                {
                    body.modes()
                        .iter()
                        .map(|m| {
                            Rules::of(&m.effect).count(|a| {
                                matches!(
                                    a,
                                    Amount::TriggeringMatches { matches, departed: false }
                                        if matches.as_slice() == [cm::Selector::attacking_an_opponent()]
                                )
                            })
                        })
                        .sum()
                }
                _ => 0,
            };
            if combat != allowed + usize::from(returns_attacker) + usize::from(required) + attacking
            {
                p.push(
                    self.slot
                        .at("combat relation outside a supported battlefield context".into()),
                );
            }
            let attack_event = match a {
                AbilityDef::Triggered { when, .. } => when.events().iter().all(|t| {
                    matches!(
                        t,
                        Trigger::Attacks(_)
                            | Trigger::AttacksAlone(_)
                            | Trigger::AttacksWhen { .. }
                            | Trigger::BecomesBlocked(_)
                            | Trigger::Unblocked(_)
                    )
                }),
                _ => false,
            };
            // D-2310. The same defender survives on the separate
            // trigger raised by the attack's optional discard.
            let after_discard = granted && reflexive.contains(&i) && combat == 1
                && rules.has(|item|matches!(item,cm::CombatRelation::ControlledByDefender))
                && c.abilities.iter().any(|parent| {
                    let AbilityDef::Triggered {
                        when: Trigger::Attacks(card_model::ObjFilter::This),
                        body: Body::Effect(Mode { effect:Effect::May(yes),targets,groups }),..
                    } = parent else { return false; };
                    targets.is_empty() && groups.is_empty()
                        && matches!(yes.as_ref(), Effect::Seq(steps) if matches!(steps.as_slice(),
                            [Effect::Note(discard), Effect::If {
                                test:card_model::Condition::Compare { amount:Amount::Noted(cards),
                                    cmp:card_model::Cmp::AtLeast, n:1 }, then
                            }] if cards.is_empty()
                                && matches!(discard.as_ref(), Effect::Discard {who:PlayerRef::You,
                                    amount:Amount::Fixed(1),by:card_model::Picker::Owner,
                                    shown:card_model::HandShown::No,cards,unless
                                } if cards.is_empty() && unless.is_empty())
                                && matches!(then.as_ref(), Effect::DelayedTrigger{
                                    ability,window:card_model::DelayWindow::Reflexive,
                                    amount:None, player:None, objects:None, every_time:false, one:false,
                                } if usize::from(*ability)==i)))
                });
            if !attack_event
                && !after_discard
                && (rules.has(|item| matches!(item, cm::CombatRelation::ControlledByDefender))
                    || rules
                        .has(|item| matches!(item, cm::CombatRelation::BlockingTriggeredAttacker))
                    || rules.has(|item| matches!(item, cm::CombatRelation::OtherAttackingOpponent)))
            {
                p.push(
                    self.slot
                        .at("combat relation needs a triggering attack".into()),
                );
            }
        }
        // "Those cards" (D-069) are known only to the resolving effect that noted them: a
        // selector may ask about them only where that effect filters with it itself.
        let asked = rules.count(|item| matches!(item, cm::Selector { noted: Some(_), .. }));
        let allowed: usize = match a {
            AbilityDef::Gift { promised: b, .. }
            | AbilityDef::KickedSpell(b)
            | AbilityDef::Spell(b)
            | AbilityDef::Activated { body: b, .. }
            | AbilityDef::Triggered { body: b, .. } => b
                .modes()
                .iter()
                .map(|m| resolving_selectors(&m.effect, false))
                .sum(),
            _ => 0,
        };
        if asked != allowed {
            p.push(
                self.slot
                    .at("\"those cards\" asked about outside the effect that knows them".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Cost {
                    discard_another: true,
                    ..
                }
            )
        }) && !matches!(a, AbilityDef::AlternativeCost(card_model::AltCost{kind:card_model::AltKind::Rather,cost,..})
                if !granted && cost.discard.as_ref().is_some_and(|d|d.count==1)
                && *cost==(Cost{mana:cost.mana.clone(),discard:cost.discard.clone(),discard_another:true,..Cost::default()}))
        {
            p.push(self.slot.at(
                "a second unrestricted discard requires a single matching alternative-cost discard"
                    .into(),
            ));
        }
        // CR 702.96, 702.148. The alternate body is also the resolving spell's effect.
        let resolving = changed_text
            || matches!(
                a,
                AbilityDef::Gift { .. }
                    | AbilityDef::KickedSpell(_)
                    | AbilityDef::Spell(_)
                    | AbilityDef::Activated { .. }
                    | AbilityDef::Triggered { .. }
            );
        if !resolving
            && (rules.noted_references() > 0
                || rules.has(|item| matches!(item, cm::Effect::Note(..))))
        {
            p.push(
                self.slot
                    .at("\"those cards\" outside a resolving effect".into()),
            );
        }
        // CR 608.2h. Only a direct roll after one sacrifice per
        // player can use this controller's last toughness. No intervening
        // instruction may overwrite the group of remembered cards.
        let toughness = rules.count(|item| matches!(item, Amount::YourSacrificedToughness));
        if toughness > 0
            && !(toughness == 1
                && matches!(a, AbilityDef::Spell(Body::Effect(Mode{effect:Effect::Seq(v),..}))
                if matches!(v.as_slice(),[Effect::Note(first), Effect::RollDice(roll)]
                    if roll.modifier == Amount::YourSacrificedToughness
                    && matches!(first.as_ref(),Effect::Sacrifice {
                        who: PlayerRef::Each | PlayerRef::You,
                        amount: Amount::Fixed(1),
                        what,
                    } if what.types==[CardType::Creature]))))
        {
            p.push(self.slot.at("sacrificed toughness needs a roll immediately after the noted creature sacrifices".into()));
        }
        // D-115: an amount counted for each player only where an instruction is done to or by
        // players.
        let misplaced = match a {
            AbilityDef::Gift { promised: b, .. }
            | AbilityDef::KickedSpell(b)
            | AbilityDef::Spell(b)
            | AbilityDef::Activated { body: b, .. }
            | AbilityDef::Triggered { body: b, .. } => {
                b.modes().iter().any(|m| per_player_misplaced(&m.effect))
            }
            _ => rules.uses_per_player(),
        };
        if misplaced {
            p.push(
                self.slot.at(
                    "an amount counted for each player outside an instruction for players".into(),
                ),
            );
        }
        // D-190. A battlefield source sacrificed to pay has its
        // characteristics captured on the stack object (CR 608.2h).
        // Keep unrelated zones and look-back triggers out of scope.
        if rules.has(|item| {
            matches!(
                item,
                cm::Amount::CountersOnThis(..) | cm::Amount::AllCountersOnThis
            )
        }) {
            let gone = match a {
                AbilityDef::Activated { cost, from, .. } => {
                    (cost.sacrifice_self && *from != ActivationZone::Battlefield)
                        || cost.exile_self
                        || cost.exiles_or_returns_source()
                }
                AbilityDef::Triggered { when, .. } => when.events().iter().any(|t| {
                    matches!(
                        t,
                        card_model::Trigger::Dies(card_model::ObjFilter::This)
                            | Trigger::DiesWithCounters {
                                what: card_model::ObjFilter::This,
                                ..
                            }
                            | card_model::Trigger::Leaves(card_model::ObjFilter::This)
                    )
                }),
                AbilityDef::Gift { .. } | AbilityDef::KickedSpell(_) | AbilityDef::Spell(_) => true,
                _ => false,
            };
            if gone {
                p.push(
                    self.slot
                        .at("counters on a source that is gone by then".into()),
                );
            }
        }
        if matches!(a, AbilityDef::Triggered { when: card_model::Trigger::ExertedByThisCost, .. })
            && !(granted && c.abilities.iter().any(|a|matches!(a, AbilityDef::Exert { trigger: Some(link), .. } if usize::from(*link)==i)))
        {
            p.push(self.slot.at("unlinked exert trigger".into()));
        }
        if (rules.has(|item| matches!(item, cm::Trigger::Miracle))
            || rules.has(|item| matches!(item, cm::Effect::Miracle)))
            && !(granted
                && c.abilities
                    .iter()
                    .chain(&c.granted)
                    .any(|a| a.miracle_trigger_index().map(usize::from) == Some(i)))
        {
            p.push(self.slot.at("miracle trigger outside miracle".into()));
        }
        if rules.has(|item|matches!(item,cm::PlaySource::DelayedExiledCopy))
            && !(granted && every_time.contains(&i)
                && matches!(a, AbilityDef::Triggered{
                    when:card_model::Trigger::Damage{combat:Some(true), to:card_model::DamageTo::Player(card_model::Who::Any),per:card_model::DamagePer::Each,..},
                    body:Body::Effect(Mode{targets,groups,effect:card_model::Effect::PlayNow{from:card_model::PlaySource::DelayedExiledCopy,..}}),
                    intervening_if:None,once_each_turn:false,
                } if targets.is_empty()&&groups.is_empty())
                && c.abilities.iter().any(|a| matches!(a,AbilityDef::Spell(Body::Effect(Mode{
                    targets,effect:card_model::Effect::Seq(steps),..
                })) if matches!(targets.as_slice(),[card_model::TargetFilter::CardInGraveyard{whose:card_model::Who::You,..}])
                    && matches!(steps.as_slice(),[card_model::Effect::Note(moved),card_model::Effect::ApplyAll{..},card_model::Effect::DelayedTrigger{
                        ability,window:card_model::DelayWindow::ThisTurn,objects:Some(card_model::ObjRef::Noted),
                        one:true,every_time:true,player:None,amount:None
                    }] if usize::from(*ability)==i && matches!(moved.as_ref(),card_model::Effect::Exile{what:card_model::ObjRef::Target(0)})))))
        {
            p.push(self.slot.at("a recurring card copy must remember the spell's exiled target".into()));
        }
        if rules.has(|item| matches!(item, cm::PlaySource::EncodedCopy))
            && !(granted
                && c.abilities
                    .iter()
                    .any(|a| matches!(a,AbilityDef::Cipher{trigger} if usize::from(*trigger)==i)))
        {
            p.push(
                self.slot
                    .at("a cipher trigger needs its encoded card".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::PlaySource::ParadigmCopy))
            && !(granted
                && c.abilities
                    .iter()
                    .any(|a| matches!(a,AbilityDef::Paradigm{trigger} if usize::from(*trigger)==i)))
        {
            p.push(
                self.slot
                    .at("the recurring copy requires its paradigm spell".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::VariableTargets::TotalManaValue {
                    limit: cm::TargetManaLimit::EntryX,
                    ..
                }
            )
        }) && !(card_has_x
            && !granted
            && !instant_or_sorcery
            && matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Enters(
                        card_model::ObjFilter::This | card_model::ObjFilter::ThisMatching(_)
                    ) | Trigger::EntersKicked(_),
                    ..
                }
            ))
        {
            p.push(
                self.slot
                    .at("an entry mana value limit needs the permanent's own X".into()),
            );
        }
        // D-1343. An entering permanent knows how many times its
        // spell was kicked, even if the permanent leaves in response.
        let kicked_return = !granted
            && matches!(a,AbilityDef::Triggered{
            when:Trigger::Enters(card_model::ObjFilter::This),
            body:Body::Effect(mode),..
        } if mode.variable_targets()==Some(card_model::VariableTargets::UpToTriggeringAmount)
            && matches!(mode.targets.as_slice(),[TargetFilter::CardInGraveyard{whose:Who::You,..}])
            && matches!(&mode.effect,Effect::EachTarget(e) if matches!(e.as_ref(),
                Effect::ReturnToBattlefield{what:card_model::ObjRef::Target(0)})))
            && c.abilities.iter().any(|a| {
                matches!(
                    a,
                    AbilityDef::OptionalCost {
                        kind: card_model::OptionalCostKind::Multikicker(0),
                        ..
                    }
                )
            });
        if rules.has(|item| matches!(item, cm::VariableTargets::UpToOpponentCount))
            && !matches!(a, AbilityDef::Triggered {body:Body::Effect(mode),..}
                if mode.variable_targets()==Some(card_model::VariableTargets::UpToOpponentCount)
                && matches!(mode.targets.as_slice(),[TargetFilter::CardInGraveyard{whose:Who::You,..}])
                && matches!(&mode.effect, Effect::EachTarget(inner) if matches!(inner.as_ref(),
                    Effect::ReturnToBattlefield{what:card_model::ObjRef::Target(0)})))
        {
            p.push(
                self.slot
                    .at("opponent count needs a triggered return from your graveyard".into()),
            );
        }
        if (rules.has(|item| matches!(item, cm::VariableTargets::UpToTriggeringAmount))
            || rules.has(|item| {
                matches!(
                    item,
                    cm::VariableTargets::TotalManaValue {
                        limit: cm::TargetManaLimit::TriggeringAmount,
                        ..
                    }
                )
            }))
            && !kicked_return
            && !matches!(a, AbilityDef::Triggered{
                when: Trigger::Damage{to:card_model::DamageTo::Player(_),
                    per:card_model::DamagePer::Each | card_model::DamagePer::Recipient,..},
                body:Body::Effect(mode),..
            } if !granted && mode.damage_exile_counter().is_some())
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Scry, body:Body::Effect(mode), ..
            } if !granted && mode.variable_targets()==Some(card_model::VariableTargets::UpToTriggeringAmount)
                && matches!(&mode.effect, Effect::EachTarget(e) if matches!((mode.targets.as_slice(), e.as_ref()),
                    ([TargetFilter::Permanent(_)], Effect::Tap { what:card_model::ObjRef::Target(0) })
                    | ([TargetFilter::Creature], Effect::PutCounters { what:card_model::ObjRef::Target(0),count:card_model::Amount::Fixed(_),.. }))))
            && !(granted && delayed_amount.contains(&i) && reflexive.contains(&i))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Milled { group: card_model::MillGroup::Batch, .. }, ..
            } if !rules.has(|item|matches!(item,cm::VariableTargets::TotalManaValue{ limit:cm::TargetManaLimit::TriggeringAmount, ..})))
        {
            p.push(self.slot.at(
                "a target limit based on the trigger requires a reflexive trigger with an amount"
                    .into(),
            ));
        }
        if (rules.has(|item| matches!(item, cm::Trigger::Madness))
            || rules.has(|item| matches!(item, cm::Effect::Madness)))
            && !(granted
                && c.abilities
                    .iter()
                    .any(|a| a.madness_trigger_index().map(usize::from) == Some(i)))
        {
            p.push(self.slot.at("madness trigger outside madness".into()));
        }
        if (rules.has(|item|matches!(item,cm::Effect::WarpExile { .. })) || rules.has(|item|matches!(item,cm::PlayerRule::PlayWarped)))
            && !(granted && c.abilities.iter().chain(&c.granted).any(|a|matches!(a,AbilityDef::AlternativeCost(alt)
                if matches!(alt.kind,card_model::AltKind::Warp{end,permission} if usize::from(end)==i || usize::from(permission)==i)))) {
            p.push(self.slot.at("warp trigger or permission outside warp".into()));
        }
        // D-1763. Printed exile triggers also use the ordinary
        // time counter removal, with its own intervening condition.
        if rules.has(|item| matches!(item, cm::Trigger::WhileSuspended(..))) {
            if granted
                || !c
                    .abilities
                    .iter()
                    .any(|x| matches!(x, AbilityDef::Suspend { .. }))
                || !matches!(a,AbilityDef::Triggered{when:Trigger::WhileSuspended(e),..} if *a==e.trigger())
            {
                p.push(self.slot.at(
                    "a suspended counter trigger needs suspend and its linked instruction".into(),
                ));
            }
        } else if (rules.has(|item| matches!(item, cm::Trigger::Suspend { .. }))
            || rules.has(|item| matches!(item, cm::Effect::Suspend { .. })))
            && !(granted
                && c.abilities.iter().any(|printed| {
                    matches!(printed,AbilityDef::Suspend {upkeep,last,..}
                    if usize::from(*upkeep)==i || usize::from(*last)==i)
                }))
        {
            p.push(self.slot.at("suspend trigger outside suspend".into()));
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::ExileForCast(
                    cm::ExileForCast::DamagedPlayer
                        | cm::ExileForCast::DamagedPlayerNonlandForLife { .. }
                )
            )
        }) && !matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Damage {
                    to: card_model::DamageTo::Player(_),
                    ..
                },
                ..
            }
        ) {
            p.push(
                self.slot
                    .at("the damaged player's library needs a player damage trigger".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::ExileForCast(cm::ExileForCast::LowerLegendary)
            )
        }) && !matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Cast { .. },
                ..
            }
        ) {
            p.push(
                self.slot
                    .at("a lesser mana value needs a triggering spell".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::LibraryCast(cm::LibraryCast::Ripple(..))))
            && (a.ripple_count().is_none()
                || if granted {
                    !c.abilities.iter().any(|printed| {
                        printed
                            .ripple_grant()
                            .is_some_and(|id| usize::from(id) == i)
                    })
                } else {
                    land
                })
        {
            p.push(
                self.slot
                    .at("ripple must be an optional reveal when this spell is cast".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::NextCascade { .. } | cm::Effect::NextCascadeAndMayPlaneswalk { .. }
            )
        }) && !a.next_cascade_trigger().is_some_and(|trigger| {
            c.granted.get(usize::from(trigger)) == Some(&card_model::cascade())
        }) {
            p.push(self.slot.at(
                "the next cascade grant needs a valid recipient and its own cascade trigger".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Effect::Cascade))
            && (*a != card_model::cascade()
                || if granted {
                    !c.abilities.iter().any(|printed| {
                        printed
                            .cascade_grants()
                            .is_some_and(|(_, ids)| ids.iter().any(|&id| usize::from(id) == i))
                    }) && !c
                        .abilities
                        .iter()
                        .chain(&c.granted)
                        .any(|grant| grant.next_cascade_trigger().map(usize::from) == Some(i))
                } else {
                    land
                })
        {
            p.push(
                self.slot
                    .at("cascade must trigger when this spell is cast".into()),
            );
        }
        // D-779. Exactly one chosen discard as a cost for
        // this spell or activation, distinct from all mana costs.
        if rules.has(|item| matches!(item, cm::Amount::PaidDiscard(..))) {
            let single = |cost: &Cost| {
                cost.discard.as_ref().is_some_and(|d| d.count == 1)
                    && !cost.discard_random
                    && !cost.discard_hand
                    && !cost.discard_self
                    && cost.choice_x.is_none()
            };
            let paid = match a {
                AbilityDef::Activated { cost, .. } => single(cost),
                AbilityDef::Spell(_) => c
                    .abilities
                    .iter()
                    .any(|a| matches!(a,AbilityDef::AdditionalCost(cost) if single(cost))),
                _ => false,
            };
            if !paid || rules.has(|item| matches!(item, cm::Effect::Pay { .. })) {
                p.push(
                    self.slot
                        .at("a discarded card test requires one chosen discard as a cost".into()),
                );
            }
        }
        kicked_return
    }

    pub(super) fn payment_and_zone_references(
        &self,
        origin: &Origin,
        changed_text: bool,
        p: &mut Vec<String>,
    ) {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts {
            c,
            back,

            instant_or_sorcery,
            ..
        } = self.face.facts;
        let Origin { carried, .. } = *origin;
        // D-2801. Reserve the ability's payment count for this
        // activation. No unrelated cost can supply it.
        let removals = rules.count(|c: &cm::Cost| c.remove_all_counters.is_some());
        let reads_removed = rules.has(|item| matches!(item, cm::Amount::PaidCounterGroups(_)));
        if (removals > 0 || reads_removed)
            && !(removals == 1
                && reads_removed
                && !granted
                && matches!(a,AbilityDef::Activated{cost,from:ActivationZone::Battlefield,body:Body::Effect(_),..}
                if cost.remove_all_counters.is_some_and(|kind|kind!=cm::CounterKind::LOYALTY)
                && *cost==(Cost{mana:cost.mana.clone(),tap:cost.tap,remove_all_counters:cost.remove_all_counters,..Cost::default()})
                && !cost.mana.as_ref().is_some_and(cm::ManaCost::has_x))
                && !rules.has(|item| matches!(item, cm::Effect::Pay { .. })))
        {
            p.push(self.slot.at("counting removed counters requires one battlefield activation removing all counters of one kind".into()));
        }
        // D-164: the objects sacrificed for this cost. A payment offered
        // on resolution has a paid branch of its own. No earlier instruction
        // or unpaid branch can refer to that payment.
        let reads_sacrifice = |rules: &Rules<'_>| {
            rules.count(|item| matches!(item, cm::Amount::SacrificedPower))
                + rules.count(|item| matches!(item, cm::Amount::PaidSacrifice(..)))
        };
        let reads = reads_sacrifice(rules);
        if reads > 0 {
            let sacrifices = |cost: &Cost| {
                cost.paired_sacrifice.is_none() && (cost.sacrifice_self || cost.sacrifice.is_some())
            };
            let paid = match a {
                AbilityDef::Mana { cost, produce, .. } => {
                    reads == 1 && mana_sacrifice_value(cost, produce)
                }
                // D-2512. The only read is before the optional X payment.
                // It belongs to the activation's cost, not the later payer.
                AbilityDef::Activated {
                    cost,
                    body:
                        Body::Effect(Mode {
                            effect: Effect::Seq(parts),
                            ..
                        }),
                    ..
                } if matches!(parts.as_slice(),[Effect::SetX(card_model::Amount::SacrificedPower),Effect::Pay{who:PlayerRef::ControllerOf(0),cost:price,paid,unpaid}]
                        if matches!(paid.as_ref(),Effect::Seq(v) if v.is_empty())
                            && matches!(unpaid.as_ref(),Effect::Counter{what: TargetRef::Target(0)})
                            && *price == Cost{mana:Some(card_model::ManaCost{symbols:vec![card_model::ManaSymbol::X]}),..Default::default()}) =>
                {
                    cost.sacrifice_self
                        && cost.sacrifice.is_none()
                        && cost.paired_sacrifice.is_none()
                }
                AbilityDef::Activated { cost, .. } => {
                    sacrifices(cost) && !rules.has(|item| matches!(item, cm::Effect::Pay { .. }))
                }
                AbilityDef::Gift { .. } | AbilityDef::KickedSpell(_) | AbilityDef::Spell(_) => {
                    !rules.has(|item| matches!(item, cm::Effect::Pay { .. }))
                        && c.abilities.iter().any(
                            |x| matches!(x, AbilityDef::AdditionalCost(cost) if sacrifices(cost)),
                        )
                }
                AbilityDef::Triggered {
                    body:
                        Body::Effect(Mode {
                            effect:
                                Effect::Pay {
                                    who: PlayerRef::You,
                                    cost,
                                    paid,
                                    ..
                                },
                            ..
                        }),
                    ..
                } => {
                    sacrifices(cost)
                        && reads_sacrifice(&Rules::of(paid)) == reads
                        && !Rules::of(paid).has(|item| matches!(item, cm::Effect::Pay { .. }))
                }
                _ => false,
            };
            if !paid {
                p.push(
                    self.slot
                        .at("a sacrifice amount needs a single applicable sacrifice cost".into()),
                );
            }
        }
        if rules.has(|item| matches!(item, cm::Effect::ThisSpellToTransformed { .. }))
            && (granted
                || back.is_some()
                || c.layout != Layout::Transform
                || !instant_or_sorcery
                || !matches!(a, AbilityDef::Spell(Body::Effect(_)))
                || !c.faces.first().is_some_and(|f| {
                    !f.has_type(CardType::Instant) && !f.has_type(CardType::Sorcery)
                }))
        {
            p.push(
                self.slot
                    .at("a transformed spell return requires a permanent back face".into()),
            );
        }
        // Only an instant or sorcery spell's own effect says where the spell goes; "that
        // card" needs a permanent that left the battlefield.
        if !matches!(
            a,
            AbilityDef::Gift { .. } | AbilityDef::KickedSpell(_) | AbilityDef::Spell(_)
        ) && !changed_text
            && rules.moves_resolving_spell()
        {
            p.push(self.slot.at("ThisSpellTo outside a spell ability".into()));
        }
        if let AbilityDef::Triggered { when, body, .. } = a
            && body
                .modes()
                .iter()
                .any(|m| matches!(&m.effect,Effect::Pay{cost,..} if cost.exile_self))
            && !matches!(when, Trigger::CastWhileInGraveyard(_))
        {
            p.push(
                self.slot
                    .at("a graveyard exile payment needs the card's own cast watcher".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::GraveyardExile::DyingSource))
            && !matches!(a, AbilityDef::Triggered { when, .. } if when.events().iter().all(|t|
                    matches!(t, Trigger::Dies(card_model::ObjFilter::This))))
        {
            p.push(
                self.slot
                    .at("exiling the card that died needs its own death trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::AuraPlayer))
            && (granted
                || !matches!(a, AbilityDef::Triggered { .. })
                || !matches!(
                    c.enchant(),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ))
        {
            p.push(
                self.slot
                    .at("an enchanted player requires this player Aura's trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::AttackingEnchantedPlayer))
            && !matches!(a,AbilityDef::Triggered{when:Trigger::PlayerAttacksWhen{check,..},..}
                if **check==card_model::AttackCheck::AgainstEnchantedPlayer)
        {
            p.push(self.slot.at(
                "attacking opponents require a declaration against the enchanted player".into(),
            ));
        }
        if let AbilityDef::Triggered {
            when:
                Trigger::DiscardsMatching {
                    first: true,
                    who,
                    one_or_more,
                    types,
                    not_types,
                    subtypes,
                    other,
                },
            ..
        } = a
            && (*who != Who::You
                || !*one_or_more
                || *other
                || !types.is_empty()
                || !subtypes.is_empty()
                || !matches!(not_types.as_slice(), [] | [CardType::Land]))
        {
            p.push(
                self.slot
                    .at("first discard needs your whole group or nonlands".into()),
            );
        }
        // D-1596. Group identities must be public. Only the nonland
        // cards their owner discarded can be used by this permission.
        if let AbilityDef::Triggered {
            when,
            body: Body::Effect(mode),
            ..
        } = a
            && let Some(rule) = mode.exile_discard_rule()
            && (granted
                || !matches!(when, Trigger::DiscardsMatching {
                    who: Who::You, types, not_types, subtypes, other: false, one_or_more: true, first: false
                } if types.is_empty() && subtypes.is_empty() && not_types == &[CardType::Land])
                || c.granted.get(usize::from(rule)) != Some(&card_model::exiled_owner_cast()))
        {
            p.push(
                self.slot
                    .at("a discarded group needs its owner's nonland casting permission".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::ExileHandsFaceDown))
            && (granted || !hidden_hand_return(c, a))
        {
            p.push(
                self.slot.at(
                    "face-down hands need a draw and a matching next-end-step discard and return"
                        .into(),
                ),
            );
        }
        // D-447. Never feed a face-down card into effects that
        // would let the controller look at it or play it from exile.
        if rules.has(|item| matches!(item, cm::Effect::ExileTopFaceDown))
            && (granted || !hidden_delayed_return(c, a))
        {
            p.push(
                self.slot
                    .at("a face-down top card needs its own delayed return".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::ObjRef::DiscardedCard))
            && !(a.shuffles_discarded_source()
                && rules.count(|item| matches!(item, cm::ObjRef::DiscardedCard)) == 1)
            && !matches!(a, AbilityDef::Triggered {when, ..}
                if when.events().iter().all(|t|matches!(t,Trigger::Discards(Who::You)
                    | Trigger::DiscardsMatching {who:Who::You, one_or_more:false, ..})))
            && !matches!(a,AbilityDef::Triggered{
                when:Trigger::Discards(_) | Trigger::DiscardsMatching{one_or_more:false,..},
                body:Body::Effect(Mode{effect:Effect::PutInto{
                    what:ObjRef::DiscardedCard,to:card_model::CardDest::Exile,counters,..},..}),..
            }if !counters.is_empty())
        {
            p.push(
                self.slot.at(
                    "that discarded card needs a single discard by you or a marked exile".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::ObjRef::TriggeringCard)) {
            let left = match a {
                a if a.returns_graveyard_card()
                    || a.copies_graveyard_card()
                    || a.delays_sacrifice_or_arrival() =>
                {
                    true
                }
                AbilityDef::Triggered {
                    when,
                    body:
                        Body::Effect(Mode {
                            effect:
                                Effect::PutInto {
                                    what: ObjRef::TriggeringCard,
                                    to: card_model::CardDest::Battlefield { .. },
                                    controller: Some(PlayerRef::You),
                                    ..
                                },
                            ..
                        }),
                    ..
                } if when.your_graveyard_permanent() => true,
                AbilityDef::Triggered { when, .. } => when.events().iter().all(|t| {
                    matches!(
                        t,
                        Trigger::Dies(_)
                            | Trigger::RememberedToYourGraveyard
                            | Trigger::DiesWithCounters { .. }
                            | Trigger::Leaves(_)
                            | Trigger::Sacrifices { .. }
                    ) || t.watches_departure()
                        || t.died_or_exiled()
                }),
                _ => false,
            };
            if !left {
                p.push(self.slot.at(
                    "\"that card\" needs a departure or an individual graveyard arrival".into(),
                ));
            }
        }
        if (rules.has(|item| {
            matches!(
                item,
                cm::Effect::SacrificeDealerForKin | cm::Effect::ReturnOneDealer(_)
            )
        }) || rules.has(|item| matches!(item, cm::DamagePer::RecipientWithSources)))
            && !matches!(a,AbilityDef::Triggered {
                when:Trigger::Damage {
                    by:Some(card_model::ObjFilter::Matching(s)),to:card_model::DamageTo::Player(Who::Any),
                    combat:Some(true),per:card_model::DamagePer::RecipientWithSources,
                },
                body:Body::Effect(m),..
            } if s.controller==Who::You && m.targets.is_empty()
                && (m.effect==Effect::SacrificeDealerForKin
                    || matches!(&m.effect,Effect::ReturnOneDealer(paid)
                        if matches!(paid.as_ref(),Effect::Lasting {
                            abilities,about:None,until_end_of_turn:true,while_source:false,until_your_next_turn:false,
                            until_your_turn_begins:false,until_your_next_end_step:false,
                        } if matches!(abilities.as_slice(),[id] if matches!(c.granted.get(usize::from(*id)),
                            Some(AbilityDef::PlayerRule{who:Who::You,rule:cm::PlayerRule::LoyaltyTwice{this:true},only_if:None})))))
                    || matches!(&m.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[
                      Effect::PutCounters{what:ObjRef::Noted,..},Effect::Draw{who:PlayerRef::You,..}
                    ]))))
        {
            p.push(
                self.slot
                    .at("remembered combat dealers require one group per damaged player".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::DigUntil {
                    share_dying_creature_type: true,
                    ..
                }
            )
        }) && !matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Dies(_) | Trigger::DiesWithCounters { .. },
                ..
            }
        ) {
            p.push(
                self.slot.at(
                    "sharing the dying creature's type needs an individual death trigger".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, Effect::ReturnAuraOnTarget))
            && !(matches!(a, AbilityDef::Activated {
                from: ActivationZone::Graveyard,
                timing: cm::Timing::Sorcery,
                cost,
                body: Body::Effect(Mode { targets, groups, effect: Effect::ReturnAuraOnTarget }),
                ..
            } if cost.only_mana() && targets.as_slice()==[TargetFilter::Creature] && groups.is_empty())
                && !granted
                && c.has_type(CardType::Enchantment)
                && c.creature_types.iter().any(|s| s == "Aura")
                && c.abilities
                    .iter()
                    .any(|a| matches!(a, AbilityDef::Enchant(TargetFilter::Creature))))
        {
            p.push(
                self.slot.at(
                    "a targeted Aura return requires a graveyard activation targeting one creature"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::ReturnDepartedAura))
            && (!granted || !delayed_aura_return(c, i, a))
        {
            p.push(
                self.slot
                    .at("a delayed Aura return must follow its host's return".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::ObjRef::DepartedAura { .. })) {
            let host_left = match a {
                AbilityDef::Triggered { when, .. } => when.events().iter().all(|t| {
                    matches!(
                        t,
                        Trigger::Dies(f) | Trigger::Leaves(f) if f.requires_host()
                    )
                }),
                _ => false,
            };
            let linked = host_left || (granted && delayed_aura_choice(c, i, a));
            if !linked
                || !c
                    .abilities
                    .iter()
                    .any(|a| matches!(a, AbilityDef::Enchant(_)))
            {
                p.push(self.slot.at(
                    "an Aura return needs a trigger on the enchanted permanent leaving".into(),
                ));
            }
        }
        if (rules.has(|item| matches!(item, cm::TargetFilter::PlayerHitBySource))
            || rules.has(|item| matches!(item, cm::Effect::RestrictDamagedPlayer { .. })))
            && !matches!(a,AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(mode),..}
                if mode.targets==[TargetFilter::PlayerHitBySource]&&mode.groups.is_empty()
                    && matches!(mode.effect,Effect::RestrictDamagedPlayer{rule} if c.granted.get(rule as usize)==Some(&card_model::noncreature_cast_ban())))
        {
            p.push(self.slot.at("the damaged player's restriction requires a battlefield activation and noncreature casting rule".into()));
        }
        if let AbilityDef::PlayerRule {
            who,
            rule:
                card_model::PlayerRule::CantChangeLife {
                    enchanted: true, ..
                },
            ..
        } = a
            && (granted
                || *who != card_model::Who::Any
                || !matches!(
                    c.enchant(),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ))
        {
            p.push(
                self.slot
                    .at("enchanted life restriction requires a player Aura".into()),
            );
        }
        if let AbilityDef::Replacement {
            replaces:
                Replaces::Damage {
                    to: cm::DamageTo::EnchantedPlayer,
                    ..
                },
            with,
        } = a
            && (granted
                || !matches!(
                    c.enchant(),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                )
                || !matches!(with, cm::ReplaceWith::Scale(_)))
        {
            p.push(
                self.slot.at(
                    "a damage adjustment for the enchanted player requires a printed player Aura"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::DamageTo::PlayerWithMoreLands))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Damage {
                        to: card_model::DamageTo::PlayerWithMoreLands,
                        combat: Some(true),
                        per: card_model::DamagePer::Each,
                        ..
                    },
                    ..
                }
            )
        {
            p.push(self.slot.at(
                "a damage recipient with more lands requires an individual combat damage trigger"
                    .into(),
            ));
        }
        if (rules.has(|item| matches!(item, cm::Effect::BecomeCopyUntilYourTurn { .. }))
            || rules.has(|item| matches!(item, TargetFilter::CreatureOrGraveyardCreature)))
            && !matches!(a,AbilityDef::Triggered{
                when:Trigger::BeginningOf{step:cm::TriggerStep::PrecombatMain,whose:Who::You},
                body:Body::Effect(mode),..
            } if !granted && c.card_types.contains(&CardType::Creature)
                && c.supertypes.contains(&cm::Supertype::Legendary)
                && Mode::copy_creature_until_your_turn(&c.name,&c.creature_types).as_ref()==Some(mode))
        {
            p.push(self.slot.at("a next-turn creature copy needs the first main phase, one optional mixed target and matching name and types".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::BorrowOpponentCreatures { .. }))
            && !matches!(a,AbilityDef::Spell(Body::Effect(mode))
                if mode.targets == [TargetFilter::Opponent] && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::BorrowOpponentCreatures{attack,sacrifice}
                    if c.granted.get(attack as usize)==Some(&card_model::player_attack_restriction())
                        && c.granted.get(sacrifice as usize)==Some(&AbilityDef::CantSacrifice { equipped: false })))
        {
            p.push(self.slot.at("borrowing creatures requires one opponent and matching attack and sacrifice restrictions".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::AttackRolls { .. }))
            && !matches!(a,AbilityDef::Triggered{
            when:Trigger::BeginningOf{step:card_model::TriggerStep::BeginCombat,whose:card_model::Who::You},body:Body::Effect(mode),..
        } if mode.targets.is_empty() && mode.groups.is_empty()
            && matches!(mode.effect,Effect::AttackRolls{sides:1..,rule} if c.granted.get(rule as usize)==Some(&card_model::highest_roll_restriction())))
        {
            p.push(
                self.slot.at(
                    "a roll comparison needs the matching beginning-of-combat restriction".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::EachMayDrawWithRestriction { .. }))
            && !matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..}
                if mode.targets.is_empty() && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::EachMayDrawWithRestriction{rule} if c.granted.get(rule as usize)==Some(&card_model::draw_attack_restriction())))
        {
            p.push(
                self.slot
                    .at("optional draws need one matching attack restriction".into()),
            );
        }
        if (rules.has(|item| matches!(item, cm::Keyword::Protection(cm::Quality::Player(_))))
            || rules.has(|item| matches!(item, cm::PlayerRule::Protection(cm::Quality::Player(_)))))
            && !(carried && a == &card_model::chosen_player_protection())
        {
            p.push(
                self.slot
                    .at("only a lasting rule can supply a player's protection seat".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::PermanentChoice::CountersWithProtection { .. }))
            && !matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..}
                if mode.targets.is_empty() && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::EachMayChoose(card_model::PermanentChoice::CountersWithProtection{rule,..}) if c.granted.get(rule as usize)==Some(&card_model::chosen_player_protection())))
        {
            p.push(
                self.slot
                    .at("counter payments require one matching lasting protection rule".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::PermanentChoice::CountersWithAttackRestriction { .. }
            )
        }) && !matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..}
                if mode.targets.is_empty() && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::EachMayChoose(card_model::PermanentChoice::CountersWithAttackRestriction{rule,..}) if c.granted.get(rule as usize)==Some(&card_model::chosen_attack_restriction())))
        {
            p.push(
                self.slot.at(
                    "counter payments need an untargeted trigger and matching attack restriction"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::RestrictHighestLifeBlocks { .. }))
            && !matches!(a,AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(mode),..}
                if mode.targets==[TargetFilter::Creature]&&mode.groups.is_empty()
                    && matches!(mode.effect,Effect::RestrictHighestLifeBlocks{rule} if c.granted.get(rule as usize)==Some(&card_model::chosen_block_restriction())))
        {
            p.push(self.slot.at("the chosen player's block restriction requires a single creature target and matching rule".into()));
        }
        if rules.has(|item| matches!(item, cm::Trigger::CreatureAbilityTriggered { .. })) {
            let valid = if let AbilityDef::Triggered {
                when: Trigger::CreatureAbilityTriggered { entering, by },
                body: Body::Effect(mode),
                ..
            } = a
            {
                let threshold = match &mode.effect {
                    Effect::Seq(parts) => match parts.get(1) {
                        Some(Effect::If {
                            test:
                                card_model::Condition::Compare {
                                    amount: card_model::Amount::CountersOnThis(kind),
                                    n,
                                    ..
                                },
                            ..
                        }) if *n > 1 => Some((*kind, *n)),
                        _ => None,
                    },
                    _ => None,
                };
                !granted
                    && !instant_or_sorcery
                    && *a == card_model::copy_creature_trigger(*entering, *by, threshold)
            } else {
                false
            };
            if !valid {
                p.push(self.slot.at("a creature triggering its own ability requires an optional copy of that ability".into()));
            }
        }
        if rules.has(|item| matches!(item, cm::Trigger::BecomesUnattached))
            && !matches!(a, AbilityDef::Triggered{when:Trigger::BecomesUnattached,
                intervening_if:None,once_each_turn:false,body:Body::Effect(mode)}
                if !granted && c.creature_types.iter().any(|t|t=="Equipment") && mode.targets.is_empty() && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::Destroy{what:ObjRef::Triggering} | Effect::SacrificeIt{what:ObjRef::Triggering}))
        {
            p.push(
                self.slot
                    .at("becoming unattached requires Equipment acting on its former host".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Condition::RollBeatsDamageOrEquals(..)))
            && !matches!(a,AbilityDef::Triggered{
                when:Trigger::Damage {by:Some(card_model::ObjFilter::Host),to:card_model::DamageTo::Anything,
                    combat:Some(true),per:card_model::DamagePer::Source},
                body:Body::Effect(Mode{targets,groups,effect:Effect::RollDice(roll)}),..
            } if targets.is_empty() && groups.is_empty() && roll.count==1 && roll.sides>1
                && roll.rows.is_empty() && roll.otherwise.is_none() && !roll.choose
                && matches!(roll.then.as_deref(),Some(Effect::If{test:card_model::Condition::RollBeatsDamageOrEquals(critical),then})
                    if *critical==roll.sides && matches!(then.as_ref(),Effect::DoubleCounters{what:ObjRef::Triggering,kind:Some(_)})))
        {
            p.push(self.slot.at(
                "the die comparison requires one roll after combat damage by the attached creature"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Effect::NamedCombatLifeLoss { .. }))
            && a.watched_combat_name().is_none()
        {
            p.push(
                self.slot.at(
                    "game-long combat damage by name requires a checked end-step trigger".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Amount::DistinctTypesDiscarded))
            && !discarded_card_types(a)
        {
            p.push(
                self.slot
                    .at("discarded types need a preceding discard batch".into()),
            );
        }
        if (rules.has(|item| matches!(item, cm::Amount::OpponentsUnableToDiscard))
            || rules.has(|item| matches!(item, cm::PlayerRef::OpponentsWithoutDiscard)))
            && !discard_shortfall(a)
        {
            p.push(
                self.slot
                    .at("a discard shortfall requires one compulsory discard per opponent".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Amount::AtCast(..)))
            && (granted
                || a.cast_measure().is_none()
                || rules.count(|item| matches!(item, cm::Amount::AtCast(..))) != 1)
        {
            p.push(
                self.slot
                    .at("one as-cast battlefield measure must start a spell's effect".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::EmptyHandOpponents))
            && !matches!(a,AbilityDef::Activated{from:card_model::ActivationZone::Battlefield,body:Body::Effect(mode),..}
                if !granted && mode.targets.is_empty() && mode.groups.is_empty()
                    && matches!(mode.effect,Effect::LoseLife{who:PlayerRef::EmptyHandOpponents,amount:Amount::Fixed(1..)}))
        {
            p.push(self.slot.at(
                "opponents with empty hands require an untargeted life loss activation".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::SourceOwner))
            && (granted || !a.owner_draws_after_controller())
        {
            p.push(self.slot.at(
                "source owner draws require separate controller and owner land choices".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::YourCreatureExceptSubject))
            && !matches!(a,AbilityDef::Triggered{
            when:Trigger::PermanentTargeted{by:Who::Opponent,source:card_model::TargetingSource::SpellOrAbility,..},
            body:Body::Effect(mode),..
        } if !granted && mode.targets==[TargetFilter::YourCreatureExceptSubject] && mode.groups.is_empty())
        {
            p.push(
                self.slot
                    .at("a different creature requires an individual targeting event".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::AnyExceptSubject))
            && !matches!(a, AbilityDef::Triggered{
                when:Trigger::Damage{to:card_model::DamageTo::Permanent(_),per:card_model::DamagePer::Excess{together:false},..},
                body:Body::Effect(mode),..
            } if !granted && mode.targets==[TargetFilter::AnyExceptSubject] && mode.groups.is_empty()
                && matches!(mode.effect,Effect::DealDamage{to:TargetRef::Target(0),amount:Amount::TriggeringAmount,by:card_model::DamageBy::This}))
        {
            p.push(self.slot.at(
                "excluding a damage recipient needs an individual excess damage trigger".into(),
            ));
        }
        if (rules.has(|item| matches!(item, cm::Effect::UnattachedDamageAndReturn(..)))
            || granted && matches!(a,AbilityDef::Activated{cost,..} if cost.unattach_self))
            && !matches!(a,AbilityDef::Activated{cost,body:Body::Effect(Mode{effect:Effect::UnattachedDamageAndReturn(n),..}),..}
            if granted && *n>0 && !cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
                && *a==card_model::unattach_damage(cost.mana.clone(),*n)
                && crate::validation::links::grants_while_equipped(c,i))
        {
            p.push(self.slot.at(
                "unattaching the granting Equipment requires damage and return by that Equipment"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::VariableTargets::UpToArtifactsOfType(..)))
            && (granted
                || !matches!(a,AbilityDef::Activated{
                from:ActivationZone::Battlefield,body:Body::Effect(m),..
            } if m.power_and_indestructible_type().is_some() || m.haste_and_evasion_rule().is_some_and(|(_,rule)|c.granted.get(usize::from(rule))==Some(&card_model::haste_evasion()))))
        {
            p.push(
                self.slot.at(
                    "an artifact type target count requires a supported group activation".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::ExileForCast::OpponentNonland))
            && !matches!(a,
            AbilityDef::Spell(Body::Effect(m)) | AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(m),..}
            if matches!(&m.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[
                Effect::ExileForCast(card_model::ExileForCast::OpponentNonland),
                Effect::Lasting{abilities,about:Some(ObjRef::Noted),until_end_of_turn:true,..}
            ] if matches!(abilities.as_slice(),[i] if matches!(c.granted.get(usize::from(*i)),
                Some(AbilityDef::AlternativeCost(card_model::AltCost{
                    kind:card_model::AltKind::WithoutManaCost(card_model::FreeCast::Exile{lands:false}),..
                })))))))
        {
            p.push(self.slot.at("a nonland exile permission needs a spell or battlefield activation carrying one spell-only free price".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::FaceDownLibraryEntry { .. }))
            && !matches!(a,AbilityDef::Triggered{
                when: Trigger::Damage{to:card_model::DamageTo::Player(_), per:card_model::DamagePer::Each,..},
                body: Body::Effect(m), ..
            } if m.targets.is_empty() && m.groups.is_empty())
        {
            p.push(self.slot.at(
                "face-down library entry requires an individual damage trigger on a player".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Amount::TappedByHostController(..)))
            && (granted
                || !c.enchant().is_some_and(|f| f.requires_creature())
                || !matches!(a, AbilityDef::Triggered {when:Trigger::Enters(card_model::ObjFilter::This),
                    body:Body::Effect(m),..} if m.targets.is_empty() && m.groups.is_empty()))
        {
            p.push(self.slot.at("counting for the enchanted creature's controller requires a creature Aura entry trigger".into()));
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::AnyExceptHost))
            && (granted
                || !a.host_deals_damage()
                || !c.enchant().is_some_and(|f| f.requires_creature()))
        {
            p.push(self.slot.at("any target other than the host requires enchanted creature power damage on Aura entry".into()));
        }
        if (rules.has(|item| matches!(item, cm::TargetFilter::AttachableInGraveyard))
            || rules.has(|item| matches!(item, cm::Effect::ReturnAttachedToHost)))
            && !matches!(a,AbilityDef::Triggered{when:Trigger::Enters(card_model::ObjFilter::This),
                body:Body::Effect(mode),..} if mode.targets==[TargetFilter::AttachableInGraveyard]
                    && mode.variable_targets()==Some(card_model::VariableTargets::AnyNumber)
                    && matches!(mode.effect,Effect::ReturnAttachedToHost)
                    && c.abilities.iter().any(|a|matches!(a,AbilityDef::Enchant(_))))
        {
            p.push(self.slot.at("returning attachments requires an Aura entry trigger with one group of attachable cards".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::ShuffleSourceAndGraveyard))
            && !a.shuffles_source_and_graveyard()
        {
            p.push(self.slot.at("shuffling a source and graveyard together requires a battlefield activation and fixed life gain".into()));
        }
    }
}
