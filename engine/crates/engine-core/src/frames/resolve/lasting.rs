//! CR 611.2. Bind the affected players and objects and the duration of
//! continuing effects as the instruction resolves.

use super::*;

pub(super) struct LastingPlan {
    pub(super) abilities: Vec<u16>,
    pub(super) about: Option<ObjRef>,
    pub(super) until_end_of_turn: bool,
    pub(super) while_source: bool,
    pub(super) until_your_next_turn: bool,
    pub(super) until_your_turn_begins: bool,
    pub(super) until_your_next_end_step: bool,
}

impl ResolveFrame {
    pub(super) fn eval_share_keywords(
        &mut self,
        st: &mut GameState,
        k: usize,
        from_graveyard: bool,
        self_only: bool,
        listed: Vec<card_model::SharedKeyword>,
    ) -> Vec<Proposed> {
        // CR 702.1c, 608.2h, 611.2c. Snapshot all the
        // donors before granting any ability. Share each
        // distinct variant that is actually present.
        let creatures = self.matching(
            st,
            &Selector {
                types: vec![CardType::Creature],
                controller: card_model::Who::You,
                ..Selector::default()
            },
        );
        let donors = if from_graveyard {
            &st.zones.graveyards[self.controller.index()]
        } else {
            &creatures
        };
        let mut keywords = Vec::new();
        for &id in donors {
            let c = chars(st, id);
            if c.is(CardType::Creature) {
                for kw in c.keywords {
                    if listed.iter().any(|k| k.includes(kw)) && !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                }
            }
        }
        if !keywords.is_empty() {
            let recipients = if self_only {
                self.objs(st, k, ObjRef::This)
            } else {
                creatures
            };
            self.add_continuous(
                st,
                k,
                recipients,
                vec![ContinuousEffect::AddKeywords(keywords)],
                true,
                None,
            );
        }
        Vec::new()
    }

    pub(super) fn eval_choose_weaker_attacker(
        &mut self,
        st: &mut GameState,
        k: usize,
        keywords: Vec<card_model::Keyword>,
    ) -> Vec<Proposed> {
        // CR 107.1b, 608.2h. Compare current or last known signed
        // power after earlier instructions. A strict bound excludes
        // the target itself, as well as other equal-power attackers.
        let Some(limit) = self
            .target_known(k, 0)
            .and_then(|t| t.power.unwrap_or(0).checked_sub(1))
        else {
            return Vec::new();
        };
        let what = Selector {
            power_max: Some(limit),
            ..Selector::attacking_creature()
        };
        self.eval(st, k, Effect::ChooseForKeywords { what, keywords })
    }

    pub(super) fn eval_apply_within_target_power(
        &mut self,
        st: &mut GameState,
        k: usize,
        effects: Vec<ContinuousEffect>,
    ) -> Vec<Proposed> {
        // CR 107.1b, 608.2h. Compare against the target's
        // current power, after any earlier counter placements.
        let Some(target) = self.target_known(k, 0) else {
            return Vec::new();
        };
        let affected = Selector {
            types: vec![CardType::Creature],
            controller: card_model::Who::You,
            power_max: Some(target.power.unwrap_or(0)),
            ..Selector::default()
        };
        self.eval(
            st,
            k,
            Effect::ApplyAll {
                affected,
                effects,
                until_end_of_turn: true,
            },
        )
    }

