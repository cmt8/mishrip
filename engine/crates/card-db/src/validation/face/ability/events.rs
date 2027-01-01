//! Combat, zone changes and information retained by delayed effects.

use super::{AbilityCheck, Origin, Slot};
use crate::validation::body::{graveyard_event_limits, valid_graveyard_cast_links};
use crate::validation::face::{FaceFacts, Grants};
use crate::validation::links::{
    attack_with_token_payment, attacker_power_dig, graveyard_return, observes_spell_x,
    pays_x_after_damage,
};
use crate::validation::targets::selector;
use card_model as cm;
use card_model::{
    AbilityDef, Amount, Body, CardType, Condition, Cost, Effect, Layout, Mode, ObjRef, PlayerRef,
    TargetFilter, TargetRef, Trigger, Who,
};

/// CR 508.5. Only a trigger on this attacker may ask for its
/// current or last defending player during resolution.
fn defender_graveyard(a: &AbilityDef) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::Unblocked(cm::ObjFilter::This)
            | Trigger::UnblockedAgainstPlayer(cm::ObjFilter::This)
            | Trigger::BecomesBlocked(cm::ObjFilter::This)
            | Trigger::Attacks(cm::ObjFilter::This)
            | Trigger::AttacksAlone(cm::ObjFilter::This)
            | Trigger::AttacksWhen {
                attacker: cm::ObjFilter::This,
                ..
            },
        body: Body::Effect(mode),
        ..
    } = a
    else {
        return false;
    };
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(&mode.effect, Effect::LoseLife {
            who: PlayerRef::DefendingPlayer, amount: Amount::PerPlayer(inner)
        } if matches!(inner.as_ref(), Amount::CardsIn { zone: cm::CardZone::Graveyard, cards }
            if cards.as_slice() == [cm::Selector { controller: Who::You, ..Default::default() }]))
}

