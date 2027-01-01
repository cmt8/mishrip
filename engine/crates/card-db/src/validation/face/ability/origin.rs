//! Grant origins, casting permissions and casting history.

use super::{AbilityCheck, Origin, Slot, SpellLinks};
use crate::rules::Rules;
use crate::validation::face::{FaceFacts, Grants};
use crate::validation::links::{
    chosen_turn_part, combat_payment_restriction, opponent_untap_rule, target_step_restriction,
};
use card_model as cm;
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardType, Effect, Mode, ObjRef, PlayerRef,
    ReplaceWith, Replaces, TargetFilter, Trigger, Who,
};

impl<'a> AbilityCheck<'a> {
    pub(super) fn origin(&self, p: &mut Vec<String>) -> Option<Origin> {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts {
            c,
            instant_or_sorcery,
            ..
        } = self.face.facts;
        let Grants {
            copy_abilities,
            delayed,
            emblem,
            every_time,
            lasting,
            linked_enchants,
            reflexive,
            reflexive_counter,
            resolving_prices,
            temporary_casts,
            temporary_flashback,
            vanishing_entries,
            ..
        } = &self.face.grants;
        if rules.has(|item| matches!(item, cm::Effect::RestartWithLinkedPermanents))
            && (!matches!(self.slot, Slot::Printed(_))
                || !a.restarts_game()
                || !crate::validation::links::restart_group(c))
        {
            p.push(
                self.slot.at(
                    "restart needs the complete printed group of linked loyalty abilities".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::GainControlOfCastTargets))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::CastTargeting { by: cm::Who::You, only:false,targets,.. },
                intervening_if:None,
                body:Body::Effect(Mode{targets:own,groups,effect:Effect::GainControlOfCastTargets}),..
            } if own.is_empty() && groups.is_empty()
                && matches!(targets.as_slice(),[cm::CastTarget::Permanent(filter)] if **filter==cm::Selector::default()))
        {
            p.push(self.slot.at(
                "control of cast targets requires the caster's trigger for one or more permanents"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, Effect::AttackRandomNewOpponent))
            && (granted || !a.watches_last_combat() || !c.has_type(CardType::Creature))
        {
            p.push(
                self.slot.at(
                    "a random new opponent requires the creature's own beginning-of-combat trigger"
                        .into(),
                ),
            );
        }
        if rules.has(|e| matches!(e, Effect::Renown(_)))
            && !matches!(a, AbilityDef::Triggered {
                body: Body::Effect(Mode { effect: Effect::Renown(n), .. }), ..
            } if *n > 0 && *a == card_model::renown(*n))
        {
            p.push(self.slot.at(
                "renown requires a combat damage trigger with its intervening condition".into(),
            ));
        }
        if matches!(a,AbilityDef::Triggered{when,..} if when.events().iter().any(|event| matches!(event,Trigger::WatchedPlayerCasts)))
            && !(granted && c.abilities.iter().any(|parent|matches!(parent, AbilityDef::Triggered {
                when:Trigger::Attacks(_) | Trigger::AttacksAlone(_) | Trigger::AttacksWhen{..},
                body:Body::Effect(Mode{effect:Effect::DelayedTrigger{ability,
                    window:card_model::DelayWindow::ThroughNextTurn,player:Some(PlayerRef::TriggeringPlayer),
                    every_time:true,..},..}),..} if usize::from(*ability)==i))) {
            p.push(self.slot.at("the cast watch must remember a defending player on attack".into()));
        }
        if rules.has(|item| matches!(item, Trigger::OpponentGainsControlFromYou))
            && (granted
                || !matches!(a, AbilityDef::Triggered {
                when:Trigger::OpponentGainsControlFromYou,
                intervening_if:None, once_each_turn:false,
                body:Body::Effect(Mode{targets,groups,effect:Effect::CreateToken{
                    who: PlayerRef::You, count:Amount::Fixed(1..), ..
                }}),
            } if targets.is_empty() && groups.is_empty()))
        {
            p.push(self.slot.at("an opponent's gain of control needs a printed token reward for the previous controller".into()));
        }
        if let AbilityDef::Triggered {
            when,
            body,
            intervening_if,
            once_each_turn,
        } = a
            && when
                .events()
                .iter()
                .any(|event| matches!(event, Trigger::ControlChangedFromYou))
            && (granted
                || !when.watches_control_loss()
                || *once_each_turn
                || intervening_if.is_some()
                || !matches!(body, Body::Effect(Mode{
                    targets,groups,effect: Effect::Draw { who: PlayerRef::You, amount: Amount::Fixed(1..) }
                }) if targets.is_empty() && groups.is_empty()))
        {
            p.push(self.slot.at(
                "loss of control requires a printed paired draw for the previous controller".into(),
            ));
        }
        // D-1659. This delayed trigger may use the paid stack
        // object, never the permanent supplying an activation.
        if matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::ManaSpentOnSpellOrAbility,
                ..
            }
        ) {
            let linked=granted && c.abilities.iter().any(|source|
                matches!(source,AbilityDef::Mana{riders,spend:None,..} if riders.when_spent.map(usize::from)==Some(i)));
            if !linked
                || !matches!(a, AbilityDef::Triggered {
                body:Body::Effect(Mode{targets,groups,effect:Effect::CopySpell{
                    haste_and_sacrifice:None,uncopyable:false,copier:None,what:ObjRef::Triggering,
                    count:Amount::Fixed(1),new_targets:true,except,
                }}),intervening_if:None,once_each_turn:false,..
            } if targets.is_empty() && groups.is_empty() && except.is_empty())
            {
                p.push(self.slot.at("a mana copy trigger requires one linked unrestricted unit and a direct stack copy".into()));
            }
        }
        // CR 707.9a, 702.124. Only plain partner as a copy
        // exception can appear in the list of granted abilities.
        let copied_partner = granted
            && copy_abilities.contains(&i)
            && matches!(a, AbilityDef::Commander(card_model::CommanderRule::Partner));
        // D-125: the qualified set is judged by the layer walk alone.
        if matches!(a,
            AbilityDef::CombatRule { affected, .. }
                | AbilityDef::ManaTrigger { tapped: affected, .. }
                | AbilityDef::CantBeRegenerated(affected)
                | AbilityDef::PlayerRule {
                    rule: card_model::PlayerRule::CantActivate { sources: affected, .. }, ..
                }
                if matches!(affected, card_model::Affected::Qualified { .. })
        ) {
            p.push(
                self.slot
                    .at("a qualified permanent only on a static continuous effect".into()),
            );
        }
        // A grant gets its chapters from the receiving Saga. The
        // ability must be used exclusively by a static grant to Sagas.
        let saga_grant = granted
            && a.is_read_ahead()
            && c.abilities
                .iter()
                .any(|grant| grant.read_ahead_grant(c).map(usize::from) == Some(i))
            && Rules::face(c).count(|effect| {
                matches!(effect,
                    cm::ContinuousEffect::GrantAbilities(indices) if indices.contains(&(i as u16))
                )
            }) == 1;
        // CR 715.2d, 715.3. A printed chapter uses either the usual
        // lore counter or the starting chapter chosen on entry.
        if !saga_grant
            && matches!(
                a,
                AbilityDef::Replacement {
                    with: ReplaceWith::ReadAhead,
                    ..
                }
            )
        {
            let last = c
                .abilities
                .iter()
                .filter_map(|def| match def {
                    AbilityDef::Triggered {
                        when: Trigger::Chapter(n),
                        ..
                    } => Some(*n),
                    _ => None,
                })
                .max();
            if granted
                || !c.has_type(CardType::Enchantment)
                || !c.creature_types.iter().any(|t| t == "Saga")
                || !last.is_some_and(|n| n > 0 && u8::try_from(n).is_ok())
                || c.abilities
                    .iter()
                    .filter(|def| {
                        matches!(
                            def,
                            AbilityDef::Replacement {
                                replaces: Replaces::ThisEnters,
                                with: ReplaceWith::ReadAhead
                                    | ReplaceWith::EntersWithCounters {
                                        kind: card_model::CounterKind::LORE,
                                        ..
                                    }
                            }
                        )
                    })
                    .count()
                    != 1
            {
                p.push(self.slot.at(
                    "Read ahead requires one Saga entry choice and a final chapter from 1 to 255"
                        .into(),
                ));
            }
        }
        if let AbilityDef::Triggered { when, .. } = a
            && when
                .events()
                .iter()
                .any(|t| matches!(t, card_model::Trigger::Chapter(_)))
        {
            let saga = c.creature_types.iter().any(|t| t == "Saga");
            let lore = c.abilities.iter().any(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::ReadAhead
                            | ReplaceWith::EntersWithCounters {
                                kind: card_model::CounterKind::LORE,
                                n: 1
                            }
                    }
                )
            });
            let alone = matches!(a, AbilityDef::Triggered { when: card_model::Trigger::Chapter(n), .. } if *n > 0);
            if granted || !saga || !lore || !alone {
                p.push(self.slot.at(
                    "a chapter ability (numbered from I) is printed on a Saga that enters with a lore counter"
                        .into(),
                ));
            }
        }
        // What a lasting effect carries works on no object: rules about combat and
        // prevention so far. Only there does anything mean "what the effect is about".
        // A single-use delayed ability waits for a step, the next
        // qualifying cast or one specific object's departure.
        let watches_departure = granted
            && delayed.contains(&i)
            && matches!(
                a,
                AbilityDef::Triggered {
                    when,
                    intervening_if: None,
                    ..
                } if matches!(when, card_model::Trigger::Dies(card_model::ObjFilter::Remembered)
                    | Trigger::RememberedToYourGraveyard
                    | card_model::Trigger::Leaves(card_model::ObjFilter::This))
                    || when.watches_departure()
                    || (matches!(when,Trigger::Leaves(card_model::ObjFilter::Remembered))
                        && (*a==card_model::token_departure_return() || *a==card_model::token_departure_battlefield()))
            );
        // A reflexive one (CR 603.12) triggers as it is made; one with a duration (603.7b)
        // on any event a permanent's ability could, but not its own casting or chapters.
        let reflexive_trigger = matches!(a, AbilityDef::Triggered { when, .. }
            if when.events().iter().any(|t| matches!(t, card_model::Trigger::Reflexive | card_model::Trigger::PaidModes)));
        // D-2825. Keeping just the inner trigger would never
        // offer the payment again on a later event.
        if reflexive_trigger
            && rules.has(|e| {
                matches!(
                    e,
                    Effect::BecomeCopy {
                        keep_ability: true,
                        ..
                    }
                )
            })
            && (!matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Reflexive,
                    ..
                }
            ) || c.paid_reflexive_parent(i).is_none())
        {
            p.push(
                self.slot
                    .at("a retained reflexive copy needs one printed payment trigger".into()),
            );
            return None;
        }
        if reflexive_trigger != (granted && reflexive.contains(&i)) {
            p.push(
                self.slot.at(
                    "\"when you do\" is the trigger of a reflexive triggered ability only".into(),
                ),
            );
            return None;
        }
        if granted && delayed.contains(&i) {
            let fits = if reflexive.contains(&i) {
                matches!(
                    a,
                    AbilityDef::Triggered {
                        when: card_model::Trigger::Reflexive | card_model::Trigger::PaidModes,
                        intervening_if,
                        ..
                    } if intervening_if.is_none()
                        || (matches!(intervening_if, Some(card_model::Condition::Control{what,at_least:1})
                            if what.other && what.controller == card_model::Who::You && what.colors.len() == 1)
                            && c.abilities.iter().any(|parent| matches!(parent,AbilityDef::Activated {
                                timing:card_model::Timing::Loyalty,
                                body:Body::Effect(Mode{effect:Effect::DelayedTrigger{
                                    ability,window:card_model::DelayWindow::ReflexiveTokens {..},..
                                },..}),..
                            } if usize::from(*ability) == i)))
                        || (reflexive_counter.contains(&i) && matches!(intervening_if, Some(card_model::Condition::Compare {
                            amount: Amount::CountersOnThis(_),cmp: card_model::Cmp::AtLeast,n: 1..
                        })))
                )
            } else if every_time.contains(&i) {
                // (Not on an event watched only among an object's own abilities.)
                a.supports_delayed_mana()
                    || matches!(a, AbilityDef::Triggered { when, .. }
                    if when.events().iter().all(|t| !matches!(t,
                        card_model::Trigger::CastThis
                            | card_model::Trigger::CastThisReplicate
                            | card_model::Trigger::CastThisCasualty
                            | card_model::Trigger::CastThisSacrificed
                            | card_model::Trigger::CastThisKicked(_) | card_model::Trigger::CastThisKicker(_)
                            | card_model::Trigger::Chapter(_)
                            | card_model::Trigger::Ward
                            | card_model::Trigger::BecomesTarget { .. }
                            | card_model::Trigger::FirstTargetThisTurn { .. }
                            | card_model::Trigger::Cycles { this: true, .. })))
            } else {
                matches!(a, AbilityDef::Triggered { when, intervening_if: None, .. }
                    if watches_departure || when.watches_spell_or_loyalty() || matches!(when, card_model::Trigger::NextCastOrActivateWithX
                    | card_model::Trigger::CastRememberedCard | card_model::Trigger::PlayerAttacks {
                        by:card_model::Who::You,with:None,at_least:1
                    } | card_model::Trigger::Cast {
                        by: card_model::Who::You, copies: false, nth: None, ..
                    }) || when.events().iter().all(|t| matches!(t, card_model::Trigger::BeginningOf { .. } | card_model::Trigger::ExiledCardOwnerEndStep | card_model::Trigger::ChosenOpponentEndStep | card_model::Trigger::EndStepIfStillExiled)))
            };
            if !fits || lasting.contains(&i) {
                p.push(
                    self.slot
                        .at("not a delayed triggered ability the engine has".into()),
                );
                return None;
            }
        }
        // CR 114.4: an emblem's abilities work from the command zone, about nothing on it
        // and nothing it is attached to: static abilities about what matches, triggered
        // and replacement abilities, rules about players and combat. D-1768
        // also permits explicit activations that pay with other permanents.
        let storm = a.storm_grant().filter(|id| {
            c.granted.get(*id as usize) == Some(&card_model::storm())
                && ((!granted && !instant_or_sorcery) || (granted && emblem.contains(&i)))
        });
        if granted && emblem.contains(&i) {
            let fits = match a {
                AbilityDef::Static { .. } if storm.is_some() => true,
                // D-2129. The emblem's controller owns the cards in
                // their graveyard. Keep other cross-zone grants out.
                AbilityDef::Static {
                    affected: card_model::Affected::InZones { cards, zones },
                    effects,
                    only_if: None,
                } => {
                    zones == &[card_model::AffectZone::Graveyard]
                        && *cards
                            == card_model::Selector {
                                types: vec![CardType::Instant, CardType::Sorcery],
                                controller: Who::You,
                                ..Default::default()
                            }
                        && matches!(effects.as_slice(),[card_model::ContinuousEffect::AddKeywords(ks)]
                        if ks == &[card_model::Keyword::Retrace])
                }
                AbilityDef::Activated { .. } => a.emblem_activation(),
                AbilityDef::DrawDuringOpponentsDrawSteps => true,
                AbilityDef::AlternativeCost(alt) => {
                    matches!(
                        alt.kind,
                        card_model::AltKind::WithoutManaCost(card_model::FreeCast::Hand)
                    ) && !alt.own_mana
                        && alt.only_if.is_none()
                        && alt.cost == card_model::Cost::default()
                }
                AbilityDef::UntapOtherPlayer {
                    what: card_model::UntapSubject::Matching(sel),
                    only_if: None,
                } => sel.controller == card_model::Who::You && sel.noted.is_none() && !sel.other,
                AbilityDef::Static { affected, .. } | AbilityDef::CombatRule { affected, .. } => {
                    matches!(affected, card_model::Affected::All(_))
                }
                AbilityDef::Triggered { when, .. } => when
                    .events()
                    .iter()
                    .all(|t| !Rules::of(*t).source_relative_event()),
                AbilityDef::Replacement { replaces, .. } => !matches!(
                    replaces,
                    Replaces::ThisEnters
                        | Replaces::ThisToGraveyard
                        | Replaces::YourGameLoss
                        | Replaces::TurnPart(_)
                ),
                AbilityDef::PlayerRule { rule, .. } => !rule.self_play_permission(),
                _ => false,
            };
            if !fits || lasting.contains(&i) || delayed.contains(&i) || rules.uses_remembered() {
                p.push(
                    self.slot
                        .at("not an ability an emblem can have (yet)".into()),
                );
            }
            return None;
        }
        let carried = granted && lasting.contains(&i);
        if carried {
            let fits = match a {
                AbilityDef::CombatRule {
                    rule: card_model::CombatRule::CantAttackPlaneswalkersOfType(kind),
                    affected,
                } => {
                    !kind.is_empty()
                        && matches!(affected,card_model::Affected::All(s) if *s==card_model::Selector{types:vec![CardType::Creature],..Default::default()})
                        && c.abilities.iter().any(|a| combat_payment_restriction(a, i))
                        && lasting.iter().filter(|&&r| r == i).count() == 1
                }
                AbilityDef::CombatRule { affected, .. } => {
                    *affected != card_model::Affected::Enchanted
                }
                AbilityDef::Replacement {
                    replaces: Replaces::TurnPart(_),
                    with: ReplaceWith::Skip,
                } => {
                    lasting.iter().filter(|&&r| r == i).count() == 1
                        && c.abilities
                            .iter()
                            .any(|a| chosen_turn_part(a, &c.granted, i))
                }
                AbilityDef::Replacement { replaces, with } => {
                    matches!(
                        (replaces, with),
                        (
                            Replaces::Damage { .. },
                            ReplaceWith::Prevent
                                | ReplaceWith::Scale(_)
                                | ReplaceWith::Redirect(_)
                                | ReplaceWith::PreventThen { .. }
                        ) | (Replaces::Tokens { .. }, ReplaceWith::Scale(_))
                            | (
                                Replaces::Draw(card_model::DrawCondition::NextOfRemembered),
                                ReplaceWith::DrawInstead(card_model::DrawAction::ExileForPlay(_))
                            )
                            | (Replaces::DamageLifeLoss { .. }, ReplaceWith::LifeFloor(1..))
                            | (
                                Replaces::ToGraveyard { .. }
                                    | Replaces::RememberedLeaves
                                    | Replaces::RememberedDies
                                    | Replaces::RememberedDamagedDies { .. }
                                    | Replaces::RememberedSpellToGraveyard
                                    | Replaces::RememberedInstantOrSorceryToGraveyard,
                                ReplaceWith::Exile
                            )
                            | (
                                Replaces::RememberedEnters { .. },
                                ReplaceWith::EntersWithCounters { .. }
                            )
                            | (
                                Replaces::RememberedSpellToGraveyard,
                                ReplaceWith::LinkedExile
                            )
                            | (
                                Replaces::Dies(_) | Replaces::RememberedSpellToGraveyard,
                                ReplaceWith::ExileUntilEndStep { .. }
                            )
                            | (Replaces::OtherEnters(_), ReplaceWith::EntersTapped)
                            | (
                                Replaces::RememberedEnters {
                                    per_command_cast: false
                                },
                                ReplaceWith::EntersWithCountersAndKeyword { n: 1.., .. }
                                    | ReplaceWith::EntersWithCountersForTypes(_)
                                    | ReplaceWith::EntersWithCountersFromSource(_)
                                    | ReplaceWith::EntersWithCountersFromSpellValue { .. }
                            )
                            | (
                                Replaces::OtherEnters(_),
                                ReplaceWith::EntersAsRememberedCopy
                            )
                    )
                }
                AbilityDef::AlternativeCost(alt) => matches!(
                    alt.kind,
                    card_model::AltKind::WithoutManaCost(
                        card_model::FreeCast::Exile { .. }
                            | card_model::FreeCast::NextCreature(_)
                            | card_model::FreeCast::Hand
                            | card_model::FreeCast::ExileInstantSorcery
                            | card_model::FreeCast::ExileArtifactSubtype(_)
                            | card_model::FreeCast::ExileOwnedOrLesser
                    ) | card_model::AltKind::LibraryTopLife
                        | card_model::AltKind::ExileChoice(_)
                ),
                // D-2743. The permission and the independently fixed
                // reduction must be carried by the same trigger.
                AbilityDef::OriginReductionX(cm::CastOrigin::Exile) => {
                    lasting.iter().filter(|&&r| r == i).count() == 1
                        && c.abilities.iter().any(|a| {
                            let AbilityDef::Triggered {
                                body: Body::Effect(mode),
                                ..
                            } = a
                            else {
                                return false;
                            };
                            let cm::Effect::Seq(steps) = &mode.effect else {
                                return false;
                            };
                            let Some(cm::Effect::Lasting { abilities, .. }) = steps.last() else {
                                return false;
                            };
                            let [grant] = abilities.as_slice() else {
                                return false;
                            };
                            c.granted.get(usize::from(*grant))
                                == Some(&AbilityDef::cast_exiled_spells())
                                && *a == AbilityDef::exile_for_attacked_players(i as u16, *grant)
                        })
                }
                // D-1526. Only color alternatives are tested at casting.
                AbilityDef::CountedReduction { spells, .. } => {
                    a.resolved_life_discount().is_some_and(|colors| {
                        !colors.is_empty()
                            && *spells
                                == card_model::Selector {
                                    colors: colors.to_vec(),
                                    ..Default::default()
                                }
                    })
                }
                // D-1393, D-2246. Fixed discounts by type or historic status.
                AbilityDef::CostReduction {
                    spells,
                    anyone: false,
                    ..
                } => {
                    (!spells.types.is_empty()
                        && *spells
                            == card_model::Selector {
                                types: spells.types.clone(),
                                ..Default::default()
                            })
                        || *spells
                            == card_model::Selector {
                                historic: Some(true),
                                ..Default::default()
                            }
                }
                // CR 611.2c. Only the rule for this player's permanents is carried.
                AbilityDef::IgnoreLegendRule(s) => {
                    **s == card_model::Selector {
                        controller: card_model::Who::You,
                        ..Default::default()
                    }
                }
                // D-892. A spell tax can outlast the original source.
                AbilityDef::SpellTax { .. } => true,
                // "You may play an additional land this turn" (CR 611.2c: a rule).
                AbilityDef::PlayerRule { rule, .. } => !rule.self_play_permission(),
                AbilityDef::CantCounterOrTargetWithSpells(_) | AbilityDef::OpponentsCantTarget => {
                    true
                }
                AbilityDef::CantBeCountered { spells: Some(sel) } => {
                    *sel == card_model::Selector::spells_cast_by_you(vec![CardType::Creature])
                        || *sel
                            == card_model::Selector {
                                controller: card_model::Who::You,
                                ..Default::default()
                            }
                }
                AbilityDef::DoesntUntap {
                    what: cm::UntapSubject::Matching(s),
                    only_if: None,
                } => {
                    c.abilities.iter().any(|a| opponent_untap_rule(a, i, s))
                        && lasting.iter().filter(|&&r| r == i).count() == 1
                }
                AbilityDef::DoesntUntapAtTargetStep => {
                    c.abilities.iter().any(|a| target_step_restriction(a, i))
                        && lasting.iter().filter(|&&r| r == i).count() == 1
                }
                AbilityDef::DoesntUntapNext
                | AbilityDef::DoesntUntapDuringStep
                | AbilityDef::SkipNextUntapStep
                | AbilityDef::CantSacrifice { equipped: false }
                | AbilityDef::CantPreventDamage(card_model::Unpreventable::All) => true,
                // "Target creature can't be regenerated this turn" (CR 701.19c).
                AbilityDef::CantBeRegenerated(affected) => {
                    *affected == card_model::Affected::Remembered
                }
                _ => false,
            };
            if !fits {
                p.push(
                    self.slot
                        .at("not something a lasting effect can carry (yet)".into()),
                );
                return None;
            }
        } else if rules.uses_remembered()
            // (D-106: a delayed ability with a duration is about what it remembers.)
            && !watches_departure
            && !(granted && every_time.contains(&i))
            // D-2523. A one-shot watch follows one card onto the stack.
            && !(granted && delayed.contains(&i) && *a == AbilityDef::graveyard_cast_watch())
        {
            p.push(
                self.slot
                    .at("only what a lasting effect carries is about something remembered".into()),
            );
        }
        // An ability another object is given works on the battlefield, for whatever has
        // it: nothing about casting, about the card it is written on, or about a layer
        // that is over by the time abilities are given (CR 613.1f).
        if granted && !carried {
            // D-091, D-146: a static ability may grant a card an ability
            // in another zone (flashback, unearth).
            let given_elsewhere = c.abilities.iter().chain(c.granted.iter()).any(|x| {
                matches!(x, AbilityDef::Static {
                    affected: card_model::Affected::InZones { zones, .. },
                    effects,
                    ..
                } if zones.iter().any(|z| *z != card_model::AffectZone::Battlefield)
                    && effects.iter().any(|e| matches!(
                        e,
                        card_model::ContinuousEffect::GrantAbilities(v) if v.contains(&(i as u16))
                    )))
            });
            let fits = match a {
                AbilityDef::Enchant(TargetFilter::Creature) => c.abilities.iter().any(|a| {
                    matches!(a,AbilityDef::AlternativeCost(card_model::AltCost{
                        kind:card_model::AltKind::Bestow{enchant},..
                    }) if usize::from(*enchant)==i)
                }),
                AbilityDef::Enchant(TargetFilter::ReanimatedCreature) => {
                    linked_enchants.contains(&i)
                }
                AbilityDef::CommanderLifeTax
                | AbilityDef::OpposingLandReduction(_)
                | AbilityDef::DoubleExplore | AbilityDef::DrawBeforeConnive | AbilityDef::AdditionalSpellCopy
                | AbilityDef::ExileHandForMana(_)
                | AbilityDef::ManaLifeTax(_)
                | AbilityDef::BeginOnBattlefield { .. }
                | AbilityDef::RevealOpening { .. }
                | AbilityDef::DevotionBonus
                | AbilityDef::Gift { .. }
                | AbilityDef::KickedSpell(_) => false,
                AbilityDef::Commander(_) => copied_partner,
                AbilityDef::AsTransformsEmblem { .. }
                | AbilityDef::AsTransformsChooseOpponent
                | AbilityDef::CantSacrifice { equipped: false }
                | AbilityDef::CantMoveFromTrigger { .. }
                | AbilityDef::DamageAsWither
                | AbilityDef::OpponentsCantCauseSacrifice
                | AbilityDef::IgnoreLegendRule(_)
                | AbilityDef::TargetLife(_)
                | AbilityDef::TargetTax { .. }
                | AbilityDef::CrewPower(_) => true,
                AbilityDef::EquipMinimumPower(_) |
                AbilityDef::CantSacrifice { equipped: true }
                | AbilityDef::DoesntUntapNext
                | AbilityDef::DoesntUntapAtTargetStep
                | AbilityDef::DoesntUntapDuringStep
                | AbilityDef::DoesntUntap { .. }
                | AbilityDef::SkipNextUntapStep
                | AbilityDef::Exert { .. }
                | AbilityDef::AllNonbasicLandTypes
                | AbilityDef::CreatureOutsideBattlefield { .. }
                | AbilityDef::AdditionalCreatureTypes(_)
                | AbilityDef::Suspend { .. }
                | AbilityDef::FlashWithSacrifice { .. }
                | AbilityDef::FlashTargetingCommander
                | AbilityDef::FlashTargetingControlledPermanent
                | AbilityDef::CantCounterOrTargetWithSpells(_)
                | AbilityDef::OpponentsCantTarget
                | AbilityDef::OpponentsCantTargetEnchanted
                | AbilityDef::CantTurnEnchantedFaceUp
                | AbilityDef::CantCopyThisSpell
                | AbilityDef::CantBeCounteredAtX(_)
                | AbilityDef::KeepMarkedDamage { .. }
                | AbilityDef::CantPreventDamageAtX(_)
                | AbilityDef::CantPreventDamage(_)
                | AbilityDef::CantEnterFrom { .. }
                | AbilityDef::CantRemoveStunCounters(_)
                | AbilityDef::CantPutCounters { .. }
                | AbilityDef::LandManaBonus
                | AbilityDef::ReduceByCommanderCasts(_)
                | AbilityDef::CastOnlyFromYourGraveyard
                | AbilityDef::Aftermath
                | AbilityDef::JumpStart
                | AbilityDef::MayhemPlay
                | AbilityDef::PriorSpellTax
                | AbilityDef::UntappedSpellMinimum(_)
                | AbilityDef::GraveyardWarp
                | AbilityDef::GraveyardCounterCost(_)
                | AbilityDef::GraveyardLifeDiscard { .. }
                | AbilityDef::SpliceArcane(_)
                | AbilityDef::Cipher { .. }
                | AbilityDef::Paradigm { .. } => false,
                AbilityDef::Rebound { .. } => c.abilities.iter().any(|grant| {
                    if grant.rebound_grant(c)==Some(i as u16) { return true; }
                    // CR 603.7, 702.88. A single delayed cast trigger
                    // grants the spell its own replacement and upkeep.
                    matches!(grant, AbilityDef::Activated {
                        from: ActivationZone::Battlefield,
                        body:Body::Effect(Mode { targets, groups, effect:Effect::DelayedTrigger {
                            ability, window:cm::DelayWindow::ThisTurn, player:None, amount:None,
                            objects:None, one:false, every_time:false,
                        }}), ..
                    } if targets.is_empty() && groups.is_empty()
                        && delayed.contains(&usize::from(*ability))
                        && c.granted.get(usize::from(*ability))
                            .is_some_and(|trigger| trigger.rebound_grant(c)==Some(i as u16)))
                }),
                AbilityDef::AlternativeCost(card_model::AltCost { kind: card_model::AltKind::ResolvingLife | card_model::AltKind::FixedSpellPrice, .. }) => {
                    !given_elsewhere && resolving_prices.contains(&i)
                }
                AbilityDef::AlternativeCost(_) => {
                    given_elsewhere || temporary_flashback.contains(&i)
                }
                AbilityDef::FirstSpellCounterReduction { .. }
                | AbilityDef::FlexibleSpellReduction(_) => false,
                AbilityDef::ConditionalReduction { spells, .. } => spells.is_some(),
                // D-688. An equip discount granted to a Class at its
                // current level is read from its live battlefield abilities.
                AbilityDef::ActivationReduction {
                    group:card_model::ActivationGroup::Equip{which:card_model::EquipGroup::All,..},
                    amount:Some(_),
                    ..
                } if !given_elsewhere => c.abilities.iter().any(|a|matches!(a,
                    AbilityDef::Static{
                        affected:card_model::Affected::This,
                        only_if:Some(card_model::Condition::ClassLevel{at_least:true,..}),
                        effects
                    } if effects.iter().any(|e|matches!(e,card_model::ContinuousEffect::GrantAbilities(indices) if indices.contains(&(i as u16))))
                )),
                // D-521. A copy effect can give a token an ability
                // that reduces only its own equip prices.
                AbilityDef::ActivationReduction {
                    group:
                        card_model::ActivationGroup::Equip {
                            which: card_model::EquipGroup::ThisEquipment,
                            ..
                        },
                    amount: Some(_),
                    ..
                } => true,
                AbilityDef::Spell(_)
                | AbilityDef::CastTiming(_)
                | AbilityDef::CastIf(_)
                | AbilityDef::CantCastIf(_)
                | AbilityDef::TurnUp { .. }
                | AbilityDef::ChooseAsAttached
                | AbilityDef::MorphSacrifice(_)
                | AbilityDef::AdditionalCost(_)
                | AbilityDef::SacrificeHalfOnCast(_)
                | AbilityDef::KickerPair(_)
                | AbilityDef::OptionalCost { .. }
                | AbilityDef::AdditionalCostChoice(_)
                | AbilityDef::Strive(_)
                | AbilityDef::ExtraTargetCost(_)
                | AbilityDef::XMaxPlayers
                | AbilityDef::XMinimumOne
                | AbilityDef::Enchant(_)
                | AbilityDef::ActivationReduction { .. }
                | AbilityDef::TargetReduction { .. }
                | AbilityDef::EnchantedAuraDiscount(_)
                | AbilityDef::Offering(_)
                | AbilityDef::SacrificeNonlandDiscount
                | AbilityDef::ExileDiscount { .. }
                | AbilityDef::DrawDuringOpponentsDrawSteps
                | AbilityDef::FromZone { .. } => false,
                AbilityDef::SelfCostReduction(_) => c.abilities.iter().any(|a| {
                    a.affinity_grant(c)
                        .is_some_and(|(_, _, index)| usize::from(index) == i)
                }) || c.granted.iter().any(|r| r.exile_affinity_grant().is_some_and(|j|usize::from(j)==i)),
                AbilityDef::ManaTrigger { .. } => {
                    every_time.contains(&i) && delayed.contains(&i) && a.supports_delayed_mana()
                }
                AbilityDef::Activated { cycling: true, .. } => {
                    given_elsewhere && c.abilities.iter().any(|grant| {
                        grant.hand_cycling_grant(c).is_some_and(|(index, _, _)| usize::from(index) == i)
                    })
                }
                // CR 611.2c, 702.128. Only the targeted card in the
                // owner's graveyard receives this temporary activation.
                AbilityDef::Activated{..} if a.embalm_at_mana_cost() => {
                    !given_elsewhere && c.abilities.iter().any(|grant|matches!(grant,AbilityDef::Activated{
                        from:ActivationZone::Battlefield,body:Body::Effect(Mode{
                            targets,groups,effect:Effect::Apply{
                                what:ObjRef::Target(0),effects,until_end_of_turn:true
                            }}),..
                    } if groups.is_empty()
                        && matches!(targets.as_slice(),[TargetFilter::CardInGraveyard{whose:Who::You,cards}]
                            if *cards==(cm::Selector{types:vec![CardType::Creature],..Default::default()}))
                        && matches!(effects.as_slice(),[cm::ContinuousEffect::GrantAbilities(ids)]
                            if ids.as_slice()==[i as u16])))
                }
                AbilityDef::Activated { from, .. } => {
                    *from == ActivationZone::Battlefield
                        || (*from == ActivationZone::Graveyard && given_elsewhere)
                        || (*from == ActivationZone::Hand && given_elsewhere && a.is_ninjutsu())
                }
                // D-2414. The aura grants an ability to Equipment.
                // Its keyword can apply in the same layer as the grant.
                AbilityDef::Static {
                    affected:card_model::Affected::Enchanted, effects, only_if:None,
                } if c.granted_by_equipment_aura(i) => effects.iter().all(|effect|
                    matches!(effect,card_model::ContinuousEffect::AddKeywords(_)
                        | card_model::ContinuousEffect::ModifyPT(..))),
                // CR 613.1f, 613.4c. A newly granted static ability
                // can modify the equipped creature in the next layer.
                AbilityDef::Static {
                    affected: card_model::Affected::Enchanted,
                    effects,
                    only_if: None,
                } if matches!(effects.as_slice(), [card_model::ContinuousEffect::ModifyPT(..)]) =>
                    c.granted_by_equipment_animation(i),
                AbilityDef::Static {
                    affected, effects, ..
                } => {
                    !matches!(
                        affected,
                        card_model::Affected::Enchanted
                            | card_model::Affected::Qualified { host: true, .. }
                    ) && effects.iter().all(|e| {
                        use card_model::ContinuousEffect as E;
                        !matches!(
                            e,
                            E::GainControl
                                | E::OwnerControl
                                | E::SetName(_)
                                | E::SetAttachedName
                                | E::SetAttachedCreatureType
                                | E::AddTypes { .. }
                                | E::AddAllCreatureTypes
                                | E::RemoveTypes(_)
                                | E::SetTypes { .. }
                                | E::RemoveSubtypes(_)
                                | E::SetChosenLandType
                                | E::SetLandTypes(_)
                                | E::LoseSnow
                                | E::SetColors(_)
                                | E::AddColors(_)
                                | E::SetPTBy { .. }
                        )
                    })
                }
                AbilityDef::CombatRule { affected, .. } => {
                    *affected != card_model::Affected::Enchanted
                }
                AbilityDef::Replacement { replaces, with } => {
                    saga_grant || *replaces != Replaces::ThisEnters
                        || matches!(
                            with,
                            ReplaceWith::Riot | ReplaceWith::Sunburst | ReplaceWith::Compleated
                        )
                        // CR 614.12. The prospective permanent has the
                        // replacement granted by a static ability in force.
                        || ((matches!(with, ReplaceWith::EntersWithCounters { n: 1.., .. })
                              || a.bloodthirst().is_some())
                            && !given_elsewhere
                            && c.abilities.iter().any(|a| {
                                let AbilityDef::Static { effects, .. } = a else {
                                    return false;
                                };
                                effects.iter().any(|e| matches!(
                                    e, card_model::ContinuousEffect::GrantAbilities(v)
                                        if v.contains(&(i as u16))
                                ))
                            }))
                        || vanishing_entries.contains(&i)
                }
                AbilityDef::Mana { .. }
                | AbilityDef::Triggered { .. }
                | AbilityDef::ImprintReduction(_)
                | AbilityDef::SharedExiledTypeReduction
                | AbilityDef::CostReduction { .. }
                | AbilityDef::CountedReduction { .. }
                | AbilityDef::OriginReduction { .. }
                | AbilityDef::PlotReduction(_)
                | AbilityDef::UnlockReduction(_)
                | AbilityDef::CommandReduction { .. }
                | AbilityDef::SpellTax { .. }
                | AbilityDef::FirstInstantSorceryReduction { .. }
                | AbilityDef::ColoredReduction { .. }
                | AbilityDef::LifeForColor(_)
                | AbilityDef::SuppressCreatureDeathTriggers
                | AbilityDef::SuppressEntryTriggers(_)
                | AbilityDef::AdditionalTrigger { .. }
                | AbilityDef::UntapOtherPlayer { .. } => true,
                // "This spell can't be countered" is about the card itself.
                AbilityDef::CantBeCountered { spells } => spells.is_some(),
                AbilityDef::OriginReductionX(_) | AbilityDef::SpellsAndAbilitiesCantBeCountered => false,
                AbilityDef::CantBeRegenerated(affected) => {
                    *affected != card_model::Affected::Enchanted
                }
                // CR 113.6. A card's own casting permission can also
                // be granted in the graveyard for a fixed duration.
                AbilityDef::PlayerRule { rule, .. } => {
                    temporary_casts.contains(&i) || !rule.self_play_permission()
                }
            };
            if !fits {
                p.push(
                    self.slot
                        .at("not an ability another object can be given".into()),
                );
                return None;
            }
        }
        Some(Origin {
            copied_partner,
            watches_departure,
            storm,
            carried,
        })
    }

    pub(super) fn spell_links(&self, origin: &Origin, p: &mut Vec<String>) -> SpellLinks<'a> {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts {
            c,
            instant_or_sorcery,
            ..
        } = self.face.facts;
        let Grants {
            delayed_amount,
            reflexive,
            ..
        } = &self.face.grants;
        let Origin { storm, carried, .. } = *origin;
        // "This, if it matches" on its own entry or departure (D-111, D-138).
        // Check casting history only on entry, spell-cast events,
        // spell targets and the resolving spell itself (D-175).
        if rules.has(|item|matches!(item,cm::ManaValueTest::Exactly(cm::Amount::TriggeringAmount)))
            && !(granted && delayed_amount.contains(&i) && reflexive.contains(&i)
                && matches!(a,AbilityDef::Triggered{when:Trigger::Reflexive,body:Body::Effect(mode),..}
                    if mode.targets==[TargetFilter::paid_graveyard_spell()] && mode.groups.is_empty()
                    && matches!(mode.effect,Effect::PlayNow{from:card_model::PlaySource::GraveyardTargets{..},..}))
                && c.abilities.iter().any(|parent|matches!(parent,AbilityDef::Triggered{
                    when:Trigger::Enters(card_model::ObjFilter::This),body:Body::Effect(mode),..
                } if matches!(&mode.effect,Effect::May(pay) if matches!(pay.as_ref(),Effect::DelayedTrigger{
                    ability,window:card_model::DelayWindow::PaidX(None),..
                } if usize::from(*ability)==i)))))
        {
            p.push(self.slot.at("a graveyard spell at a paid value needs a reflexive X payment".into()));
        }
        if rules.has(|item| matches!(item, cm::Amount::ChosenOrRevealedPower { .. }))
            && (granted
                || !instant_or_sorcery
                || !matches!(a,AbilityDef::Spell(Body::Effect(mode))
                if mode.targets.len()==1 && mode.groups.is_empty()
                    && matches!(mode.effect,cm::Effect::DealDamage{
                        amount:cm::Amount::ChosenOrRevealedPower{..},
                        by:cm::DamageBy::This,to:cm::TargetRef::Target(0)
                    }))
                || !c.abilities.iter().any(|a| {
                    matches!(
                        a,
                        AbilityDef::OptionalCost {
                            kind: cm::OptionalCostKind::RevealOrChoose,
                            ..
                        }
                    )
                }))
        {
            p.push(self.slot.at("chosen or revealed power requires the spell's own optional cost and a single damage instruction".into()));
        }
        if rules.has(|item| matches!(item, cm::Amount::IfBargained { .. }))
            && (granted
                || !instant_or_sorcery
                || !matches!(a, AbilityDef::Spell(_))
                || !c.abilities.iter().any(|a| {
                    matches!(
                        a,
                        AbilityDef::OptionalCost {
                            kind: card_model::OptionalCostKind::Bargain,
                            ..
                        }
                    )
                }))
        {
            p.push(
                self.slot
                    .at("a bargain amount requires the spell's own bargain cost".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::BargainSearch { .. }))
            && (granted
                || !matches!(a,AbilityDef::Spell(Body::Effect(Mode{effect:Effect::BargainSearch{..},targets,..})) if targets.is_empty())
                || !c.abilities.iter().any(|a| {
                    matches!(
                        a,
                        AbilityDef::OptionalCost {
                            kind: card_model::OptionalCostKind::Bargain,
                            ..
                        }
                    )
                }))
        {
            p.push(
                self.slot
                    .at("a bargained search requires its own bargain cost on the spell".into()),
            );
        }
        let exile_uncast = !granted
            && !instant_or_sorcery
            && matches!(a,
            AbilityDef::Replacement{replaces:Replaces::OtherEnters(s),with:ReplaceWith::Exile}
                if *s==card_model::Selector::uncast_nontoken_creature());
        let (this_matching, cast_tests) = match a {
            // D-1249. Both branches of the spell entry test its
            // caster and original graveyard at the event.
            AbilityDef::Triggered { when, .. } if when.watches_your_graveyard_entries() => {
                (true, 2)
            }
            AbilityDef::Triggered { when, .. } => {
                let ok = when.events().iter().all(|t| {
                    use card_model::{AffectZone, ObjFilter::ThisMatching, Trigger::*};
                    match t {
                        Damage {
                            by: Some(ThisMatching(source)),
                            combat: Some(true),
                            to,
                            ..
                        } => source.only_counter_test() && !Rules::of(to).matches_source(),
                        Enters(ThisMatching(_))
                        | Dies(ThisMatching(_))
                        | Leaves(ThisMatching(_)) => true,
                        Enters(card_model::ObjFilter::ThisMatchingOr { .. }) => {
                            **t == Trigger::direct_from_your_graveyard()
                        }
                        Dies(card_model::ObjFilter::ThisMatchingOr { this, other }) => {
                            **this
                                == card_model::Selector {
                                    has_counters: Some(true),
                                    ..Default::default()
                                }
                                && other.other
                                && other.simple_branch()
                                && other.has_counters == Some(true)
                        }
                        ChangesZone {
                            from,
                            to,
                            what: ThisMatching(filter),
                            one_or_more: false,
                        } => {
                            from.as_slice() == [AffectZone::Battlefield]
                                || (matches!(
                                    from.as_slice(),
                                    [AffectZone::Hand | AffectZone::Graveyard]
                                ) && to.as_slice() == [AffectZone::Battlefield]
                                    && *filter
                                        == card_model::Selector {
                                            owner: Who::You,
                                            ..Default::default()
                                        })
                        }
                        _ => !Rules::of(*t).matches_source(),
                    }
                });
                let asked: usize = when
                    .events()
                    .iter()
                    .map(|t| match t {
                        card_model::Trigger::Enters(card_model::ObjFilter::ThisMatching(s)) => {
                            usize::from(s.cast.is_some())
                        }
                        card_model::Trigger::Enters(card_model::ObjFilter::Matching(s))
                            if *s
                                == card_model::Selector {
                                    controller: Who::You,
                                    subtypes: vec!["Aura".into()],
                                    ..card_model::Selector::spells_cast_by_you(Vec::new())
                                } =>
                        {
                            1
                        }
                        card_model::Trigger::Enters(card_model::ObjFilter::Matching(s))
                            if s.controller == Who::You
                                && s.other
                                && s.token != Some(true)
                                && s.types == [CardType::Creature]
                                && s.cast.is_some_and(|t| {
                                    t.by == Who::Any
                                        && t.from.is_none()
                                        && t.negated
                                        && !t.any_owner
                                        && !t.caster_zone
                                        && !t.first_spell
                                        && !t.first_treasure
                                        && !t.first_exile
                                        && !t.card_only
                                }) =>
                        {
                            1
                        }
                        card_model::Trigger::Enters(card_model::ObjFilter::Matching(s))
                            if s.controller == Who::You
                                && s.token == Some(false)
                                && s.types == [CardType::Creature]
                                && s.cast.is_some_and(|t| {
                                    t.by == Who::You
                                        && t.from == Some(card_model::AffectZone::Hand)
                                        && t.negated
                                        && !t.any_owner
                                        && !t.caster_zone
                                        && !t.first_spell
                                        && !t.first_treasure
                                        && !t.first_exile
                                        && !t.card_only
                                }) =>
                        {
                            1
                        }
                        card_model::Trigger::Cast {
                            spells,
                            copies: false,
                            types,
                            ..
                        }
                        | card_model::Trigger::CastTargeting { spells, types, .. }
                            if types.is_empty()
                                && spells.first().and_then(|s| s.cast).is_some_and(|test| {
                                    (test.from.is_some() || when.played_card_type_count().is_some())
                                        && spells.iter().all(|s| s.cast == Some(test))
                                }) =>
                        {
                            spells.len()
                        }
                        _ => 0,
                    })
                    .sum();
                (ok, asked)
            }
            AbilityDef::Replacement {
                replaces:
                    Replaces::Damage {
                        by: Some(card_model::ObjFilter::ThisMatching(source)),
                        combat: Some(true),
                        to,
                        ..
                    },
                ..
            } => (
                source.only_counter_test() && !Rules::of(to).matches_source(),
                0,
            ),
            AbilityDef::Replacement {
                replaces:
                    Replaces::Damage {
                        to:
                            card_model::DamageTo::Permanent(card_model::ObjFilter::ThisMatching(test)),
                        by,
                        ..
                    },
                with: ReplaceWith::PreventThen { .. },
            } => (
                test.only_counter_test() && !Rules::of(by).matches_source(),
                0,
            ),
            // D-619. This two-branch filter is checked separately
            // against the exact equipped source and attachment below.
            AbilityDef::AdditionalTrigger {
                sources: card_model::ObjFilter::ThisMatchingOr { .. },
                ..
            } => (true, 0),
            _ => (!rules.matches_source(), 0),
        };
        if (rules.has(|item| matches!(item, cm::Condition::SpellWasCast { .. }))
            || rules.has(|item| matches!(item, cm::Condition::FromHandAndAnotherNamed(..)))
            || rules.has(|item| matches!(item, cm::Take::AllIfCastOutsideHand { .. })))
            && !matches!(
                a,
                AbilityDef::Gift { .. } | AbilityDef::KickedSpell(_) | AbilityDef::Spell(_)
            )
        {
            p.push(
                self.slot
                    .at("a cast condition belongs to the resolving spell".into()),
            );
        }
        if !this_matching {
            p.push(
                self.slot.at(
                    "\"this, if it matches\" outside the source’s own entry or departure".into(),
                ),
            );
        }
        // D-571. Both spell and permanent bindings need a live
        // target. No ordinary selector has a target controller.
        if rules.has(|item| matches!(item, cm::ManaValueTest::AtMostControllerGraveyard)) {
            let fits = |s: &card_model::Selector| {
                matches!(
                    s.mana_value_test.as_deref(),
                    Some(card_model::ManaValueTest::AtMostControllerGraveyard)
                ) && s.mana_value_min.is_none()
                    && s.mana_value_max.is_none()
                    && s.mana_value_at_most.is_none()
                    && s.one_of.is_empty()
            };
            let bound = match a {
                AbilityDef::Gift { promised: b, .. }
                | AbilityDef::KickedSpell(b)
                | AbilityDef::Spell(b)
                | AbilityDef::Activated { body: b, .. }
                | AbilityDef::Triggered { body: b, .. } => b
                    .modes()
                    .iter()
                    .flat_map(|m| &m.targets)
                    .filter(|t| match t {
                        TargetFilter::SpellMatching(s) => fits(s),
                        TargetFilter::Permanent(s) => s.len() == 1 && fits(&s[0]),
                        _ => false,
                    })
                    .count(),
                _ => 0,
            };
            if bound
                != rules.count(|item| matches!(item, cm::ManaValueTest::AtMostControllerGraveyard))
            {
                p.push(self.slot.at(
                    "a controller's graveyard comparison needs a spell or permanent target".into(),
                ));
            }
        }
        let cast_targets = match a {
            AbilityDef::Gift { promised: b, .. }
            | AbilityDef::KickedSpell(b)
            | AbilityDef::Spell(b)
            | AbilityDef::Activated { body: b, .. }
            | AbilityDef::Triggered { body: b, .. } => b
                .modes()
                .iter()
                .flat_map(|m| &m.targets)
                .filter(|t| matches!(t, TargetFilter::SpellMatching(s) if s.cast.is_some()))
                .count(),
            _ => 0,
        };
        let payment = usize::from(
            a.tap_payment_grant()
                .is_some_and(|(s, _)| !granted && s.cast.is_some()),
        );
        if rules.has(|item| matches!(item, cm::Condition::SourceSaddled(..)))
            && (granted || !a.reads_source_saddle())
        {
            p.push(
                self.slot.at(
                    "checking saddle status on resolution requires this permanent's attack trigger"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::ContinuousEffect::LoseLegendary))
            && (granted
                || instant_or_sorcery
                || carried
                || a != &AbilityDef::nonlegendary_if_token())
        {
            p.push(
                self.slot
                    .at("losing legendary requires the permanent's own token condition".into()),
            );
        }
        // D-902. A continuous prohibition can depend on the
        // actual caster. Other cast properties stay unsupported.
        let self_cast = matches!(a,AbilityDef::Static{
            affected:card_model::Affected::Qualified {host:false,filter,attachment:None},
            effects,only_if:None,..
        } if !granted && !instant_or_sorcery && !carried && *filter==card_model::Selector::was_cast()
             && effects.iter().all(|part|matches!(part,
                card_model::ContinuousEffect::AddKeywords(_)|card_model::ContinuousEffect::GrantAbilities(_))));
        let counter_cast = matches!(a, AbilityDef::CantBeCountered { spells:Some(s) }
        if carried && *s==card_model::Selector::spells_cast_by_you(vec![CardType::Creature])
          || !granted && !instant_or_sorcery && s.cast.is_some() && {
            let mut expected=card_model::Selector::spells_cast_by_you(Vec::new());
            if let Some(n)=s.mana_value_min {
                expected.mana_value_min=Some(n);
            }else{
                expected.keywords.push(card_model::Keyword::Flash);
            }
            *s==expected
        });
        let cascade = a.cascade_grants().filter(|(_, ids)| {
            !granted
                && !instant_or_sorcery
                && ids
                    .iter()
                    .all(|&i| c.granted.get(i as usize) == Some(&card_model::cascade()))
        });
        let stack_price = a
            .stack_price_grant(c)
            .filter(|_| !granted && !instant_or_sorcery);
        let affinity = a
            .affinity_grant(c)
            .filter(|_| !granted && !instant_or_sorcery)
            .map(|(_, _, i)| i);
        let casualty = a
            .casualty_grant(c)
            .filter(|_| !granted && !instant_or_sorcery);
        let replicate = a.replicate_grant().map(|(_, i)| i).filter(|&id| {
            !granted
                && !instant_or_sorcery
                && c.granted.get(usize::from(id)) == Some(&card_model::replicate_trigger())
        });
        let ripple = a.ripple_grant().filter(|id| {
            !granted
                && !instant_or_sorcery
                && c.granted
                    .get(*id as usize)
                    .and_then(AbilityDef::ripple_count)
                    .is_some()
        });
        let demonstrate = a.demonstrate_grant().map(|(_, i)| i).filter(|&id| {
            !granted
                && !instant_or_sorcery
                && c.granted.get(usize::from(id)) == Some(&card_model::demonstrate())
        });
        let grant = cascade.map(|(kind, _)| kind);
        if rules.count(|item| {
            matches!(
                item,
                cm::CastTest {
                    artifact_mana: true,
                    ..
                }
            )
        }) != usize::from(a.artifact_mana_grant())
            || rules.count(|item| {
                matches!(
                    item,
                    cm::CastTest {
                        first_spell: true,
                        ..
                    }
                )
            }) != usize::from(grant == Some(card_model::CascadeGrant::FirstSpell))
            || rules.count(|item| {
                matches!(
                    item,
                    cm::CastTest {
                        first_treasure: true,
                        ..
                    }
                )
            }) != usize::from(grant == Some(card_model::CascadeGrant::FirstTreasure))
            || rules.count(|item| {
                matches!(
                    item,
                    cm::CastTest {
                        first_exile: true,
                        ..
                    }
                )
            }) != usize::from(grant == Some(card_model::CascadeGrant::FirstExile))
            || rules.count(|item| {
                matches!(
                    item,
                    cm::CastTest {
                        first_from: Some(_),
                        ..
                    }
                )
            }) != usize::from(demonstrate.is_some())
            || rules.count(|item| matches!(item, cm::Selector { cast: Some(_), .. }))
                != cast_tests
                    + cast_targets
                    + payment
                    + usize::from(a.artifact_mana_grant())
                    + usize::from(cascade.is_some())
                    + usize::from(storm.is_some())
                    + usize::from(ripple.is_some())
                    + usize::from(demonstrate.is_some())
                    + usize::from(replicate.is_some())
                    + usize::from(casualty.is_some())
                    + usize::from(affinity.is_some())
                    + usize::from(stack_price.is_some())
                    + usize::from(self_cast)
                    + usize::from(counter_cast)
                    + usize::from(exile_uncast)
        {
            p.push(
                self.slot
                    .at("cast history outside an entry, spell-cast trigger or target spell".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::DestroyByCombatHistory(..)))
            && !matches!(
                a,
                AbilityDef::Activated {
                    from: ActivationZone::Battlefield,
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("combat history destruction requires a battlefield activation".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::Ninjutsu)) && !a.is_ninjutsu() {
            p.push(
                self.slot
                    .at("ninjutsu belongs to its activated ability".into()),
            );
        }
        SpellLinks {
            exile_uncast,
            cascade,
            stack_price,
            affinity,
            replicate,
            ripple,
            demonstrate,
        }
    }
}