    pub(super) fn eval_apply_with_shared_type(
        &mut self,
        st: &mut GameState,
        k: usize,
        effects: Vec<ContinuousEffect>,
    ) -> Vec<Proposed> {
        // CR 608.2h, 611.2c. Only the other creatures must
        // still share a type and have the trigger's controller.
        let source = self.source_chars(st);
        let affected = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                if id == self.source {
                    return true;
                }
                let c = chars(st, id);
                c.controller == self.controller
                    && c.is(CardType::Creature)
                    && source.as_ref().is_some_and(|s| c.shares_creature_type(s))
            })
            .collect();
        self.add_continuous(st, k, affected, effects, true, None);
        Vec::new()
    }

    pub(super) fn eval_return_animated(
        &mut self,
        st: &mut GameState,
        k: usize,
        at_x: u32,
        power: i32,
        toughness: i32,
    ) -> Vec<Proposed> {
        // CR 611.2e, 614.12. Entry replacements and triggers
        // already see these characteristics on the new objects.
        let animation = (self.x >= at_x).then(|| {
            Box::new(crate::effects::EnteringEffect {
                copiable: Vec::new(),
                temporary: Vec::new(),
                emblems: Vec::new(),
                player_links: Vec::new(),
                text_change: None,
                controller: self.controller,
                source: self.source,
                card: self.card,
                effects: vec![
                    ContinuousEffect::AddTypes {
                        card_types: vec![CardType::Creature],
                        subtypes: Vec::new(),
                        land_types: Vec::new(),
                    },
                    ContinuousEffect::SetPT(power, toughness),
                ],
            })
        });
        let moves = (0..self.targets[k].len())
            .filter_map(|i| {
                let Target::Object(id) = self.target_at(st, k, i)? else {
                    return None;
                };
                let mut mv = Proposed::moving(id, Zone::Battlefield, MoveCause::Rule);
                if let Proposed::Move { entering, .. } = &mut mv {
                    *entering = animation.clone();
                }
                Some(mv)
            })
            .collect::<Vec<_>>();
        if !moves.is_empty() {
            self.queue_moves(moves);
        }
        Vec::new()
    }

    pub(super) fn eval_backup(
        &mut self,
        st: &mut GameState,
        k: usize,
        count: u32,
        grants: Vec<ContinuousEffect>,
    ) -> Vec<Proposed> {
        // CR 702.165. A replaced or prevented counter placement
        // still leaves another creature eligible for the grant.
        let Some(object) = self.obj(st, k, ObjRef::Target(0)) else {
            return Vec::new();
        };
        if object != self.source {
            self.queue_effect(
                k,
                Effect::Apply {
                    what: ObjRef::Target(0),
                    effects: grants,
                    until_end_of_turn: true,
                },
            );
        }
        vec![Proposed::PutCounters {
            from_effect: true,
            by: Some(self.controller),
            object,
            kind: card_model::CounterKind::PlusOne,
            count,
        }]
    }

    pub(super) fn eval_combat_lasting(
        &mut self,
        st: &mut GameState,
        k: usize,
        abilities: Vec<u16>,
        about: Option<ObjRef>,
        while_controlled: bool,
    ) -> Vec<Proposed> {
        if while_controlled
            && (st
                .objects
                .get(&self.source)
                .is_none_or(|o| o.zone != Zone::Battlefield)
                || chars(st, self.source).controller != self.controller)
        {
            return Vec::new();
        }
        // CR 611.2c. A rule may be about each of the
        // remembered permanents, or independent of any.
        let recipients: Vec<_> = match about {
            Some(o) => self.objs(st, k, o).into_iter().map(Some).collect(),
            None => vec![None],
        };
        for object in recipients {
            let abilities = abilities
                .iter()
                .map(|&index| card_model::AbilityId::granted(self.card, index))
                .collect();
            execute(
                st,
                GameAction::AddLasting {
                    fixed_count: None,
                    affected_player: None,
                    spell_name: None,
                    source: self.source,
                    controller: self.controller,
                    abilities,
                    about: object,
                    objects: Vec::new(),
                    until_end_of_turn: false,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                    until_end_of_combat: !while_controlled,
                    while_controlled,
                    while_counter: None,
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_owner_cast_noted(&mut self, st: &mut GameState, rule: u16) -> Vec<Proposed> {
        // CR 400.7j, 611.2a. Track the card in exile, not its
        // old controller. The source may already have left.
        for card in self.findable_noted(st) {
            let o = st.object(card);
            if o.zone != Zone::Exile || !crate::copy::is_card(o) || !st.in_game(o.owner) {
                continue;
            }
            execute(
                st,
                GameAction::AddLasting {
                    fixed_count: None,
                    source: self.source,
                    controller: o.owner,
                    affected_player: None,
                    spell_name: None,
                    abilities: vec![card_model::AbilityId::granted(self.card, rule)],
                    about: None,
                    objects: vec![card],
                    while_source: false,
                    while_counter: None,
                    until_end_of_turn: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                    until_end_of_combat: false,
                    while_controlled: false,
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_restrict_returned_name(
        &mut self,
        st: &mut GameState,
        k: usize,
        rule: u16,
    ) -> Vec<Proposed> {
        // CR 201.2, 608.2h. The creature's public name, even
        // when it was a copy. A nameless creature matches no spell.
        if let Some(target) = self.target_known(k, 0)
            && st.in_game(target.owner)
            && !target.chars.name.is_empty()
        {
            execute(
                st,
                GameAction::AddLasting {
                    fixed_count: None,
                    source: self.source,
                    controller: self.controller,
                    affected_player: Some(target.owner),
                    spell_name: Some(target.chars.name.clone()),
                    abilities: vec![card_model::AbilityId::granted(self.card, rule)],
                    about: None,
                    objects: Vec::new(),
                    while_source: false,
                    while_counter: None,
                    until_end_of_turn: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: true,
                    until_your_next_end_step: false,
                    until_end_of_combat: false,
                    while_controlled: false,
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_player_lasting(
        &mut self,
        st: &mut GameState,
        k: usize,
        abilities: Vec<u16>,
        who: PlayerRef,
    ) -> Vec<Proposed> {
        // CR 608.2h, 611.2a. Fix the player now, even when the
        // preceding instruction just moved the targeted spell.
        if let Some(player) = self.player(st, k, who) {
            if who == PlayerRef::TriggeringController {
                // CR 608.2h, 611.2c. Fix the dealer's controller and
                // exile object now, independently of the Aura.
                let objects = self.findable_noted(st);
                if !objects.is_empty() {
                    self.add_turn_rule(st, player, Some(player), objects, abilities);
                }
            } else {
                self.add_turn_rule(st, self.controller, Some(player), Vec::new(), abilities);
            }
        }
        Vec::new()
    }

    fn add_turn_rule(
        &self,
        st: &mut GameState,
        controller: PlayerId,
        affected_player: Option<PlayerId>,
        objects: Vec<ObjectId>,
        abilities: Vec<u16>,
    ) {
        execute(
            st,
            GameAction::AddLasting {
                fixed_count: None,
                source: self.source,
                controller,
                affected_player,
                spell_name: None,
                abilities: abilities
                    .into_iter()
                    .map(|i| card_model::AbilityId::granted(self.card, i))
                    .collect(),
                about: None,
                objects,
                while_source: false,
                while_counter: None,
                until_end_of_turn: true,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
                until_end_of_combat: false,
                while_controlled: false,
            },
        );
    }

    pub(super) fn eval_damaged_restriction(
        &mut self,
        st: &mut GameState,
        k: usize,
        rule: u16,
        effect: Effect,
    ) -> Vec<Proposed> {
        let permanent = matches!(effect, Effect::ForbidDamagedLifeGain { .. });
        let players = if permanent {
            core::mem::take(&mut self.damaged_players)
        } else {
            let who = if matches!(effect, Effect::ScaleDamageToRecipient { .. }) {
                PlayerRef::TriggeringPlayer
            } else {
                PlayerRef::Target(0)
            };
            self.player(st, k, who).into_iter().collect()
        };
        for player in players {
            execute(
                st,
                GameAction::AddLasting {
                    fixed_count: None,
                    source: self.source,
                    controller: self.controller,
                    affected_player: Some(player),
                    spell_name: None,
                    abilities: alloc::vec![card_model::AbilityId::granted(self.card, rule)],
                    about: None,
                    objects: Vec::new(),
                    while_source: false,
                    while_counter: None,
                    until_end_of_turn: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: !permanent,
                    until_your_next_end_step: false,
                    until_end_of_combat: false,
                    while_controlled: false,
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_lasting(
        &mut self,
        st: &mut GameState,
        k: usize,
        LastingPlan {
            abilities,
            about,
            until_end_of_turn,
            while_source,
            until_your_next_turn,
            until_your_turn_begins,
            until_your_next_end_step,
        }: LastingPlan,
    ) -> Vec<Proposed> {
        let abilities: Vec<_> = abilities
            .into_iter()
            .map(|index| card_model::AbilityId::granted(self.card, index))
            .collect();
        // D-103: "those cards" — the effect is about each of them (CR 611.2c: fixed
        // now). None left: it doesn't begin.
        let (object, objects) = match about {
            // CR 400.7, 603.7c. Keep the casting event's object
            // only while that spell remains on the stack.
            Some(ObjRef::Triggering)
                if matches!(abilities.as_slice(),[id] if matches!(st.catalog.ability(*id),
                        AbilityDef::Replacement {replaces:card_model::Replaces::RememberedEnters{..}
                            |card_model::Replaces::RememberedSpellToGraveyard,..})) =>
            {
                let spell = self.subject.filter(|&id| {
                    st.stack_object(id)
                        .is_some_and(|s| s.kind == StackKind::Spell)
                });
                (Some(spell), Vec::new())
            }
            Some(group @ (ObjRef::Noted | ObjRef::Combatants { .. })) => {
                let objects = self.objs(st, k, group);
                (if objects.is_empty() { Some(None) } else { None }, objects)
            }
            Some(what @ ObjRef::Target(_))
                if matches!(abilities.as_slice(), [id] if matches!(
                    st.catalog.ability(*id), AbilityDef::PlayerRule {
                        rule: card_model::PlayerRule::PlayThose { .. }
                            | card_model::PlayerRule::ZoneSpell(card_model::ZoneSpell::GraveyardTargetThisTurn{..} | card_model::ZoneSpell::RememberedGraveyardCard), ..
                    }
                )) =>
            {
                // CR 608.2b, 611.2c. A legal graveyard target
                // becomes the single card this permission covers.
                let Some(card) = self.obj(st, k, what) else {
                    return Vec::new();
                };
                (None, alloc::vec![card])
            }
            _ => (about.map(|what| self.obj(st, k, what)), Vec::new()),
        };
        // An effect about something that is gone doesn't begin.
        if object != Some(None) {
            let fixed_count = if abilities
                .iter()
                .any(|id| st.catalog.ability(*id).resolved_life_discount().is_some())
            {
                // CR 611.2d. Later life gain cannot increase this discount.
                Some(st.player(self.controller).life_gained_this_turn)
            } else if let [id] = abilities.as_slice()
                && let AbilityDef::PlayerRule {
                    rule: card_model::PlayerRule::AdditionalSpellLimit(n),
                    ..
                } = st.catalog.ability(*id)
            {
                // CR 611.2a, 601.2i. Start counting only after this
                // restriction begins, even when its source was cast.
                let casts = st.player(self.controller).cast_this_turn.len() as u32;
                Some(casts.saturating_add(*n))
            } else if let [id] = abilities.as_slice()
                && let AbilityDef::Replacement {
                    with: card_model::ReplaceWith::EntersWithCountersFromSpellValue { subtract },
                    ..
                } = st.catalog.ability(*id)
            {
                // CR 202.3e, 611.2d. Include the announced X now,
                // before the spell leaves the stack.
                Some(
                    self.amount(st, k, &Amount::TriggeringSpellManaValue)
                        .saturating_sub(*subtract),
                )
            } else if let [id] = abilities.as_slice()
                && let AbilityDef::Replacement {
                    with: card_model::ReplaceWith::EntersWithCountersFromSource(kind),
                    ..
                } = st.catalog.ability(*id)
            {
                Some(self.amount(st, k, &Amount::CountersOnThis(*kind)))
            } else if matches!(abilities.as_slice(),[id] if matches!(st.catalog.ability(*id),
            AbilityDef::AlternativeCost(card_model::AltCost {
                kind:card_model::AltKind::WithoutManaCost(card_model::FreeCast::ExileOwnedOrLesser),..
            }))) {
                // CR 608.2h, 611.2d. Once measured, the limit
                // survives the reference card leaving exile.
                let Some(&own) = objects
                    .iter()
                    .find(|&&id| st.object(id).owner == self.controller)
                else {
                    return Vec::new();
                };
                Some(chars(st, own).mana_value())
            } else if abilities.iter().any(|id| {
                matches!(
                    st.catalog.ability(*id),
                    AbilityDef::PlayerRule {
                        rule: card_model::PlayerRule::AdditionalLandPlaysX,
                        ..
                    } | AbilityDef::OriginReductionX(_)
                )
            }) {
                Some(self.amount(st, k, &Amount::X))
            } else {
                None
            };
            // CR 502.3. A restriction tied to the target's step
            // retains that player across changes in control.
            let single = match abilities.as_slice() {
                [id] => Some(st.catalog.ability(*id)),
                _ => None,
            };
            let affected_player = if matches!(
                single,
                Some(
                    AbilityDef::DoesntUntapAtTargetStep
                        | AbilityDef::DoesntUntap {
                            what: card_model::UntapSubject::Matching(_),
                            only_if: None,
                        }
                )
            ) {
                let Some(Target::Player(p)) = self.target(st, k, TargetRef::Target(0)) else {
                    return Vec::new();
                };
                Some(p)
            } else if matches!(
                single,
                Some(
                    AbilityDef::CombatRule {
                        rule: card_model::CombatRule::CantAttackPlaneswalkersOfType(_),
                        ..
                    } | AbilityDef::Replacement {
                        replaces: card_model::Replaces::TurnPart(_),
                        ..
                    }
                )
            ) {
                // D-1877, D-2346. Keep the triggering player who declined
                // to pay or chose the skip, even on a copied trigger.
                let Some(p) = self.player(st, k, PlayerRef::TriggeringPlayer) else {
                    return Vec::new();
                };
                Some(p)
            } else {
                None
            };
            let add = |about, objects, abilities| GameAction::AddLasting {
                fixed_count,
                affected_player,
                spell_name: None,
                source: self.source,
                controller: self.controller,
                abilities,
                about,
                until_end_of_turn,
                while_source,
                objects,
                until_your_next_turn,
                until_your_turn_begins,
                until_your_next_end_step,
                until_end_of_combat: false,
                while_controlled: false,
                while_counter: None,
            };
            // CR 502.3 (D-134): each of "those creatures" has its own
            // controller's next untap step. Likewise CR 702.84a's
            // replacement watches the returned permanent alone.
            // D-637. Combat and prevention rules also use one
            // permanent each, as in CombatLasting above.
            if !objects.is_empty()
                && matches!(abilities.as_slice(),
                        [id] if matches!(st.catalog.ability(*id), AbilityDef::DoesntUntapNext
                            | AbilityDef::DoesntUntapAtTargetStep
                            | AbilityDef::CombatRule { affected:card_model::Affected::Remembered, .. }
                            | AbilityDef::Replacement { replaces: card_model::Replaces::RememberedLeaves
                                | card_model::Replaces::RememberedDamagedDies {..}
                                | card_model::Replaces::Damage {to:card_model::DamageTo::Permanent(card_model::ObjFilter::Remembered),..}, .. }))
            {
                for id in objects {
                    execute(st, add(Some(id), Vec::new(), abilities.clone()));
                }
            } else {
                execute(st, add(object.flatten(), objects, abilities));
            }
        }
        Vec::new()
    }

    pub(super) fn eval_apply(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
        effects: Vec<ContinuousEffect>,
        until_end_of_turn: bool,
    ) -> Vec<Proposed> {
        // D-881. A cast trigger can add abilities to its
        // subject while it is still the spell on the stack.
        if what == ObjRef::Triggering
            && let Some(spell) = self.subject
            && st
                .stack_object(spell)
                .is_some_and(|s| s.kind == StackKind::Spell)
            && matches!(
                effects.as_slice(),
                [ContinuousEffect::GrantAbilities(_) | ContinuousEffect::AddKeywords(_)]
            )
        {
            execute(
                st,
                GameAction::GrantSpell {
                    source: self.source,
                    controller: self.controller,
                    spell,
                    effects,
                    until_end_of_turn,
                    card: self.card,
                },
            );
        } else {
            let affected = self.objs(st, k, what);
            self.add_continuous(st, k, affected, effects, until_end_of_turn, None);
        }
        Vec::new()
    }

    pub(super) fn eval_gain_target_players_creatures(
        &mut self,
        st: &mut GameState,
        k: usize,
        target: u8,
        turn_restrictions: Option<(u16, u16)>,
    ) -> Vec<Proposed> {
        if let Some(p) = self.player(st, k, PlayerRef::Target(target)) {
            let view = crate::layers::view(st);
            let affected: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|id| {
                    view.get(id)
                        .is_some_and(|c| c.controller == p && c.is(card_model::CardType::Creature))
                })
                .collect();
            self.note_permanents(&affected);
            let Some((attack, sacrifice)) = turn_restrictions else {
                self.add_continuous(
                    st,
                    k,
                    affected,
                    vec![ContinuousEffect::GainControl],
                    false,
                    None,
                );
                return Vec::new();
            };
            // CR 608.2c, 611.2c. Preserve the original group across
            // changes of control, untaps, and continuous effects.
            if !affected.is_empty() {
                self.add_continuous(
                    st,
                    k,
                    affected.clone(),
                    vec![ContinuousEffect::GainControl],
                    true,
                    None,
                );
                Self::untap_set(st, affected.clone());
                self.add_continuous(
                    st,
                    k,
                    affected.clone(),
                    vec![ContinuousEffect::AddKeywords(vec![
                        card_model::Keyword::Haste,
                    ])],
                    true,
                    None,
                );
                self.add_turn_rule(st, self.controller, None, affected, vec![sacrifice]);
            }
            // A separate restriction on the player survives even when
            // the last borrowed creature leaves the battlefield.
            self.add_turn_rule(st, self.controller, Some(p), Vec::new(), vec![attack]);
        }
        Vec::new()
    }

    pub(super) fn eval_extra_loyalty_uses(
        &mut self,
        st: &mut GameState,
        count: u32,
    ) -> Vec<Proposed> {
        if st.still_there(self.source)
            && let Some(ability) = self.ability
            && matches!(
                st.catalog.ability(ability),
                AbilityDef::Activated {
                    timing: card_model::Timing::Loyalty,
                    ..
                }
            )
        {
            execute(
                st,
                GameAction::GrantLoyaltyUses {
                    source: self.source,
                    player: self.controller,
                    ability,
                    count,
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_trade_control_for_turn(
        &mut self,
        st: &mut GameState,
        k: usize,
        player: u8,
        what: Selector,
        haste: bool,
    ) -> Vec<Proposed> {
        if let Some(other) = self.player(st, k, PlayerRef::Target(player)) {
            let affected = self.matching(st, &what);
            let board = crate::layers::view(st);
            let mut groups = [(self.controller, Vec::new()), (other, Vec::new())];
            for id in affected {
                let Some(c) = board.get(&id) else {
                    continue;
                };
                if c.controller == other {
                    groups[0].1.push(id);
                } else if c.controller == self.controller {
                    groups[1].1.push(id);
                }
            }
            execute(
                st,
                GameAction::ControlGroups {
                    source: self.source,
                    card: self.card,
                    groups: groups.into(),
                    haste,
                    until_end_of_turn: true,
                },
            );
        }
        Vec::new()
    }
}
