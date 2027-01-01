//! Check optional actions, combine related triggers and emit the completed ability.

use super::super::{Record, Tx, spell_event_origin};
use super::{TriggerAction, TriggerLimits, TriggerPattern, TriggerRows};
use card_model::{
    AbilityDef, Affected, Amount, Body, CardDest, CardType, CardZone, CombatRule, Condition,
    ContinuousEffect, Cost, DamageBy, Effect, Mode, ObjRef, OfChosen, Picker, PlaySource,
    PlayerRef, Selector, TargetFilter, TargetGroup, TargetRef, Trigger, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn finish_trigger(
        &mut self,
        line: usize,
        rec: &'a Record,
        out: &mut TriggerRows<'a>,
        pattern: TriggerPattern<'a>,
        limits: TriggerLimits<'a>,
        action: TriggerAction<'a>,
    ) {
        let TriggerPattern {
            before,
            event,
            cond,
            secondary,
            entry_source,
            infinity,
            ..
        } = pattern;
        let TriggerLimits {
            exec,
            once_each_turn,
            action_limit,
            sacrifice_if,
            ..
        } = limits;
        let TriggerAction {
            body,
            decider,
            granted_before,
            instruction,
            draw_cost,
        } = action;
        let join_by_body = secondary;
        let (Some(when), Some(intervening_if), Some(mut body), Some(decider)) =
            (event, cond, body, decider)
        else {
            self.explained(before, "trigger");
            return;
        };
        if entry_source
            && (!self.entrant_source_only(&body)
                || intervening_if.is_some()
                || !matches!(decider, None | Some(PlayerRef::You)))
        {
            self.block("trig:entry self check on a different instruction");
            return;
        }
        // D-448. CR 707.10c. A chosen creature type can also
        // match a targeted Kindred spell. A script's retargeting
        // hint cannot add permission absent from the copy text.
        if !secondary
            && !once_each_turn
            && decider.is_none()
            && intervening_if.is_none()
            && matches!(&when, Trigger::Cast { by: Who::You, types, spells, nth: None, copies: false }
            if types.is_empty() && spells.as_slice()==[Selector {
                chosen:Some(OfChosen::Type),..Selector::default()
            }])
            && self.oracle_says("choose a creature type")
            && self.oracle_says("whenever you cast a spell of the chosen type, copy that spell.")
            && !self.oracle_says("new target")
            && !self.oracle_says("change the target")
            && instruction.is_some_and(|r| r.get("MayChooseTarget") == Some("True"))
            && let Body::Effect(Mode {
                effect:
                    Effect::CopySpell {
                        haste_and_sacrifice: None,
                        uncopyable: false,
                        copier: None,
                        what: ObjRef::Triggering,
                        count: Amount::Fixed(1),
                        new_targets,
                        except,
                    },
                targets,
                ..
            }) = &mut body
            && targets.is_empty()
            && except.is_empty()
        {
            *new_targets = false;
        }
        // D-308. Some SetState choices omit Optional. Bind the
        // choice to this instruction only when both descriptions
        // explicitly agree and it is the whole trigger effect.
        let turn_up = "you may turn a face-down creature you control face up.";
        if decider.is_none()
            && matches!(when, Trigger::PlayerAttacksWhen { .. })
            && rec
                .get("TriggerDescription")
                .is_some_and(|d| d.to_lowercase().ends_with(turn_up))
            && self.oracle_says(turn_up)
            && let Body::Effect(m) = &mut body
            && let Effect::ChooseTurnUp { what, optional } = &mut m.effect
            && what
                == &(Selector {
                    types: vec![CardType::Creature],
                    controller: Who::You,
                    face_down: Some(true),
                    ..Selector::default()
                })
        {
            *optional = true;
        }
        if let Some(test) = sacrifice_if {
            if let Body::Effect(m) = &mut body
                && m.targets.is_empty()
                && m.groups.is_empty()
                && m.effect == Effect::SacrificeThis
            {
                m.effect = Effect::If {
                    test,
                    then: Box::new(Effect::SacrificeThis),
                };
            } else {
                self.block("trig:mana spent sacrifice instruction");
                return;
            }
        }
        // "You may pay …. If you do, …" is the choice already: asking "may?" first
        // would ask twice.
        let priced = draw_cost
            || matches!(
                &body,
                Body::Effect(Mode {
                    effect: Effect::RepeatLandDraw { .. },
                    ..
                })
            )
            || matches!(
                &body,
                Body::Effect(Mode {
                    effect: Effect::Pay {
                        who: PlayerRef::You,
                        ..
                    },
                    ..
                })
            );
        // D-390. For an enchanted-controller upkeep, the
        // player whose upkeep began may pay the mana cost to
        // untap that creature. Pay already includes declining.
        if when == Trigger::EnchantedUpkeep
            && decider == Some(PlayerRef::TriggeringPlayer)
            && instruction.is_some_and(|r| r.head() == Some(("AB", "Untap")))
            && let Body::Effect(Mode {
                effect: Effect::Pay {
                    who, cost, paid, ..
                },
                ..
            }) = &mut body
            && **paid
                == (Effect::Untap {
                    what: ObjRef::Triggering,
                })
            && cost.mana.is_some()
            && *cost
                == (Cost {
                    mana: cost.mana.clone(),
                    ..Cost::default()
                })
        {
            *who = PlayerRef::TriggeringPlayer;
        } else if priced && decider.is_some_and(|d| d != PlayerRef::You) {
            // Forge asks the decider, then the activator pays.
            self.block("trig:OptionalDecider with a cost");
            return;
        }
        // CR 118.12. A choice to exchange combat damage for
        // another action commits the player even when an event
        // is prevented, replaced or has amount zero. Leave both
        // instructions inside one May, without an event test.
        let mut exchange = false;
        if decider.is_some()
            && !priced
            && let Body::Effect(m) = &mut body
            && let Effect::Seq(v) = &mut m.effect
            && let Some(Effect::Lasting {
                abilities, about, ..
            }) = v.last()
            && abilities.iter().any(|&i| {
                matches!(
                    self.granted[i as usize],
                    AbilityDef::CombatRule {
                        rule: CombatRule::Assignment(card_model::CombatAssignment::NoDamage),
                        ..
                    }
                )
            })
        {
            if decider != Some(PlayerRef::You) || about.is_some() {
                // A delayed ability may name the attacker for
                // power but omit it as the source of damage.
                self.block("trig:combat assignment payment by another object");
                return;
            }
            if let [
                Effect::SetX(Amount::SourcePower),
                Effect::DealDamage {
                    by: DamageBy::This,
                    amount: Amount::X,
                    to,
                },
                _,
            ] = v.as_slice()
            {
                // No later use of X. Keep the amount with its
                // instruction for the choice and description.
                v[1] = Effect::DealDamage {
                    by: DamageBy::This,
                    amount: Amount::SourcePower,
                    to: *to,
                };
                v.remove(0);
            }
            if !matches!(
                v.as_slice(),
                [
                    Effect::DealDamage {
                        by: DamageBy::This,
                        to: TargetRef::Target(0),
                        ..
                    } | Effect::Destroy {
                        what: ObjRef::Target(0)
                    } | Effect::Draw {
                        who: PlayerRef::You,
                        ..
                    },
                    _
                ]
            ) {
                self.block("trig:unsupported combat assignment payment");
                return;
            }
            exchange = true;
        }
        // "You may [X]. If you do, [Y]": Forge runs the whole chain once its decider
        // says yes; the card does Y only if X happened.
        let if_you_do = rec.get("TriggerDescription").is_some_and(|d| {
            let d = d.to_lowercase();
            d.matches("if you do").count() + d.matches("this way").count() == 1
                && d.contains("may ")
        });
        if decider.is_some()
            && !priced
            && !exchange
            && if_you_do
            && let Body::Effect(m) = &mut body
            && let Effect::Seq(v) = &mut m.effect
            // D-470. “This way” counts actual arrivals here. The
            // recipient instruction already checks that condition.
            && !matches!(v.as_slice(),[Effect::Note(_), Effect::TokensForMoved{..}])
        {
            // The first instruction that does something ("where X is" comes with it).
            let first = v
                .iter()
                .position(|e| !matches!(e, Effect::SetX(_)))
                .unwrap_or(0);
            if first + 1 < v.len() {
                let then = v.split_off(first + 1);
                let first = std::mem::take(v);
                m.effect = Effect::IfDone {
                    first: Box::new(Effect::Seq(first)),
                    then: Box::new(if then.len() == 1 {
                        then.into_iter().next().expect("one")
                    } else {
                        Effect::Seq(then)
                    }),
                };
            }
        }
        if let Some(decider) = decider
            && !priced
        {
            if decider != PlayerRef::You
                && matches!(&body,Body::Effect(Mode{effect:Effect::EachTarget(e),..}) if matches!(e.as_ref(),Effect::May(_)))
            {
                self.block("trig:optional returns require the ability controller");
                return;
            }
            // "You may": decided as the ability resolves.
            // A branch that offers a choice in either case already
            // implements "you may put ... from your hand" (CR 603.5).
            let offers = |e: &Effect| {
                matches!(
                    e,
                    Effect::ChooseCards {
                        who: PlayerRef::You,
                        from: CardZone::Hand,
                        by: Picker::Owner,
                        must: false,
                        shuffle: false,
                        count: Amount::Fixed(1),
                        ..
                    }
                )
            };
            // D-909. The zero-or-one hand selection is itself
            // optional. Only an actual arrival gets the delay.
            let attack_choice = |effect: &Effect| {
                let choice = match effect {
                    Effect::Seq(parts)
                        if let [Effect::Note(chosen), Effect::DelayedTrigger { .. }] =
                            parts.as_slice() =>
                    {
                        chosen.as_ref()
                    }
                    _ => effect,
                };
                offers(choice)
                    && matches!(
                        choice,
                        Effect::ChooseCards {
                            to: CardDest::BattlefieldAttacking { .. },
                            ..
                        }
                    )
            };
            if decider != PlayerRef::You
                && matches!(
                    &body,
                    Body::Effect(Mode {
                        effect: Effect::RemoveChosenForResult {
                            exile_owner: Some(_),
                            ..
                        },
                        ..
                    })
                )
            {
                self.block("trig:marked exile choice requires the ability controller");
                return;
            }
            let wrap = |effect: Effect| match decider {
                PlayerRef::You
                    if matches!(
                        &effect,
                        Effect::RemoveChosenForResult {
                            exile_owner: Some(_),
                            ..
                        }
                    ) =>
                {
                    effect
                }
                // CR 603.5. The decision whether to cast during
                // resolution already permits declining.
                PlayerRef::You
                    if matches!(
                        &effect,
                        Effect::PlayNow {
                            from: card_model::PlaySource::Zone {
                                zone: CardZone::Command | CardZone::Hand,
                                ..
                            } | card_model::PlaySource::GraveyardTargets { .. }
                                | card_model::PlaySource::GraveyardSpell { .. }
                                | card_model::PlaySource::HandOrGraveyardLife { .. }
                                | card_model::PlaySource::OwnedSpellZones
                                | card_model::PlaySource::HandPermanentOrLand,
                            optional: true,
                            ..
                        }
                    ) =>
                {
                    effect
                }
                // D-2102. The optional library-or-other-zone
                // search already asks before choosing any zones.
                PlayerRef::You
                    if matches!(&effect,Effect::May(e)
                    if matches!(e.as_ref(),Effect::ChooseCards{from:CardZone::Library,who:PlayerRef::You,search_also,..} if !search_also.is_empty())) =>
                {
                    effect
                }
                // D-1118. The search already asks before looking.
                PlayerRef::You
                    if matches!(
                        &effect,
                        Effect::ChooseCards {
                            optional: true,
                            selection: Some(card_model::CardSelectionRule::DividePair),
                            ..
                        }
                    ) =>
                {
                    effect
                }
                PlayerRef::You if attack_choice(&effect) => effect,
                PlayerRef::You
                    if matches!(&effect, Effect::IfElse { then, otherwise, .. }
                    if offers(then) && offers(otherwise)) =>
                {
                    effect
                }
                // Forge also marks "you may tap or untap" triggers
                // optional. There is just one decision (CR 603.5).
                PlayerRef::You if matches!(&effect, Effect::May(e) if matches!(**e, Effect::TapOrUntap { .. })) => {
                    effect
                }
                PlayerRef::You if matches!(&effect, Effect::AttachAny { .. }) => effect,
                PlayerRef::You if matches!(&effect,Effect::EachTarget(e) if matches!(e.as_ref(),Effect::May(_))) => {
                    effect
                }
                PlayerRef::You => Effect::May(Box::new(effect)),
                who => Effect::PlayerMay {
                    who,
                    effect: Box::new(effect),
                },
            };
            body = match body {
                Body::Effect(m) => Body::Effect(Mode {
                    targets: m.targets,
                    effect: wrap(m.effect),
                    groups: m.groups,
                }),
                modal => {
                    self.block("trig:optional-modal");
                    modal
                }
            };
        }
        let when = if action_limit.is_some() {
            Trigger::UntilActionTaken(Box::new(when))
        } else {
            when
        };
        // D-1813. A hand-cast instant and a hand-cast sorcery
        // are distinct in the supported card pool. Each branch
        // announces its own graveyard target of the other type.
        // Never split a shared limit, or two overlapping events.
        fn recast_branch(event: &Trigger, body: &Body) -> Option<CardType> {
            let Trigger::Cast {
                by: Who::You,
                types,
                spells,
                nth: None,
                copies: false,
            } = event
            else {
                return None;
            };
            let [spell] = spells.as_slice() else {
                return None;
            };
            let [kind @ (CardType::Instant | CardType::Sorcery)] = spell.types.as_slice() else {
                return None;
            };
            let mut origin = spell_event_origin("wasCastFromYourHandByYou")?;
            origin.caster_zone = false;
            let Body::Effect(mode) = body else {
                return None;
            };
            if types.is_empty()
                && *spell
                    == (Selector {
                        types: vec![*kind],
                        cast: Some(origin),
                        ..Selector::default()
                    })
                && matches!(
                    mode.effect,
                    Effect::PlayNow {
                        from: PlaySource::GraveyardTargets { .. },
                        free: false,
                        ..
                    }
                )
                && TargetGroup::optional_graveyard_spell(&mode.targets, &mode.groups)
                && matches!(&mode.targets[0],TargetFilter::CardInGraveyard{cards,..} if cards.types[0]!=*kind)
            {
                Some(*kind)
            } else {
                None
            }
        }
        let separate = join_by_body
            && !once_each_turn
            && intervening_if.is_none()
            && recast_branch(&when, &body).is_some_and(|kind| {
                out.iter().any(|(_, _, ability)| {
                    let AbilityDef::Triggered {
                        when,
                        body,
                        once_each_turn: false,
                        intervening_if: None,
                    } = ability
                    else {
                        return false;
                    };
                    recast_branch(when, body).is_some_and(|other| other != kind)
                })
            });
        if join_by_body && !separate {
            // One printed ability, "whenever X or Y" (CR 603.1b): the same effect, the
            // same intervening "if", the same "may" — then the events are one ability's.
            let same = out.iter_mut().find_map(|(_, _, a)| match a {
                AbilityDef::Triggered {
                    when: w,
                    intervening_if: i,
                    body: b,
                    once_each_turn: _,
                } if *i == intervening_if && *b == body => Some(w),
                _ => None,
            });
            // (Its effect made abilities of its own — a delayed one —: not the same.)
            let same = same.filter(|_| self.granted.len() == granted_before);
            match same {
                Some(w) => {
                    let first = std::mem::replace(w, Trigger::Any(Vec::new()));
                    *w = match first {
                        Trigger::Any(mut v) => {
                            v.push(when);
                            Trigger::Any(v)
                        }
                        one => Trigger::Any(vec![one, when]),
                    };
                }
                // (A first line that didn't compile has said why already.)
                None if before > 0 => {}
                None => self.block("trig:Secondary-alone"),
            }
            return;
        }
        let ability = AbilityDef::Triggered {
            when,
            intervening_if,
            body,
            once_each_turn,
        };
        // CR 702.186. The permanent gains the ability. A trigger
        // on the stack is independent of the source (CR 113.7a).
        let ability = if infinity {
            let indices = self.give(vec![ability]);
            AbilityDef::Static {
                affected: Affected::This,
                only_if: Some(Condition::Harnessed),
                effects: vec![ContinuousEffect::GrantAbilities(indices)],
            }
        } else {
            ability
        };
        out.push((line, exec, ability));
    }
}