impl AbilityCheck<'_> {
    pub(super) fn combat_references(&self, p: &mut Vec<String>) {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts { c, .. } = self.face.facts;
        let Grants {
            delayed,
            reflexive,
            reflexive_counter,
            ..
        } = &self.face.grants;
        // CR 508.4. An attacker from hand or library can retain the
        // player attacked only when the declaration supplies one.
        let attacking_look = matches!(a,AbilityDef::Triggered {
            when: Trigger::Attacks(card_model::ObjFilter::This |
                card_model::ObjFilter::Matching(card_model::Selector { controller: card_model::Who::You, .. })),
            body: Body::Effect(mode), ..
        } if mode.targets.is_empty() && mode.groups.is_empty() && mode.effect.attacking_look().is_some())
            || matches!(a,AbilityDef::Triggered {
            when: Trigger::PlayerAttacks { by:card_model::Who::You,with:None,at_least:1 },
            intervening_if: None, body: Body::Effect(mode), ..
        } if mode.targets.is_empty() && mode.groups.is_empty() && mode.effect.scry_attack_grants().is_some());
        let damage_return = matches!(a, AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(cm::ObjFilter::This),
                to: cm::DamageTo::Player(Who::Any),
                combat: Some(true),
                per: cm::DamagePer::Each,
            },
            intervening_if: None, body: Body::Effect(mode), ..
        } if mode.returns_attacking_damaged_player());
        if rules.has(|item| matches!(item, cm::CardDest::BattlefieldAttacking { .. }))
            && !damage_return
            && !graveyard_return(c, a)
            && !attacking_look
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Attacks(card_model::ObjFilter::This)
                        | Trigger::AttacksWhen {
                            attacker: card_model::ObjFilter::This,
                            ..
                        },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("entering tapped and attacking requires a supported attack trigger".into()),
            );
        }
        let attack_roll = matches!(a,AbilityDef::Triggered{
            when:Trigger::Attacks(cm::ObjFilter::This),intervening_if:None,
            body:Body::Effect(Mode{targets,groups,effect:Effect::RollDice(roll)}),..
        } if targets.is_empty() && groups.is_empty() && roll.highest_only && roll.tally.is_some());
        if rules.has(|item| matches!(item, cm::Effect::RollDice(roll) if roll.highest_only && roll.tally.is_some()))
            && !attack_roll
        {
            p.push(
                self.slot
                    .at("a highest attack roll requires this creature's attack trigger".into()),
            );
        }
        let uses_defender = |effect: &Effect| {
            matches!(
                effect,
                Effect::DefendingPlayerSacrificesWeakest | Effect::MatchDefenderHandOrPutCreature
            )
        };
        if rules.has(|e| matches!(e, Effect::DiscardOrSacrificeWithDefender))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Attacks(cm::ObjFilter::This),
                intervening_if: None,
                body: Body::Effect(mode),
                ..
            } if *mode == Mode::discard_or_sacrifice_for_lands())
        {
            p.push(self.slot.at("joint discard or sacrifice requires this creature's attack and the draw for land cards in graveyards".into()));
        }
        if rules.has(uses_defender)
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Attacks(cm::ObjFilter::This),
                intervening_if: None,
                body: Body::Effect(Mode { targets, groups, effect }),
                ..
            } if targets.is_empty() && groups.is_empty() && uses_defender(effect))
        {
            p.push(
                self.slot.at(
                    "this defending player instruction requires the attacker's untargeted trigger"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::DefendingPlayer))
            && !attack_roll
            && !matches!(a,AbilityDef::Triggered{when:Trigger::Attacks(card_model::ObjFilter::This)
                | Trigger::AttacksAlone(card_model::ObjFilter::This)
                | Trigger::AttacksWhen { attacker: card_model::ObjFilter::This, .. },
                body:Body::Effect(mode),..} if mode.targets.is_empty() && mode.groups.is_empty()
                    && (mode.effect.defender_draw_offer().is_some() ||
                        matches!(mode.effect, Effect::Clash { with: Some(PlayerRef::DefendingPlayer), .. })))
            && !defender_graveyard(a)
        {
            p.push(self.slot.at("a defending player reference requires this attacker's draw offer, clash, graveyard-based life loss or highest roll".into()));
        }
        if rules.has(|item| matches!(item, cm::Picker::DefendingPlayer))
            && !matches!(a,AbilityDef::Triggered{when:Trigger::Attacks(card_model::ObjFilter::This)
                | Trigger::AttacksAlone(card_model::ObjFilter::This)
                | Trigger::AttacksWhen { attacker: card_model::ObjFilter::This, .. },
                body:Body::Effect(mode),..} if mode.targets.is_empty() && mode.groups.is_empty()
                    && (mode.effect.defender_return_filter().is_some()
                        || mode.effect.defender_reanimate_type().is_some()))
        {
            p.push(self.slot.at(
                "a defending picker requires this permanent's attack and graveyard return".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::CardDest::AttackDefenderOrWalker))
            && !matches!(a,AbilityDef::Triggered{when:Trigger::Attacks(card_model::ObjFilter::This),
                body:Body::Effect(mode),..} if mode.targets.is_empty() && mode.groups.is_empty())
        {
            p.push(self.slot.at("putting a defender's creature into combat requires this permanent's attack trigger".into()));
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::CardDest::BattlefieldAttacking {
                    fixed_defender: true,
                    ..
                }
            )
        }) && !damage_return
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::AttacksWhen { check, .. }, ..
            } if matches!(**check,card_model::AttackCheck::Against(
                card_model::Attacked::Player(card_model::Who::Opponent)|card_model::Attacked::PlayerWithLands(1..)
            )))
        {
            p.push(self.slot.at(
                "a fixed attack destination requires an attack or combat damage to the specified player".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::AttackAssignment::AttackedOpponent))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::OpponentAttacked(_) | Trigger::AttackEachPlayer { .. },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("an assigned defender needs a direct attack against an opponent".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::CreatureToughnessAtMostCount(..)))
            && !(granted
                && reflexive.contains(&i)
                && matches!(a,AbilityDef::Triggered{
                body:Body::Effect(mode),..
            } if matches!(mode.targets.as_slice(), [TargetFilter::CreatureToughnessAtMostCount(what)]
                if what.simple_branch() && !what.other && !what.only_source) && mode.groups.is_empty()))
        {
            p.push(
                self.slot
                    .at("a counted toughness ceiling requires a single reflexive target".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::CreatureExiledThisWay)) {
            let copy = matches!(a,AbilityDef::Triggered {
                when:Trigger::Reflexive,body:Body::Effect(mode),..
            } if mode.targets==[TargetFilter::CreatureExiledThisWay]
              && matches!(mode.groups.as_slice(),[card_model::TargetGroup{first:0,count:1,min:0,variable:None,..}])
              && matches!(&mode.effect,Effect::CopyPermanent{what:card_model::CopyWhat::Obj(ObjRef::Target(0)),
                    count:Amount::Fixed(1),except,..} if except==&[card_model::CopyExcept::ArtifactOnly]));
            let after_exile = matches!(c.spell_ability(),Some(Body::Effect(Mode {
                effect:Effect::IfDone { first,then },..
            })) if matches!(then.as_ref(),Effect::DelayedTrigger{
                ability,window:card_model::DelayWindow::Reflexive,objects:Some(ObjRef::Noted),..
            } if usize::from(*ability)==i) && matches!(first.as_ref(), Effect::Note(moved)
                if matches!(moved.as_ref(),Effect::MoveAll {
                from:card_model::CardZone::Graveyard,to:card_model::CardDest::Exile,..})));
            if !(granted && reflexive.contains(&i) && copy && after_exile) {
                p.push(
                    self.slot.at(
                        "an exiled creature copy needs the reflexive trigger of a graveyard exile"
                            .into(),
                    ),
                );
            }
        }
        let army_damage = rules.has(|item| matches!(item, cm::Amount::AmassedPower));
        if rules.has(|item| matches!(item, cm::TargetFilter::CreatureAtMostArmyPower { .. }))
            || army_damage
        {
            let single_target = matches!(a, AbilityDef::Triggered {
                when: Trigger::Reflexive, body: Body::Effect(mode), ..
            } if mode.groups.is_empty() && if army_damage {
                mode.targets.len() == 1 && matches!(&mode.effect, Effect::DealDamage {
                    by:card_model::DamageBy::This, to:card_model::TargetRef::Target(0),
                    amount:Amount::AmassedPower,
                })
            } else {
                matches!(mode.targets.as_slice(), [TargetFilter::CreatureAtMostArmyPower { .. }])
            });
            let after_amass = c.abilities.iter().any(|parent| {
                let body = match parent {
                    AbilityDef::Triggered { body, .. } => body,
                    AbilityDef::Spell(body) if army_damage => body,
                    _ => return false,
                };
                let Body::Effect(Mode { effect: Effect::Seq(steps), .. }) = body else { return false };
                let [Effect::Note(first), Effect::If { then, .. }] = steps.as_slice() else { return false };
                matches!(first.as_ref(), Effect::Amass { .. })
                    && matches!(then.as_ref(), Effect::DelayedTrigger {
                        ability, window: card_model::DelayWindow::Reflexive, objects: Some(ObjRef::Noted), ..
                    } if usize::from(*ability) == i)
            });
            if !(granted && reflexive.contains(&i) && single_target && after_amass) {
                p.push(
                    self.slot
                        .at("an Army power reference requires a single Army from amass".into()),
                );
            }
        }
        if rules.has(|item|matches!(item,cm::TargetFilter::DefendersCreatureWithLesserPower))
            && !(granted && reflexive_counter.contains(&i) && c.abilities.iter().any(|parent|{
                use card_model::ObjFilter::This;
                matches!(parent, AbilityDef::Triggered {
                    when: Trigger::Attacks(This) | Trigger::AttacksAlone(This) |
                        Trigger::AttacksWhen{attacker:This,..} | Trigger::BecomesBlocked(This) | Trigger::Unblocked(This),
                    body:Body::Effect(Mode {effect: Effect::DelayedTrigger {
                        ability, window:card_model::DelayWindow::ReflexiveCounter(_),..
                    },..}),..
                } if usize::from(*ability)==i)
            }))
        {
            p.push(self.slot.at("lesser power target requires a defender from the parent attack".into()));
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::AttackingOtherOpponents))
            && !matches!(a,AbilityDef::Triggered{
                when:Trigger::AttacksWhen {attacker:card_model::ObjFilter::This,check},
                body:Body::Effect(m),..
            } if **check==card_model::AttackCheck::Against(card_model::Attacked::Player(card_model::Who::Any))
                && m.targets.is_empty() && m.groups.is_empty()
                && matches!(&m.effect,Effect::Seq(steps) if matches!(steps.as_slice(),
                    [Effect::Note(copy), Effect::DelayedTrigger{objects:Some(ObjRef::Noted),window:card_model::DelayWindow::Next,..}]
                    if matches!(copy.as_ref(),Effect::CopyPermanent {
                        what:card_model::CopyWhat::AttackingOtherOpponents,count:Amount::Fixed(1),tapped:true,attacking:true,gains,except
                    } if gains.is_empty() && except==&[card_model::CopyExcept::NotLegendary]))))
        {
            p.push(
                self.slot.at(
                    "copies for other opponents require this permanent to attack a player".into(),
                ),
            );
        }
        if (rules.has(|item| matches!(item, cm::TargetFilter::NontokenAttackingPlayer))
            || rules.has(|item| matches!(item, cm::CopyWhat::AttackingSamePlayer)))
            && !matches!(a, AbilityDef::Triggered{when:Trigger::AttackEachPlayer{..}, body:Body::Effect(m), ..}
                if m.targets==[TargetFilter::NontokenAttackingPlayer] && m.groups.is_empty()
                    && matches!(&m.effect,Effect::Seq(steps) if matches!(steps.as_slice(),
                        [Effect::Note(copy), Effect::DelayedTrigger{objects:Some(ObjRef::Noted),window:card_model::DelayWindow::Next,..}]
                        if matches!(copy.as_ref(),Effect::CopyPermanent{what:card_model::CopyWhat::AttackingSamePlayer,
                            count:Amount::Fixed(1),tapped:true,attacking:true,gains,except}
                            if gains.is_empty() && matches!(except.as_slice(),[card_model::CopyExcept::SetPT{..}])))))
        {
            p.push(
                self.slot
                    .at("copying an attacker needs a single attack on that player".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::AttackedPlayersCreature))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::AttackEachPlayer { .. } | Trigger::OpponentAttacked(_),
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("target controller must be the player attacked".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::DamagedPlayersArtifactOrEnchantment))
            || rules
                .has(|item| matches!(item, cm::TargetFilter::DamagedPlayersPlaneswalkerOrCreature))
        {
            let single_target = matches!(a, AbilityDef::Triggered {
                when: Trigger::Reflexive, body: Body::Effect(mode), ..
            } if mode.groups.is_empty() && matches!((mode.targets.as_slice(), &mode.effect),
                ([TargetFilter::DamagedPlayersArtifactOrEnchantment],
                    Effect::Destroy { what: ObjRef::Target(0) } | Effect::Exile { what: ObjRef::Target(0) })
                | ([TargetFilter::DamagedPlayersPlaneswalkerOrCreature],
                    Effect::Destroy { what: ObjRef::Target(0) })));
            let after_combat=c.abilities.iter().any(|parent| matches!(parent, AbilityDef::Triggered {
                when:Trigger::Damage{to:card_model::DamageTo::Player(_),combat:Some(true),
                    per:card_model::DamagePer::Each | card_model::DamagePer::Recipient,..},
                body:Body::Effect(Mode{effect:Effect::Pay {who:card_model::PlayerRef::You,paid,..},..}),..
            } if matches!(paid.as_ref(),Effect::DelayedTrigger{
                ability,window:card_model::DelayWindow::Reflexive,..
            } if usize::from(*ability)==i)));
            if !(granted && reflexive.contains(&i) && single_target && after_combat) {
                p.push(
                    self.slot
                        .at("a reflexive target requires the player dealt combat damage".into()),
                );
            }
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::EntrantsSharedTypeExchange))
            && !a.entrant_chooses_exchange()
        {
            p.push(
                self.slot
                    .at("the entering permanent's controller chooses one exchange target".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::PermanentChosenByDamagedPlayer(_)))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Damage {
                    to: cm::DamageTo::Player(_),
                    combat: Some(true),
                    per: cm::DamagePer::Each,
                    ..
                },
                body: Body::Effect(Mode { targets,groups,effect: Effect::Destroy { what: ObjRef::Target(0) } }),
                ..
            } if groups.is_empty() && matches!(targets.as_slice(),
                [TargetFilter::PermanentChosenByDamagedPlayer(filters)] if filters.as_slice()==[cm::Selector {
                    not_types:vec![CardType::Land],controller:Who::Opponent,..Default::default()
                }]))
        {
            p.push(self.slot.at(
                "the player dealt combat damage chooses one opposing nonland permanent".into(),
            ));
        }
        // D-2467. The target controller and the owner whose cards
        // are counted must come from the same combat damage event.
        let marked_exile = !granted
            && matches!(a,
                AbilityDef::Triggered {
                    when: Trigger::Damage {
                        by: Some(card_model::ObjFilter::This),
                        to: card_model::DamageTo::Player(Who::Any),
                        combat: Some(true),
                        per: card_model::DamagePer::Each,
                    },
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(mode),
                } if mode.marked_exile_loss().is_some()
            );
        if !marked_exile
            && rules
                .has(|item| matches!(item, cm::Condition::TriggeringPlayerOwnsMarkedExile { .. }))
        {
            p.push(
                self.slot
                    .at("marked exile loss requires a combat exile and source shuffle".into()),
            );
        }
        if !marked_exile
            && rules.has(|item| matches!(item, cm::TargetFilter::DamagedPlayersCreature))
            && !matches!(a,
                AbilityDef::Triggered{when:Trigger::Damage{to:card_model::DamageTo::Player(_),
                    combat:Some(true),per:card_model::DamagePer::Each | card_model::DamagePer::Recipient,..},body,..}
                    if body.modes().iter().all(|m| !m.targets.contains(&TargetFilter::DamagedPlayersCreature)
                        || (m.targets==[TargetFilter::DamagedPlayersCreature] && m.groups.is_empty()
                            && matches!(m.effect,Effect::Goad{what:ObjRef::Target(0)})))
            )
        {
            p.push(
                self.slot
                    .at("target controller must be the player dealt combat damage".into()),
            );
        }
        // D-988. Each target in the group takes its owner from the
        // same player fact, including while targets are changed.
        if rules.has(|item| matches!(item, cm::TargetFilter::EventPlayersGraveyard { .. }))
            && !matches!(a,
            AbilityDef::Triggered { when, body, .. } if body.modes().iter().all(|mode|
                mode.targets.iter().all(|filter| match filter {
                    TargetFilter::EventPlayersGraveyard { cards, defender } =>
                        cards.controller == card_model::Who::Any && cards.mana_value_test.is_none()
                        && when.events().iter().all(|t| if *defender {
                            matches!(t, Trigger::Attacks(_) | Trigger::AttacksAlone(_) | Trigger::AttacksWhen { .. } | Trigger::BecomesBlocked(_) | Trigger::Unblocked(_))
                        } else {
                            matches!(t, Trigger::Damage { to: card_model::DamageTo::Player(_) | card_model::DamageTo::RememberedPlayer | card_model::DamageTo::PlayerWithMoreLands,
                                per: card_model::DamagePer::Each | card_model::DamagePer::Recipient, .. })
                                || (granted && matches!(t, Trigger::Reflexive)
                                    && matches!(mode.variable_targets(),Some(card_model::VariableTargets::TotalManaValue {
                                        limit:card_model::TargetManaLimit::TriggeringAmount, ..
                                    }))
                                    && delayed.iter().filter(|&&id| id == i).count() == 1
                                    && c.abilities.iter().any(|parent| pays_x_after_damage(parent, i)))
                        }),
                    _ => true,
                })))
        {
            p.push(
                self.slot.at(
                    "targeted graveyard requires a defending player or a damage recipient".into(),
                ),
            );
        }
        // D-474. Neither the player's graveyard nor the payment
        // permission can exist independently of this damage trigger.
        if (rules.has(|item| matches!(item, cm::TargetFilter::DamagedPlayersCard))
            || rules.has(|item| matches!(item, cm::PlaySource::GraveyardAnyMana)))
            && !matches!(a,
                AbilityDef::Triggered{when:Trigger::Damage{to:card_model::DamageTo::Player(_),combat:Some(true),..},body:Body::Effect(mode),..}
                    if mode.targets==[TargetFilter::DamagedPlayersCard] && mode.groups.is_empty()
                        && matches!(mode.effect,Effect::PlayNow{from:card_model::PlaySource::GraveyardAnyMana,..})
            )
        {
            p.push(self.slot.at(
                "the targeted graveyard must be that of the player dealt combat damage".into(),
            ));
        }
        if !graveyard_event_limits(a) {
            p.push(self.slot.at("a graveyard target bounded by damage or mana spent needs its own combat hit or entry trigger".into()));
        }
    }

    pub(super) fn departures(&self, origin: &Origin, p: &mut Vec<String>) {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts { c, .. } = self.face.facts;
        let Origin {
            watches_departure, ..
        } = *origin;
        if rules.has(|item| {
            matches!(
                item,
                cm::TargetFilter::OtherGraveyardCreatureWithLesserToughness
            )
        }) && (granted || !a.targets_lesser_graveyard_creature())
        {
            p.push(
                self.slot.at(
                    "the lesser toughness target requires one death and an optional return to hand"
                        .into(),
                ),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
            )
        }) && (granted || !a.targets_by_dying_power())
        {
            p.push(self.slot.at("the power-limited return requires the source's own death and one mandatory graveyard target".into()));
        }
        // D-748. The target comparison is checked live only
        // for an ability that targets a card in your graveyard.
        // D-1627. The limited card can be one of several targets.
        // Only its own selector may contain the live comparison.
        let grave_limits = rules.count(|item| matches!(item, cm::ManaValueTest::AtMostSourcePower))
            + rules.count(|item| matches!(item, cm::ManaValueTest::AtMostLifeGained))
            + rules.count(|item| matches!(item, cm::ManaValueTest::AtMostLifeLost));
        if grave_limits > 0
            && !(grave_limits == 1
                && matches!(a, AbilityDef::Triggered { body: Body::Effect(mode), .. }
                    if mode.targets.iter().any(|t| matches!(t, TargetFilter::CardInGraveyard { cards, whose: Who::You }
                        if matches!(cards.mana_value_test.as_deref(),Some(card_model::ManaValueTest::AtMostSourcePower | card_model::ManaValueTest::AtMostLifeGained | card_model::ManaValueTest::AtMostLifeLost))
                            && cards.mana_value_at_most.is_none() && cards.one_of.is_empty()))))
        {
            p.push(self.slot.at("a live graveyard mana value limit requires a single card in your graveyard targeted by your triggered ability".into()));
        }
        if rules.has(|item| matches!(item, cm::ManaValueTest::AtMostGraveyardPermanents))
            && !(rules.count(|item| matches!(item, cm::ManaValueTest::AtMostGraveyardPermanents))
                == 1
                && matches!(a, AbilityDef::Spell(Body::Effect(mode))
                    if matches!(mode.targets.as_slice(), [TargetFilter::CardInGraveyard { cards, whose: Who::You }]
                        if matches!(cards.mana_value_test.as_deref(), Some(card_model::ManaValueTest::AtMostGraveyardPermanents))
                            && cards.mana_value_at_most.is_none()
                            && cards.mana_value_min.is_none() && cards.mana_value_max.is_none() && cards.one_of.is_empty())))
        {
            p.push(
                self.slot.at(
                    "a permanent card count requires a spell targeting one card in your graveyard"
                        .into(),
                ),
            );
        }
        // D-1764. The attacker provides a live, exclusive limit.
        if rules.has(|item| matches!(item, cm::ManaValueTest::BelowSourcePower))
            && !(rules.count(|item| matches!(item, cm::ManaValueTest::BelowSourcePower)) == 1
                && matches!(a, AbilityDef::Triggered { when: Trigger::Attacks(card_model::ObjFilter::This), body: Body::Effect(mode), .. }
                    if matches!(mode.targets.as_slice(), [TargetFilter::CardInGraveyard { cards, whose: Who::Any }]
                        if matches!(cards.mana_value_test.as_deref(),Some(card_model::ManaValueTest::BelowSourcePower))
                            && cards.mana_value_at_most.is_none() && cards.one_of.is_empty())))
        {
            p.push(self.slot.at("a strict power limit requires a graveyard target of the attacking source's trigger".into()));
        }
        // D-749. Both comparisons need their specific target kind.
        // D-204 also checks that each triggering event supplies a spell.
        if rules.has(|item| matches!(item, cm::ManaValueTest::AtMostControlledSubtype(..)))
            && !(rules.count(|item| matches!(item, cm::ManaValueTest::AtMostControlledSubtype(..)))
                == 1
                && matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..}
                if matches!(mode.targets.as_slice(),[TargetFilter::SpellMatching(s)]
                    if matches!(s.mana_value_test.as_deref(),Some(card_model::ManaValueTest::AtMostControlledSubtype(kind)) if !kind.is_empty()))))
        {
            p.push(
                self.slot.at(
                    "a live subtype count requires a spell target of a triggered ability".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::ManaValueTest::AtMostTriggeringSpellManaValue))
            && !(rules
                .count(|item| matches!(item, cm::ManaValueTest::AtMostTriggeringSpellManaValue))
                == 1
                && matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..}
                if matches!(mode.targets.as_slice(),[TargetFilter::Permanent(sels)]
                    if matches!(sels.as_slice(),[s] if matches!(s.mana_value_test.as_deref(),Some(card_model::ManaValueTest::AtMostTriggeringSpellManaValue))))))
        {
            p.push(
                self.slot
                    .at("a triggering spell's mana value requires a permanent target".into()),
            );
        }
        // D-1758. Check both halves of the gained trigger.
        if rules.has(|item| matches!(item, cm::Trigger::EntersWhileInExile(..)))
            || rules.has(|item| matches!(item, cm::Effect::ReturnFromExileAndDraw(..)))
        {
            let kind = match a {
                AbilityDef::Triggered {
                    body:
                        Body::Effect(Mode {
                            effect: Effect::ChooseOne { options, .. },
                            ..
                        }),
                    ..
                } => match options.last() {
                    Some(Effect::ReturnFromExileAndDraw(kind)) => Some(*kind),
                    _ => None,
                },
                _ => None,
            };
            if !granted
                || !kind.is_some_and(|k| *a == card_model::exiled_land_trigger(k))
                || !c
                    .abilities
                    .contains(&card_model::exile_with_entry_trigger(i as u16))
            {
                p.push(
                    self.slot
                        .at("the counter and return require a linked exile grant".into()),
                );
            }
        }
        // D-1240. Only the paired printed ability can return itself.
        if rules.has(|item| matches!(item, cm::Trigger::UnblockedWhileInExile(..)))
            || rules.has(|item| matches!(item, cm::Effect::ThisExiledCardAttacks))
        {
            let valid = matches!(a,AbilityDef::Triggered {
                when: Trigger::UnblockedWhileInExile(card_model::ObjFilter::Matching(s)),
                once_each_turn:false, intervening_if:None,
                body:Body::Effect(Mode {targets,groups,effect:Effect::ThisExiledCardAttacks}),
            } if targets.is_empty() && groups.is_empty()
                && s.types==[CardType::Creature] && s.controller==Who::You);
            if !valid || granted || !c.card_types.contains(&CardType::Creature) {
                p.push(
                    self.slot.at(
                        "an attack from exile must follow one of your unblocked creatures".into(),
                    ),
                );
            }
        }
        // D-456, D-1237. One permanent's last known mana value.
        // The exclusion also needs its new graveyard identity.
        if rules.has(|item| {
            matches!(
                item,
                cm::ManaValueTest::LessThanDeparted | cm::ManaValueTest::LessThanDepartedOther
            )
        }) {
            let valid = if let AbilityDef::Triggered {
                when,
                body: Body::Effect(mode),
                ..
            } = a
                && let [
                    TargetFilter::CardInGraveyard {
                        cards,
                        whose: Who::You,
                    },
                ] = mode.targets.as_slice()
            {
                // "This or another" may be one ability watching two
                // distinct events. Each must yield the same binding.
                let events = when.events();
                !events.is_empty()
                    && events
                        .iter()
                        .all(|t| match cards.mana_value_test.as_deref() {
                            Some(card_model::ManaValueTest::LessThanDeparted) => {
                                matches!(t, Trigger::Dies(_) | Trigger::Sacrifices { .. })
                            }
                            Some(card_model::ManaValueTest::LessThanDepartedOther) => {
                                matches!(t, Trigger::Dies(_))
                            }
                            _ => false,
                        })
                    && mode.groups.is_empty()
                    && cards.mana_value_at_most.is_none()
                    && cards.mana_value_min.is_none()
                    && cards.mana_value_max.is_none()
                    && cards.one_of.is_empty()
            } else {
                false
            };
            if !valid
                || rules.count(|item| {
                    matches!(
                        item,
                        cm::ManaValueTest::LessThanDeparted
                            | cm::ManaValueTest::LessThanDepartedOther
                    )
                }) != 1
            {
                p.push(
                    self.slot
                        .at("a lesser mana value target needs a single departed permanent".into()),
                );
            }
        }
        if rules.has(|item| matches!(item, cm::Effect::UnlessTapEntrant(..)))
            && (granted || !a.asks_entrant_to_tap())
        {
            p.push(
                self.slot
                    .at("a tap payment needs an untapped entrant controlled by an opponent".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                Effect::PlayerLasting {
                    who: PlayerRef::TriggeringController,
                    ..
                }
            )
        }) && (granted
            || !matches!(a,
                AbilityDef::Triggered {
                    when: Trigger::Damage {
                        by: Some(cm::ObjFilter::Matching(dealer)),
                        to:cm::DamageTo::EnchantedPlayer | cm::DamageTo::Player(_),
                        per:cm::DamagePer::Each, combat:Some(true),
                    },
                    body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(steps)}), ..
                } if dealer.types==[CardType::Creature] && targets.is_empty() && groups.is_empty()
                    && matches!(steps.as_slice(),[Effect::Note(first),Effect::PlayerLasting { who:PlayerRef::TriggeringController,.. }]
                        if matches!(first.as_ref(), Effect::ExileTop{who:PlayerRef::TriggeringPlayer,count:Amount::Fixed(1)}))
            ))
        {
            p.push(self.slot.at("the dealer's controller needs a single combat damage event and its exiled top card".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::PlayerLasting { .. }))
            && rules.has(|item| {
                matches!(
                    item,
                    cm::Effect::PlayerLasting {
                        who: cm::PlayerRef::TriggeringPlayer,
                        ..
                    }
                )
            })
            && !matches!(a, AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t| matches!(t,
                    Trigger::Attacks(_) | Trigger::AttacksAlone(_) | Trigger::AttacksWhen { .. })))
        {
            p.push(
                self.slot
                    .at("a defending player restriction needs an attack".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Amount::CreaturesRelativeToTrigger { .. }))
            && !matches!(a, AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t| matches!(t,
                    Trigger::Attacks(_) | Trigger::AttacksAlone(_) | Trigger::AttacksWhen { .. }
                    | Trigger::Enters(_) | Trigger::EntersKicked(_) | Trigger::EntersKicker(_))))
        {
            p.push(
                self.slot
                    .at("a creature comparison needs a single attack or entry event".into()),
            );
        }
        if (rules.has(|item| matches!(item, cm::Trigger::MainBeforeMana))
            || rules.has(|item| matches!(item, cm::Amount::TargetLands(..))))
            && (granted
                || !matches!(a, AbilityDef::Triggered {
                when: Trigger::MainBeforeMana, intervening_if: None, once_each_turn: false,
                body: Body::Effect(Mode { targets, groups, effect: Effect::May(add) })
            } if targets == &[TargetFilter::Opponent] && groups.is_empty()
                && matches!(add.as_ref(), Effect::AddManaOf {
                    who: PlayerRef::You, amount: Amount::TargetLands(_), of
                } if of.iter().copied().eq(card_model::Color::ALL.into_iter().map(card_model::ManaType::from_color)))))
        {
            p.push(
                self.slot
                    .at("main phase mana requires one opposing target and a single color".into()),
            );
        }
        if matches!(a,AbilityDef::Triggered{when:Trigger::AttackEachPlayer{with,at_least},..}
            if *at_least==0 || with.types!=[card_model::CardType::Creature] || with.controller!=Who::You)
        {
            p.push(
                self.slot.at(
                    "per-player attack groups require a positive number of creatures you control"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Trigger::NoManaEntryGroup(..)))
            && (granted
                || !matches!(a,AbilityDef::Triggered{
                when:Trigger::NoManaEntryGroup(card_model::ObjFilter::Matching(s) | card_model::ObjFilter::ThisOr(s)),
                intervening_if:None,once_each_turn:false,..
            } if s.types==[CardType::Creature] && s.controller==Who::You && s.token==Some(false)))
        {
            p.push(self.slot.at(
                "an entry payment check needs one group of nontoken creatures you control".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Trigger::OpponentsLoseExactly(0))) {
            p.push(self.slot.at("a loss of life must be positive".into()));
        }
        if let AbilityDef::Triggered {
            when: Trigger::ControlsNone(what),
            intervening_if,
            once_each_turn,
            body,
        } = a
        {
            if !granted
                || intervening_if.is_some()
                || *once_each_turn
                || what.controller != card_model::Who::You
                || what.chosen.is_some()
                || !what.asks_only_characteristics()
                || !matches!(body, Body::Effect(Mode{targets,groups,effect:Effect::Exile{what:card_model::ObjRef::This}}) if targets.is_empty() && groups.is_empty())
            {
                p.push(
                    self.slot
                        .at("an absence trigger must be granted and exile itself".into()),
                );
            }
            selector(what, &mut |s| p.push(self.slot.at(s)));
        }
        if let AbilityDef::Triggered {
            body: Body::Effect(mode),
            ..
        } = a
            && let Some(index) = mode.returning_attacker_grant()
            && !matches!(
                c.granted.get(index as usize),
                Some(AbilityDef::Triggered {
                    when: Trigger::ControlsNone(_),
                    ..
                })
            )
        {
            p.push(
                self.slot
                    .at("the returned attacker requires an absence trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Trigger::ControlThreshold { .. }))
            && (granted
                || !matches!(a, AbilityDef::Triggered {
                when: Trigger::ControlThreshold{what,at_least:1..}, intervening_if:None, once_each_turn:false,
                body:Body::Effect(Mode {targets,groups,..})
            } if targets.is_empty() && groups.is_empty() && what.controller==card_model::Who::You && what.chosen.is_none() && what.asks_only_characteristics()))
        {
            p.push(self.slot.at(
                "a control threshold requires one untargeted state trigger with a positive count"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Trigger::CounterThreshold { .. }))
            && (granted
                || !matches!(a, AbilityDef::Triggered {
            when: Trigger::CounterThreshold {at_least:1..,..}, intervening_if:None, once_each_turn:false,
            body:Body::Effect(Mode { targets,groups,.. })
        } if targets.is_empty() && groups.is_empty()))
        {
            p.push(self.slot.at(
                "a counter threshold needs a positive count and a single untargeted state trigger"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Trigger::NoCounters(..)))
            && (granted
                || !matches!(a, AbilityDef::Triggered {
            when: Trigger::NoCounters(_), intervening_if:None, once_each_turn:false,
            body:Body::Effect(Mode { targets,groups,effect:Effect::IfDone { first,then } })
        } if targets.is_empty() && groups.is_empty() && **first==Effect::SacrificeThis
            && matches!(then.as_ref(),Effect::CreateToken{who:PlayerRef::You,count:Amount::Fixed(1),..})))
        {
            p.push(self.slot.at("a zero-counter state trigger needs a mandatory sacrifice followed by token creation".into()));
        }
        if rules.has(|item| matches!(item, cm::Amount::PerCardStillExiled(..)))
            && (!granted
                || !matches!(a,AbilityDef::Triggered{
            when:Trigger::BeginningOf{step:card_model::TriggerStep::EndStep,whose:Who::You},
            intervening_if:None, once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::DealDamage{
                to:TargetRef::Players(PlayerRef::EachOpponent),
                amount:Amount::PerCardStillExiled(1..), by:card_model::DamageBy::This
            }})
        } if targets.is_empty() && groups.is_empty()))
        {
            p.push(
                self.slot
                    .at("a count of cards still in exile requires delayed end-step damage".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Amount::TargetPowerExcess { .. }))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::Attacks(card_model::ObjFilter::This),
                body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(parts)}),..
            } if groups.is_empty() && (targets==&[TargetFilter::Creature]
                || matches!(targets.as_slice(),[TargetFilter::Permanent(filters)] if matches!(filters.as_slice(),[s] if s.types==[CardType::Creature])))
                && matches!(parts.as_slice(),[
                    Effect::Tap{what:card_model::ObjRef::Target(0)},
                    Effect::PutCounters{what:card_model::ObjRef::This,count:Amount::TargetPowerExcess{slot:0},..}
                ]))
        {
            p.push(self.slot.at(
                "power comparison requires a tapped creature target and counters on the attacker"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Amount::DyingGroupPower))
            && !matches!(a, AbilityDef::Triggered{when,..} if when.grouped_creature_deaths())
        {
            p.push(
                self.slot
                    .at("a group power total requires one group of dying creatures".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::MayReturnSharingPermanentType))
            && !matches!(a,
            AbilityDef::Triggered{
                when:Trigger::Enters(card_model::ObjFilter::Matching(s)),
                body:Body::Effect(card_model::Mode{targets,groups,effect:Effect::MayReturnSharingPermanentType}),..
            } if s.controller==card_model::Who::You && targets.is_empty() && groups.is_empty())
        {
            p.push(self.slot.at(
                "returning a permanent of a shared type needs a single entry under your control"
                    .into(),
            ));
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::PlayerRef::DepartedOwner | cm::PlayerRef::ExceptDepartedOwner
            )
        }) && !(watches_departure && a.departed_owner_loses_game()
            || !granted
                && (a.departed_owner_creates_tokens()
                    || a.departed_owner_draws()
                    || a.departed_owner_loses_life()))
        {
            p.push(self.slot.at(
                "the departed permanent's owner requires one matching death or departure trigger"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::EnteringOwner))
            && !a.entrant_owner_loses_life()
        {
            p.push(self.slot.at(
                "the entering permanent's owner requires one unambiguous entry trigger".into(),
            ));
        }
        // D-1841. Compare the two powers in the effect, after the
        // trigger has gone on the stack regardless of the comparison.
        if rules.has(|item| matches!(item, cm::Condition::EnteringPowerLessThanSource))
            && !matches!(a,AbilityDef::Triggered{when,body:Body::Effect(_),intervening_if:None,..}
                if when.events().iter().all(|t| matches!(t, Trigger::Enters(_) | Trigger::EntersNotByThisAbility(_))))
        {
            p.push(self.slot.at(
                "a power comparison needs one entering permanent and its trigger source".into(),
            ));
        }
        // D-584. The entrant, not its card in any later zone.
        if rules.has(|item| matches!(item, cm::Amount::EnteringStatDifference))
            && !matches!(a,AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t|matches!(t, Trigger::Enters(_) | Trigger::EntersNotByThisAbility(_)
                    | Trigger::Attacks(_) | Trigger::AttacksAlone(_) | Trigger::AttacksWhen{..} | Trigger::Blocks(_))))
        {
            p.push(self.slot.at(
                "a stat difference requires an entering, attacking or blocking creature".into(),
            ));
        }
        if (rules.has(|item| {
            matches!(
                item,
                cm::CardSelectionRule::DistinctAuraWithinEnteringManaValue
            )
        }) || rules.has(|item| matches!(item, cm::Amount::EnteringManaValue)))
            && !matches!(a,AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t|matches!(t, Trigger::Enters(_) | Trigger::EntersNotByThisAbility(_))
                    || (matches!(t, Trigger::FinalChapterResolves | Trigger::Sacrifices { .. })
                        && !rules.has(|item|matches!(item,cm::CardSelectionRule::DistinctAuraWithinEnteringManaValue)))))
        {
            p.push(self.slot.at(
                "this mana value requires an entrant, a sacrificed permanent or a Saga whose final chapter resolved".into(),
            ));
        }
        if rules.has(|s: &cm::Selector| {
            s.mana_value_at_most.as_deref() == Some(&Amount::TriggeringPower)
        }) {
            let linked = match a {
                AbilityDef::Triggered {
                    when: Trigger::Dies(_) | Trigger::DiesWithCounters { .. },
                    ..
                } => !rules.has(attacker_power_dig),
                AbilityDef::Triggered {
                    when: Trigger::Attacks(cm::ObjFilter::This),
                    intervening_if: None,
                    body: Body::Effect(mode),
                    ..
                } => {
                    mode.targets.is_empty()
                        && mode.groups.is_empty()
                        && attacker_power_dig(&mode.effect)
                }
                _ => false,
            };
            if !linked {
                p.push(self.slot.at(
                    "a power limit needs a hand choice after a death or a library choice using this attacker's power".into(),
                ));
            }
        }
        // D-218, D-1441. The subject's last known state supplies
        // its counters and the controllers of its attached Auras.
        if ((rules.has(|item| {
            matches!(
                item,
                cm::Effect::PutDepartedCounters { .. }
                    | cm::Effect::DistributeDepartedCounters(..)
                    | cm::Effect::TokenWithDepartedCounters { .. }
            )
        }) || rules.has(|item| matches!(item, cm::Amount::DepartedCounters(..))))
            || rules.has(|item| matches!(item, cm::Amount::DepartedAurasYouControlled)))
            && !matches!(a, AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t| matches!(t,
                    Trigger::Dies(_) | Trigger::DiesWithCounters { .. } | Trigger::Leaves(_))
                    || (!rules.has(|item|matches!(item,cm::Amount::DepartedAurasYouControlled))
                        && matches!(t, Trigger::ChangesZone {from,one_or_more:false,..}
                            if from == &[card_model::AffectZone::Battlefield]))))
        {
            p.push(self.slot.at(
                "prior counters and attachments need a permanent leaving the battlefield".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::OpponentsOfDepartedController))
            && !matches!(a,AbilityDef::Triggered{when,body:Body::Effect(_),..}
                if when.events().iter().all(|t|matches!(t,Trigger::Dies(_)|Trigger::DiesWithCounters{..})))
        {
            p.push(
                self.slot
                    .at("opponents of a departed controller require one permanent's death".into()),
            );
        }
        if (rules.has(|item| matches!(item, cm::Effect::EachMayDrawExceptCaster))
            || rules.has(|item| matches!(item, cm::PlayerRef::ExceptCaster)))
            && !matches!(a,AbilityDef::Triggered{when,body:Body::Effect(mode),..}
                if when.events().iter().all(|t|matches!(t,Trigger::Cast{copies:false,..}|Trigger::CastTargeting{..}|Trigger::ActiveCast(_) | Trigger::OutsideOwnTurnCast|Trigger::CastUnowned(_)))
                &&mode.targets.is_empty()&&mode.groups.is_empty()
                && (matches!(mode.effect,Effect::Draw{who:PlayerRef::ExceptCaster,amount:Amount::Fixed(1..)} | Effect::EachMayDrawExceptCaster)
                    || mode.effect.copies_for_other_players()))
        {
            p.push(self.slot.at(
                "draws and copies for the other players require a triggering spell's caster".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::TargetFilter::PlayerOtherThanCaster))
            && !matches!(a,AbilityDef::Triggered{when,body:Body::Effect(mode),..}
                if when.events().iter().all(|t|matches!(t,Trigger::Cast{copies:false,..}|Trigger::CastTargeting{..}|Trigger::ActiveCast(_) | Trigger::OutsideOwnTurnCast|Trigger::CastUnowned(_)))
                &&mode.targets==[TargetFilter::PlayerOtherThanCaster]&&mode.groups.is_empty())
        {
            p.push(
                self.slot
                    .at("another player requires the triggering spell's caster".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::DistributeDepartedCounters(..)))
            && !matches!(a,AbilityDef::Triggered {
                when: Trigger::Dies(card_model::ObjFilter::This),
                body: Body::Effect(Mode{targets,groups,effect}),..
            } if targets.is_empty() && groups.is_empty()
                && matches!(match effect {Effect::May(inner)=>inner.as_ref(),other=>other},
                    Effect::DistributeDepartedCounters(_)))
        {
            p.push(
                self.slot
                    .at("a distribution of departed counters needs this permanent's death".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::RevealDrawRemoveCounters(..)))
            && !matches!(a,AbilityDef::Activated {
                body:Body::Effect(Mode{effect:Effect::RevealDrawRemoveCounters(_),targets,groups}), ..
            } if targets.is_empty() && groups.is_empty())
        {
            p.push(
                self.slot
                    .at("a revealed draw removing counters needs one untargeted activation".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::RevealDrawForAttacker))
            && !(c.creature_types.iter().any(|t| t == "Equipment")
                && !granted
                && matches!(a,AbilityDef::Triggered{
                    when: Trigger::Attacks(card_model::ObjFilter::Host),
                    body: Body::Effect(Mode{effect:Effect::RevealDrawForAttacker,targets,groups}),
                    ..
                } if targets.is_empty() && groups.is_empty()))
        {
            p.push(self.slot.at(
                "revealing a draw for an attacker needs the equipped creature's attack".into(),
            ));
        }
        if (rules.has(|item| matches!(item, cm::Effect::DrawWithDamageControllers(..)))
            || rules.has(|item| matches!(item, cm::GroupDealer::OpponentsCreatures)))
            && !matches!(a, AbilityDef::Triggered{
                when: Trigger::PlayersDamaged {
                    by: card_model::GroupDealer::OpponentsCreatures,
                    combat: Some(true), opponents_only:true
                },
                body: Body::Effect(Mode {
                    effect: Effect::DrawWithDamageControllers(1..), targets, groups, ..
                }), ..
            } if targets.is_empty() && groups.is_empty())
        {
            p.push(self.slot.at(
                "a shared draw needs the group of opposing creatures that hit opponents".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Effect::ExileDamagedTop))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::PlayersDamaged {
                        opponents_only: true,
                        ..
                    },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a group exile needs a trigger tracking damaged opponents".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::PrivateDig {
                    library: cm::PlayerRef::TriggeringPlayer,
                    ..
                }
            )
        }) && !matches!(a,AbilityDef::Triggered{when:Trigger::Damage {per,combat:Some(true), to:card_model::DamageTo::Player(_),..},..}
                if *per==card_model::DamagePer::Each || *per==card_model::DamagePer::Recipient && !rules.has(|item|matches!(item,cm::Effect::PrivateDig{source_controller:true,..})))
        {
            p.push(self.slot.at(
                "private combat exile needs a damaged player and an unambiguous beneficiary".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Amount::TriggeringCommanderCasts))
            && !matches!(a, AbilityDef::Triggered { when, .. }
                if granted && when.spent_on_your_commander())
        {
            p.push(self.slot.at(
                "a specific command-zone cast count requires mana spent on your commander".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Amount::TriggeringPlayerLifeShortfall(..)))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    intervening_if: Some(Condition::Compare {
                        amount: Amount::TriggeringPlayerLifeShortfall(1..),
                        ..
                    }),
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("the life difference requires a matching damage condition".into()),
            );
        }
        if rules.count(|item| matches!(item, cm::Amount::ActivationManaFrom(..)))
            != usize::from(a.activation_dice_source().is_some())
        {
            p.push(
                self.slot
                    .at("activation mana requires a roll on the paid ability".into()),
            );
        }
        if rules.count(|item| matches!(item, cm::Amount::CastSnowMana)) != a.snow_mana_amounts() {
            p.push(
                self.slot
                    .at("snow payment requires an instruction of the spell being cast".into()),
            );
        }
        // CR 110.4b, 707.2. Every branch of this trigger must
        // require a permanent spell. Check the entire trigger so
        // neither a generic spell nor a copied ability can supply it.
        if rules.has(|item| matches!(item, cm::Effect::BecomeCastSpell)) {
            let permanent =
                |ty: &card_model::CardType| card_model::KeepByType::PERMANENT_TYPES.contains(ty);
            if !matches!(a,AbilityDef::Triggered{
                when:Trigger::Cast{types,spells,copies:false,..},
                body:Body::Effect(Mode{targets,groups,effect:Effect::BecomeCastSpell}),..
            } if (!types.is_empty()||!spells.is_empty())
                && types.iter().all(permanent)
                && spells.iter().all(|s|(!s.types.is_empty() && s.types.iter().all(permanent)) ||
                    (s.not_types.contains(&card_model::CardType::Instant) && s.not_types.contains(&card_model::CardType::Sorcery)))
                && matches!(targets.as_slice(),[TargetFilter::Creature|TargetFilter::Permanent(_)])
                && matches!(groups.as_slice(),[]|[card_model::TargetGroup{first:0,count:1,min:0..=1,variable:None,division:None,pair:None,one_graveyard:false}])
            ) {
                p.push(self.slot.at("becoming a cast spell requires its permanent spell trigger and a single permanent target".into()));
            }
        }
        if rules.has(|item| matches!(item, cm::PlaySource::HandSharedTypeOrToken { .. }))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Cast { copies: false, .. },
                    body: Body::Effect(Mode {
                        effect: Effect::PlayNow {
                            from: cm::PlaySource::HandSharedTypeOrToken { .. },
                            ..
                        },
                        ..
                    }),
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a shared spell type from hand requires a spell cast trigger".into()),
            );
        }
        // D-1349. The cast spell, including any chosen X, supplies
        // the limit even after the spell has left the stack.
        if rules.has(|item| matches!(item, cm::PlaySource::HandPermanentOrLand))
            && !matches!(a,AbilityDef::Triggered{
            when: Trigger::Cast { by:card_model::Who::You, copies:false, types, spells, nth:None },
            body: Body::Effect(Mode{effect:Effect::PlayNow{from:card_model::PlaySource::HandPermanentOrLand,..},..}),..
        } if types.is_empty() && matches!(spells.as_slice(),[s] if matches!(s.cast,Some(card_model::CastTest{
            from:Some(card_model::AffectZone::Hand),negated:true,any_owner:false,..}))))
        {
            p.push(self.slot.at(
                "a permanent or land from hand requires your cast from outside your hand".into(),
            ));
        }
        // D-1143. Copies have no payment to compare.
        if rules.has(|item| matches!(item, cm::Amount::TriggeringSpellManaShortfall))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Cast {
                        copies: false,
                        nth: None,
                        ..
                    },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a spell payment difference requires a cast trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Amount::TriggeringPlayerSpellCount))
            && !matches!(a, AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t| matches!(t, Trigger::Cast { copies: false, .. } | Trigger::CastTargeting { .. }
                    | Trigger::ActiveCast(_) | Trigger::OutsideOwnTurnCast | Trigger::CastUnowned(_))))
        {
            p.push(
                self.slot
                    .at("a caster's spell count requires a cast trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::DeadForLinkedReturn))
            && !a.death_copy_link().is_some_and(|(kind, slot)| {
                *a == AbilityDef::linked_death_copy(kind, slot)
                    && c.granted.get(usize::from(slot)) == Some(&AbilityDef::token_exile_return())
            })
        {
            p.push(self.slot.at(
                "a death copy needs a linked exile and a matching granted return trigger".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::ReplacePriorTokens))
            && !matches!(a,AbilityDef::Triggered{
                when:Trigger::Enters(card_model::ObjFilter::Matching(_)),
                intervening_if:None,
                body:Body::Effect(Mode{targets,groups,effect:Effect::CopyPermanent{
                    what:card_model::CopyWhat::ReplacePriorTokens,
                    count:Amount::Fixed(1), gains, tapped:false,attacking:false,..
                }}),..
            } if targets.is_empty() && groups.is_empty() && gains.is_empty())
        {
            p.push(
                self.slot
                    .at("replacing prior tokens requires a direct copy of one entrant".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::ExchangeAndRetargetSpell))
            && !matches!(a,AbilityDef::Triggered{
                when:Trigger::Cast{copies:false,..}, body:Body::Effect(Mode{
                    targets, groups, effect:Effect::May(inner)
                }),..
            } if targets.is_empty() && groups.is_empty() && **inner==Effect::ExchangeAndRetargetSpell)
        {
            p.push(self.slot.at(
                "spell exchange requires an optional effect on the spell that was cast".into(),
            ));
        }
    }

    pub(super) fn delayed_references(&self, p: &mut Vec<String>) {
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
        let Grants { delayed, .. } = &self.face.grants;
        // CR 603.7a–c. A legal creature target creates one delayed
        // trigger. Keep both the duration and the event card exact.
        if rules.has(|item| matches!(item, Trigger::RememberedToYourGraveyard)) {
            let registered = c.abilities.iter().any(|parent| {
                let AbilityDef::Activated {
                    from: cm::ActivationZone::Battlefield,
                    body: Body::Effect(mode), ..
                } = parent else {return false;};
                mode.targets == [TargetFilter::Creature]
                    && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::DelayedTrigger {
                        ability, window: cm::DelayWindow::ThisTurn, player: None,
                        amount: None, objects: Some(ObjRef::Target(0)), one: true, every_time: false,
                    } if usize::from(ability) == i)
            });
            if !granted
                || !registered
                || *a != AbilityDef::return_from_your_graveyard()
                || delayed.iter().filter(|&&index| index == i).count() != 1
            {
                p.push(self.slot.at("a return from your graveyard needs a one-turn watch on a single creature target".into()));
            }
        }
        // CR 603.2c, 603.7b. Both alternatives consume a single
        // registration, even if another event happens in response.
        if granted
            && delayed.contains(&i)
            && let AbilityDef::Triggered { when, .. } = a
            && when.watches_spell_or_loyalty()
        {
            let registered = c.abilities.iter().any(|parent| {
                matches!(parent,
                    AbilityDef::Spell(Body::Effect(Mode {
                        targets, groups, effect:Effect::DelayedTrigger {
                            ability, window: cm::DelayWindow::ThisTurn, player:None,
                            amount:None, objects:None, one:false, every_time:false,
                        }
                    })) if usize::from(*ability)==i && targets.is_empty() && groups.is_empty()
                )
            });
            if !instant_or_sorcery
                || !registered
                || delayed.iter().filter(|&&index| index == i).count() != 1
                || !matches!(a, AbilityDef::Triggered {
                    intervening_if:None, once_each_turn:false,
                    body:Body::Effect(Mode { targets, groups, effect }), ..
                } if targets.is_empty() && groups.is_empty()
                    && *effect == Effect::copies_with_new_targets(ObjRef::Triggering,2))
            {
                p.push(self.slot.at("the next instant, sorcery or loyalty activation needs a one-shot spell registration and two copies".into()));
            }
        }
        // D-2381. The tap ability creates one shared listener for
        // both events. Neither a printed trigger nor an ongoing effect
        // has the same lifetime.
        if rules.has(|item| matches!(item, Trigger::NextCastOrActivateWithX))
            && !(granted
                && delayed.iter().filter(|&&index| index == i).count() == 1
                && c.abilities.iter().any(|parent| {
                    matches!(parent, AbilityDef::Mana {
                    then: Some(Effect::DelayedTrigger {
                        ability, window: cm::DelayWindow::ThisTurn, player: None,
                        amount: None, objects: None, one: false, every_time: false,
                    }), ..
                } if usize::from(*ability) == i)
                })
                && matches!(a, AbilityDef::Triggered {
                    when: Trigger::NextCastOrActivateWithX, intervening_if: None, once_each_turn: false,
                    body: Body::Effect(Mode { targets, groups, effect }),
                } if targets.is_empty() && groups.is_empty()
                    && *effect == Effect::copy_triggering_spell_or_ability()))
        {
            p.push(self.slot.at("the next X spell or activation needs a one-shot mana ability registration and one copy".into()));
        }
        // CR 603.7, 608.2h. Require one matching delayed registration
        // from a per-permanent death or sacrifice trigger.
        if rules.has(|item| matches!(item, cm::CopyWhat::DelayedDeparture { .. })) {
            let registered =
                c.abilities.iter().any(|parent| {
                    let AbilityDef::Triggered {
                        when:
                            Trigger::Dies(_)
                            | Trigger::DiesWithCounters { .. }
                            | Trigger::Sacrifices { .. },
                        body:
                            Body::Effect(Mode {
                                targets,
                                groups,
                                effect,
                            }),
                        ..
                    } = parent
                    else {
                        return false;
                    };
                    let effect = match effect {
                        Effect::Pay {
                            who: PlayerRef::You,
                            paid,
                            ..
                        } => paid.as_ref(),
                        other => other,
                    };
                    targets.is_empty()
                        && groups.is_empty()
                        && matches!(effect, Effect::DelayedTrigger {
                        ability, window: card_model::DelayWindow::Next, player: None, amount: None,
                        objects: None, one: false, every_time: false,
                    } if usize::from(*ability) == i)
                });
            if !granted
                || !a.copies_delayed_departure()
                || !registered
                || delayed.iter().filter(|&&index| index == i).count() != 1
            {
                p.push(self.slot.at(
                    "a delayed copy requires one death or sacrifice at the next end step".into(),
                ));
            }
        }
        if !valid_graveyard_cast_links(c, a, i, granted, delayed) {
            p.push(self.slot.at("a graveyard activation grant must watch the same targeted creature card for this turn".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::SacrificeUnlessEnergy))
            && !(granted
                && delayed.iter().filter(|&&index| index == i).count() == 1
                && matches!(a, AbilityDef::Triggered {
                    when: Trigger::BeginningOf {step:card_model::TriggerStep::EndStep,whose:card_model::Who::Any},
                    intervening_if:None, once_each_turn:false,
                    body:Body::Effect(Mode{effect:Effect::SacrificeUnlessEnergy,targets,groups})
                } if targets.is_empty() && groups.is_empty())
                && c.abilities
                    .iter()
                    .any(|parent| attack_with_token_payment(parent, i)))
        {
            p.push(
                self.slot.at(
                    "paying energy for tokens requires the next end step after an attacking copy"
                        .into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::CastSpellToken))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::CastThis,
                intervening_if:None,
                body:Body::Effect(Mode{targets,groups,effect:Effect::CopyPermanent{
                    what:card_model::CopyWhat::CastSpellToken,count:Amount::Fixed(1),
                    tapped:false,attacking:false,gains,except}}),..
            } if !granted && !instant_or_sorcery && targets.is_empty() && groups.is_empty()
                && gains.is_empty() && except.as_slice()==[card_model::CopyExcept::NotLegendary])
        {
            p.push(self.slot.at(
                "creating a token of this spell requires its own single nonlegendary copy trigger"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::OriginalCastTarget))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::CastTargeting {only:true,targets,..},
                intervening_if:None,
                body:Body::Effect(Mode{targets:own,groups,effect:Effect::CopyPermanent{what:card_model::CopyWhat::OriginalCastTarget,..}}),..
            } if own.is_empty() && groups.is_empty() && !targets.is_empty()
                && targets.iter().all(|t| matches!(t, card_model::CastTarget::This | card_model::CastTarget::Permanent(_))))
        {
            p.push(self.slot.at(
                "the original cast target must be one permanent of a single-target cast trigger"
                    .into(),
            ));
        }
        // D-1744. Only a cast trigger supplies a spell to recheck.
        if (rules.has(|item| matches!(item, cm::Effect::CopyOtherSpellTarget))
            || rules.has(|item| matches!(item, cm::Condition::TargetsAnotherYouControl)))
            && !matches!(a,AbilityDef::Triggered {
                when:Trigger::Cast{by:card_model::Who::You, copies:false,nth:None,..},
                intervening_if:Some(card_model::Condition::TargetsAnotherYouControl),
                body:Body::Effect(Mode{targets,groups,effect:Effect::CopyOtherSpellTarget}),..
            } if targets.is_empty() && groups.is_empty())
        {
            p.push(self.slot.at("copying a spell target requires a cast trigger and a matching intervening condition".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::CopySpellTargetingSource))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::CastTargeting {only:true, targets:cast,..},
                body:Body::Effect(Mode{effect,targets,groups}),..
            } if targets.is_empty() && groups.is_empty() && !cast.is_empty()
                && cast.iter().all(|t| matches!(t, card_model::CastTarget::Permanent(s) if s.other))
                && (matches!(effect,Effect::CopySpellTargetingSource)
                    || matches!(effect,Effect::May(inner) if **inner == Effect::CopySpellTargetingSource)))
        {
            p.push(self.slot.at("a copy targeting this permanent requires a spell cast targeting only another permanent".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::CopySpellForEach { .. }))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::CastTargeting {only:true,targets,..},
                body:Body::Effect(Mode{effect:Effect::CopySpellForEach{..},..}),..
            } if targets.iter().all(|t| matches!(t, card_model::CastTarget::This | card_model::CastTarget::Permanent(_))))
        {
            p.push(
                self.slot.at(
                    "copies for other permanents require a single-permanent cast trigger".into(),
                ),
            );
        }
        if rules.has(|item|matches!(item,cm::Effect::ExileSpellForLinkedCast))
            && (granted || instant_or_sorcery || c.abilities.len() != 2
                || !matches!(a, AbilityDef::Triggered {
                    when:Trigger::Cast {copies:false,..},
                    body:Body::Effect(Mode{effect:Effect::ExileSpellForLinkedCast,targets,groups}),..
                } if targets.is_empty() && groups.is_empty())
                || !c.abilities.iter().any(|a| matches!(a,AbilityDef::Triggered {
                    when:Trigger::Enters(card_model::ObjFilter::This),
                    body:Body::Effect(Mode{effect:Effect::ExileTop{who:PlayerRef::Each,count:Amount::Fixed(1..)},targets,groups}),..
                } if targets.is_empty() && groups.is_empty())))
        {
            p.push(self.slot.at("casting another linked spell needs a printed cast trigger and an entry exile".into()));
        }
        if rules.has(|item| matches!(item, cm::Effect::ExileSpellForSharedType))
            && !matches!(a, AbilityDef::Triggered {
                when:Trigger::Cast {copies:false,..},
                body:Body::Effect(Mode{effect:Effect::ExileSpellForSharedType,targets,groups}),..
            } if targets.is_empty() && groups.is_empty())
        {
            p.push(
                self.slot
                    .at("a spell-type search needs a spell cast trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::RevealAndCounterMatch))
            && !matches!(a, AbilityDef::Triggered {
            when:Trigger::Cast {copies:false,..},
            body:Body::Effect(Mode{effect:Effect::May(action),targets,groups}),..
        } if matches!(**action,Effect::RevealAndCounterMatch) && targets.is_empty() && groups.is_empty())
        {
            p.push(
                self.slot
                    .at("an optional top-card counter must refer to a cast spell".into()),
            );
        }
        // D-204. Every event of this ability must supply a spell.
        if rules.has(|item| matches!(item, cm::Amount::TriggeringSpellX))
            && !matches!(a,AbilityDef::Triggered{when,..} if observes_spell_x(when))
        {
            p.push(
                self.slot
                    .at("X needs a cast trigger on a spell with X in its mana cost".into()),
            );
        }
        if ((rules.has(|item| matches!(item, cm::ManaValueTest::AtMostTriggeringSpellManaValue))
            || rules.has(|item| matches!(item, cm::Amount::TriggeringSpellManaValue)))
            || rules.has(|item| matches!(item, cm::Amount::TriggeringSpellManaSpent))
            || rules.has(|item| matches!(item, cm::Amount::TriggeringSpellColors))
            || rules.has(|item| matches!(item, cm::Amount::TriggeringSpellConverge)))
            && !matches!(a, AbilityDef::Triggered { when, .. }
                if when.events().iter().all(|t| matches!(t, Trigger::Cast { .. } | Trigger::CastTargeting { .. }
                    | Trigger::ActiveCast(_) | Trigger::OutsideOwnTurnCast | Trigger::CastUnowned(_) | Trigger::CastThis | Trigger::CastThisSacrificed | Trigger::CastThisKicked(_) | Trigger::CastThisKicker(_))))
        {
            p.push(
                self.slot.at(if rules
                    .has(|item| matches!(item, cm::ManaValueTest::AtMostTriggeringSpellManaValue))
                    || rules.has(|item| matches!(item, cm::Amount::TriggeringSpellManaValue))
                {
                    "mana value of a spell that didn't trigger this ability"
                } else if rules.has(|item| matches!(item, cm::Amount::TriggeringSpellColors)) {
                    "colors of a spell that didn't trigger this ability"
                } else {
                    "payment of a spell that didn't trigger this ability"
                }
                .into()),
            );
        }
        if matches!(a, AbilityDef::Triggered { when, .. } if when.events().iter().any(|t| matches!(t, Trigger::EnchantedUpkeep)))
            && (granted || c.enchant().is_none())
        {
            p.push(
                self.slot
                    .at("an enchanted permanent's upkeep requires an Aura".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::AttachmentFilter::ControlledByEnchantedPlayer))
            && !(matches!(a,AbilityDef::Static {affected:card_model::Affected::All(s),..}
                if s.attachment == Some(card_model::AttachmentFilter::ControlledByEnchantedPlayer))
                || matches!(a,AbilityDef::Triggered{when:Trigger::Enters(f),..} if f.enchanted_player_controls())
                || a.exiles_before_creating_token())
        {
            p.push(
                self.slot.at(
                    "an enchanted player's permanents need a static effect, a single entry, or a death exile and token"
                        .into(),
                ),
            );
        }
        if (rules.has(|item| matches!(item, cm::Effect::AttachToAnotherOpponent))
            || rules.has(|item| matches!(item, cm::AttachmentFilter::ControlledByEnchantedPlayer))
            || matches!(a,AbilityDef::Triggered{when,..} if when.events().iter().any(|t|matches!(t,
                Trigger::EnchantedFirstUpkeep | Trigger::EnchantedPlayerStep{..} |Trigger::EnchantedPlayerCasts{..}
                | Trigger::EnchantedPlayerDraws
                |Trigger::PlayerLoses(card_model::LosingPlayer::Enchanted)
                |Trigger::Damage{to:card_model::DamageTo::EnchantedPlayer,..}))))
            && (granted
                || !matches!(
                    c.enchant(),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ))
        {
            p.push(
                self.slot
                    .at("an enchanted player's event requires a player Aura".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::RemainingAction::EventPlayerSacrifice))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::BeginningOf { .. },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("choosing survivors for that player requires a phase trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::TriggeringPlayerSacrifices))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::EnchantedUpkeep,
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("sacrificing that creature requires its controller's upkeep".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::ExileExceptConvokerTypes { .. }))
            && (granted
                || !c.keywords.contains(&card_model::Keyword::Convoke)
                || !matches!(a, AbilityDef::Spell(Body::Effect(Mode{
                targets,groups,effect:Effect::ExileExceptConvokerTypes{also}
            })) if targets.is_empty() && groups.is_empty()
                && also.iter().enumerate().all(|(i,t)| *t!=CardType::Creature
                    && card_model::KeepByType::PERMANENT_TYPES.contains(t)
                    && !also[..i].contains(t))))
        {
            p.push(self.slot.at(
                "the type exception needs a spell with convoke and distinct permanent types".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::CardSelectionRule::SharesCreatureTypeWithSacrifice))
        {
            // CR 608.2h. Bind to a single paid creature. A group,
            // a subsequent payment or a trigger has no such binding.
            let single = |cost: &Cost| {
                !cost.sacrifice_self
                    && cost.paired_sacrifice.is_none()
                    && cost.choice_x.is_none()
                    && matches!(cost.sacrifice.as_ref(),Some(card_model::CostChoice{count:1,what})
                        if !what.is_empty() && what.iter().all(|s|s.types==[CardType::Creature]))
            };
            let direct = |body: &Body| {
                matches!(body, Body::Effect(Mode {
                    targets,groups,effect:Effect::ChooseCards {
                        who:PlayerRef::You,from:card_model::CardZone::Library,
                        count:Amount::Fixed(1),cards,must:false,shuffle:true,share_land_type:false,
                        selection:Some(card_model::CardSelectionRule::SharesCreatureTypeWithSacrifice),
                        to:card_model::CardDest::Battlefield {..},
                        by:card_model::Picker::Owner,search_also,..}
                }) if targets.is_empty() && groups.is_empty() && search_also.is_empty()
                    && matches!(cards.as_slice(),[s] if *s==card_model::Selector {
                        types:vec![CardType::Creature],mana_value_test:s.mana_value_test.clone(),
                        ..Default::default()
                    }))
            };
            let valid = match a {
                AbilityDef::Activated { cost, body, .. } => single(cost) && direct(body),
                AbilityDef::Spell(body) => {
                    direct(body)
                        && c.abilities
                            .iter()
                            .any(|x| matches!(x,AbilityDef::AdditionalCost(cost) if single(cost)))
                }
                _ => false,
            };
            if granted || !valid {
                p.push(self.slot.at("a related creature search requires one chosen creature sacrifice and a single library search".into()));
            }
        }
        if rules.has(|item| matches!(item, cm::Effect::RemoveCountersForPower))
            && (granted
                || !matches!(
                    a,
                    AbilityDef::Activated {
                        body: Body::Effect(Mode {
                            effect: Effect::RemoveCountersForPower,
                            ..
                        }),
                        ..
                    }
                ))
        {
            p.push(
                self.slot
                    .at("removing counters for power requires one activated ability".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::SacrificedPermanent))
            && (granted || !a.copies_sacrificed_permanent())
        {
            p.push(self.slot.at(
                "copying a sacrificed permanent requires one chosen sacrifice for the activation"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::DiscardedCreature))
            && (granted || !a.copies_discarded_creature())
        {
            p.push(
                self.slot
                    .at("copying a discarded creature requires one matching discard by you".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Trigger::GraveyardEntryGroup(..)))
            || rules.has(|item| matches!(item, cm::CopyWhat::OneEntrant))
        {
            // D-1109, D-1247. The event is historical. Copying one
            // member needs the stored group. Placing counters uses
            // the current battlefield and can repeat that turn.
            let valid = match a {
                AbilityDef::Triggered {
                    when: Trigger::GraveyardEntryGroup(card_model::ObjFilter::Matching(s)),
                    body:
                        Body::Effect(Mode {
                            targets,
                            groups,
                            effect,
                        }),
                    intervening_if: None,
                    once_each_turn,
                } if s.types == [CardType::Creature]
                    && s.controller == Who::You
                    && targets.is_empty()
                    && groups.is_empty() =>
                {
                    match effect {
                        Effect::PutCounters {
                            what: card_model::ObjRef::This,
                            kind: card_model::CounterKind::PlusOne,
                            count: card_model::Amount::Fixed(1..),
                        } => {
                            !*once_each_turn
                                && *s
                                    == (card_model::Selector {
                                        types: vec![CardType::Creature],
                                        controller: Who::You,
                                        ..Default::default()
                                    })
                        }
                        _ if !s.other => false,
                        Effect::CopyPermanent {
                            what: card_model::CopyWhat::OneEntrant,
                            count: card_model::Amount::Fixed(1),
                            gains,
                            except,
                            tapped: false,
                            attacking: false,
                        } => *once_each_turn && gains.is_empty() && except.is_empty(),
                        Effect::PutCountersAll {
                            controller: None,
                            by_target: false,
                            count: card_model::Amount::Fixed(1..),
                            ..
                        } => true,
                        _ => false,
                    }
                }
                _ => false,
            };
            if granted || !valid {
                p.push(
                    self.slot
                        .at("unsupported graveyard entry group or choice of entrant".into()),
                );
            }
        }
        // CR 702.174a–b. Link the optional payment to one printed
        // entry trigger. It cannot compete for another optional cost.
        if rules.has(|item| matches!(item, cm::PlayerRef::GiftRecipient))
            || matches!(a,AbilityDef::Triggered{when,..}
            if when.events().iter().any(|t| matches!(t, Trigger::EntersGift(_)|Trigger::EntersIfGiftPromised)))
        {
            let valid = match a {
                AbilityDef::Triggered {
                    when: Trigger::EntersGift(gift),
                    ..
                } => *a == gift.entry_trigger(),
                AbilityDef::Triggered {
                    when: Trigger::EntersIfGiftPromised,
                    ..
                } => !rules.has(|item| matches!(item, cm::PlayerRef::GiftRecipient)),
                _ => false,
            };
            if granted
                || !valid
                || instant_or_sorcery
                || c.layout != Layout::Normal
                || back.is_some()
                || c.abilities
                    .iter()
                    .filter(|x| {
                        matches!(
                            x,
                            AbilityDef::Triggered {
                                when: Trigger::EntersGift(_),
                                ..
                            }
                        )
                    })
                    .count()
                    != 1
                || c.abilities.iter().any(|x| {
                    matches!(
                        x,
                        AbilityDef::OptionalCost { .. }
                            | AbilityDef::KickedSpell(_)
                            | AbilityDef::Spell(_)
                            | AbilityDef::Gift { .. }
                    )
                })
            {
                p.push(self.slot.at("a permanent gift requires one linked entry trigger and no competing optional cost".into()));
            }
        }
        if matches!(a, AbilityDef::Triggered { when, .. }
            if when.events().iter().any(|t| matches!(t, Trigger::EntersSquad)))
            && (granted
                || *a != card_model::squad_trigger()
                || !c.abilities.iter().any(|def| {
                    matches!(
                        def,
                        AbilityDef::OptionalCost {
                            kind: card_model::OptionalCostKind::Squad(0),
                            ..
                        }
                    )
                }))
        {
            p.push(
                self.slot
                    .at("a squad entry trigger requires its linked additional payment".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::CopyWhat::EnteringTokens))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::ChangesZone { from, to, one_or_more: true, what: card_model::ObjFilter::Matching(s) },
                body: Body::Effect(Mode { targets, groups, effect: Effect::CopyPermanent {
                    what: card_model::CopyWhat::EnteringTokens, count: card_model::Amount::Fixed(1),
                    gains, except, tapped: true, attacking: false,
                }}),
                intervening_if: None, once_each_turn: true,
            } if from.is_empty() && to == &[card_model::AffectZone::Battlefield]
                && s.token == Some(true) && s.controller == card_model::Who::Opponent
                && gains.is_empty() && except.is_empty() && targets.is_empty() && groups.is_empty())
        {
            p.push(
                self.slot
                    .at("copying a token group requires the opponents' token entry trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Amount::DeclaredGroupPower { .. }))
            && (granted || !a.measures_declared_attackers())
        {
            p.push(
                self.slot.at(
                    "power of a declared group needs a single attack declaration trigger".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Trigger::OpponentOrWalkerAttacked))
            && (granted || a.declared_attackers_bonus().is_none())
        {
            p.push(
                self.slot
                    .at("an attack on an opponent or planeswalker needs the declared group".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::PayLifeForDraw))
            && !matches!(a,AbilityDef::Triggered {
                when:Trigger::BeginningOf{step:card_model::TriggerStep::EndStep,whose:Who::You},
                intervening_if:None,once_each_turn:false,
                body:Body::Effect(Mode{targets,groups,effect:Effect::May(inner)}),
            } if !granted && !instant_or_sorcery && targets.is_empty() && groups.is_empty()
                && matches!(**inner,Effect::PayLifeForDraw))
        {
            p.push(self.slot.at(
                "a chosen life payment for cards requires a controller end step trigger".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Effect::CreateBlockingToken { .. }))
            && !matches!(a,AbilityDef::Triggered {
                when:Trigger::BlockedBy {blocker:card_model::ObjFilter::This,..},
                body:Body::Effect(Mode {effect:Effect::CreateBlockingToken {..},targets,..}),..
            } if targets.is_empty())
        {
            p.push(
                self.slot
                    .at("entering blocking requires the attacker blocked by this creature".into()),
            );
        }
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::Pay {
                    who: cm::PlayerRef::Each,
                    ..
                }
            )
        }) && !matches!(a,AbilityDef::Triggered {
                when:Trigger::CastThis, body: Body::Effect(Mode {effect:Effect::Pay {who:PlayerRef::Each,..},targets,..}),..
            } if !granted && targets.is_empty())
        {
            p.push(
                self.slot.at(
                    "offers to counter must be an untargeted trigger of the spell itself".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, Effect::PayManaForDraw(_)))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Attacks(cm::ObjFilter::This), intervening_if: None, once_each_turn: false,
                body: Body::Effect(Mode { targets, groups, effect: Effect::May(inner) }),
            } if targets.is_empty() && groups.is_empty() && matches!(**inner, Effect::PayManaForDraw(_)))
        {
            p.push(
                self.slot.at(
                    "a variable mana payment to draw requires an optional attack trigger".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::PayForLifeGainDraw))
            && !matches!(a,AbilityDef::Triggered {
                when: Trigger::GainsLife(card_model::Who::You),
                body: Body::Effect(Mode{effect:Effect::May(inner),..}),..
            } if matches!(**inner,Effect::PayForLifeGainDraw))
        {
            p.push(
                self.slot
                    .at("payment to draw requires an optional controller life gain trigger".into()),
            );
        }
        // D-1756. Triggering damage supplies both the amount and
        // the original target, identified by this exact listener.
        if rules.has(|item| matches!(item, cm::TargetRef::OtherCreaturesAndPlayers))
            && !(granted
                && matches!(a,AbilityDef::Triggered{
                when:Trigger::Damage{by:None, to:card_model::DamageTo::Permanent(card_model::ObjFilter::Remembered),
                    combat:None,per:card_model::DamagePer::Recipient},
                body:Body::Effect(Mode{targets,groups,effect:Effect::DealDamage{
                    by:card_model::DamageBy::Triggering,to:card_model::TargetRef::OtherCreaturesAndPlayers,
                    amount:card_model::Amount::TriggeringAmount
                }}), intervening_if:None,once_each_turn:false,
            } if targets.is_empty() && groups.is_empty())
                && matches!(c.spell_ability(), Some(Body::Effect(Mode{targets,groups,effect:Effect::DelayedTrigger{
                    ability,window:card_model::DelayWindow::ThisTurn,objects:Some(ObjRef::Target(0)),
                    every_time:true,one:true,amount:None,player:None,
            }})) if usize::from(*ability)==i && targets==&[TargetFilter::Creature] && groups.is_empty()))
        {
            p.push(self.slot.at(
                "damage to other creatures and players requires a turn-long watch on one creature"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::TargetRef::EventRecipient))
            && !matches!(a,AbilityDef::Triggered {when,..}
                if when.events().iter().all(|t|matches!(t,Trigger::SourceDamage{to:None,..})))
        {
            p.push(
                self.slot
                    .at("a damage recipient needs one player or permanent from the event".into()),
            );
        }
    }
}
