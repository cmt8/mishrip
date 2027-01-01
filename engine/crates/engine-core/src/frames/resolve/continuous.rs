//! CR 611.2, 613. Bind values and affected objects when a continuous
//! effect begins, respecting control changes and exchange rules.

use super::*;

impl ResolveFrame {
    /// CR 603.7c, 608.2h, 611.2c. The spell may have left, and
    /// the permanent may have changed controller. Never grant to a
    /// new object. Each resolving trigger gives a fresh set of limits.
    pub(super) fn gain_activations(
        &self,
        st: &mut GameState,
        donor: Option<&crate::layers::Characteristics>,
    ) -> Vec<Proposed> {
        if let (Some(donor), Some(grant)) = (donor, self.object)
            && st
                .objects
                .get(&self.source)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            let ids = crate::layers::activated_abilities(st, donor, grant);
            if !ids.is_empty() {
                execute(
                    st,
                    GameAction::AddContinuous {
                        source: self.source,
                        controller: self.controller,
                        affected: vec![self.source],
                        effects: vec![ContinuousEffect::FixedActivations(ids)],
                        until_end_of_turn: true,
                        card: self.card,
                    },
                );
            }
        }
        Vec::new()
    }

    /// CR 611.2a. This rule applies to one permanent, independently
    /// of its abilities or subsequent changes of control.
    pub(super) fn rule_on_permanent(
        &self,
        st: &mut GameState,
        id: ObjectId,
        rule: u16,
        until_end_of_turn: bool,
        while_counter: Option<card_model::CounterKind>,
    ) {
        self.rules_on_permanent(st, id, &[rule], until_end_of_turn, while_counter);
    }

    pub(super) fn rules_on_permanent(
        &self,
        st: &mut GameState,
        id: ObjectId,
        rules: &[u16],
        until_end_of_turn: bool,
        while_counter: Option<card_model::CounterKind>,
    ) {
        execute(
            st,
            GameAction::AddLasting {
                fixed_count: None,
                affected_player: None,
                spell_name: None,
                source: self.source,
                controller: self.controller,
                abilities: rules
                    .iter()
                    .map(|&index| card_model::AbilityId::granted(self.card, index))
                    .collect(),
                about: Some(id),
                until_end_of_turn,
                while_source: false,
                objects: Vec::new(),
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
                until_end_of_combat: false,
                while_controlled: false,
                while_counter,
            },
        );
    }

    /// CR 400.7, 613.1b. Only the original permanent receives
    /// the control effect. A returned permanent is a new object.
    pub(super) fn give_control(
        &mut self,
        st: &mut GameState,
        k: usize,
        object: ObjRef,
        player: PlayerId,
        until_end_of_turn: bool,
    ) {
        if let Some(id) = self.obj(st, k, object) {
            execute(
                st,
                GameAction::AddContinuous {
                    source: self.source,
                    controller: player,
                    affected: vec![id],
                    effects: vec![ContinuousEffect::GainControl],
                    until_end_of_turn,
                    card: self.card,
                },
            );
            self.note_permanents(&[id]);
        }
    }

    /// D-1740. The ability may now be controlled by neither of
    /// these players. No last-known object can take part in the swap.
    pub(super) fn spell_exchange(&self, st: &GameState) -> Option<[(ObjectId, PlayerId); 2]> {
        Self::spell_exchange_grants(st, self.source, self.subject?)
    }

    fn spell_exchange_grants(
        st: &GameState,
        permanent: ObjectId,
        spell: ObjectId,
    ) -> Option<[(ObjectId, PlayerId); 2]> {
        if st.objects.get(&permanent)?.zone != Zone::Battlefield {
            return None;
        }
        let spell = st.stack_object(spell).filter(|so| !so.is_ability())?;
        let current = crate::layers::controller_of(st, permanent);
        (current != spell.controller && st.in_game(current) && st.in_game(spell.controller))
            .then_some([(permanent, spell.controller), (spell.id, current)])
    }

    pub(super) fn apply_exchange(&self, st: &mut GameState, grants: [(ObjectId, PlayerId); 2]) {
        execute(
            st,
            GameAction::ExchangeControl {
                source: self.source,
                card: self.card,
                grants,
            },
        );
    }

    /// CR 608.2b, 701.12. A legal spell can be retargeted
    /// independently of whether the exchange is possible.
    pub(super) fn eval_targeted_spell_exchange(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        if let Some(Target::Object(object)) = self.target(st, k, TargetRef::Target(0)) {
            if let Some(permanent) = self.obj(st, k, ObjRef::Target(1))
                && let Some(grants) = Self::spell_exchange_grants(st, permanent, object)
            {
                self.apply_exchange(st, grants);
            }
            self.work.push(Work::SpellControllerRetarget {
                object,
                chosen: Vec::new(),
            });
        }
        Vec::new()
    }

    /// CR 701.12a–b. Take both controllers before changing either.
    pub(super) fn exchange_control(
        &self,
        st: &mut GameState,
        k: usize,
        first: ObjRef,
        second: ObjRef,
    ) -> bool {
        let (Some(a), Some(b)) = (self.obj(st, k, first), self.obj(st, k, second)) else {
            return false;
        };
        if st.object(a).zone != Zone::Battlefield || st.object(b).zone != Zone::Battlefield {
            return false;
        }
        let ca = crate::layers::controller_of(st, a);
        let cb = crate::layers::controller_of(st, b);
        if ca == cb {
            return false;
        }
        self.apply_exchange(st, [(a, cb), (b, ca)]);
        true
    }

    /// A one-shot continuous effect on `affected` (the set locked in now, CR 611.2c). One that
    /// doubles power or toughness (CR 701.10b) gives each creature +X/+Y with its own values as
    /// the effect resolves — all worked out before any is applied — so it is one effect each.
    pub(super) fn add_continuous(
        &self,
        st: &mut GameState,
        k: usize,
        mut affected: Vec<ObjectId>,
        effects: Vec<ContinuousEffect>,
        until_end_of_turn: bool,
        until: Option<card_model::EffectBoundary>,
    ) {
        // CR 611.2b. Test the current count after replacements,
        // even when a preceding placement instruction did nothing.
        if let Some(card_model::EffectBoundary::WhileCounter(kind)) = until {
            affected.retain(|id| {
                st.objects
                    .get(id)
                    .is_some_and(|o| o.zone == Zone::Battlefield && o.counters.contains_key(&kind))
            });
        }
        if affected.is_empty() {
            return;
        }
        // CR 611.2b. Last known control cannot start a duration
        // that is already over, including after a blink.
        if matches!(
            until,
            Some(
                card_model::EffectBoundary::WhileYouControlSource
                    | card_model::EffectBoundary::WhileSourceOnBattlefield
            )
        ) && (st
            .objects
            .get(&self.source)
            .is_none_or(|o| o.zone != Zone::Battlefield)
            || (until == Some(card_model::EffectBoundary::WhileYouControlSource)
                && chars(st, self.source).controller != self.controller))
        {
            return;
        }
        let effects = self.fix_amounts(st, k, effects);
        let individual = effects.iter().any(|e| {
            matches!(
                e,
                ContinuousEffect::DoublePT { .. }
                    | ContinuousEffect::TriplePT { .. }
                    | ContinuousEffect::ModifyByControllerCounters { .. }
            )
        });
        let groups: Vec<(Vec<ObjectId>, Vec<ContinuousEffect>)> = if individual {
            affected
                .into_iter()
                .map(|id| {
                    let c = chars(st, id);
                    let (p, t) = (c.power.unwrap_or(0), c.toughness.unwrap_or(0));
                    let own = effects
                        .iter()
                        .map(|e| match e {
                            ContinuousEffect::ModifyByControllerCounters { kind, negative } => {
                                let count = st.player(c.controller).counters_of(*kind);
                                let n = i32::try_from(count).unwrap_or(i32::MAX);
                                let change = if *negative { -n } else { n };
                                ContinuousEffect::ModifyPT(change, change)
                            }
                            ContinuousEffect::DoublePT { power, toughness }
                            | ContinuousEffect::TriplePT { power, toughness } => {
                                // CR 701.10–11. Both stats use the same snapshot.
                                let factor = if matches!(e, ContinuousEffect::TriplePT { .. }) {
                                    2
                                } else {
                                    1
                                };
                                ContinuousEffect::ModifyPT(
                                    if *power { p.saturating_mul(factor) } else { 0 },
                                    if *toughness {
                                        t.saturating_mul(factor)
                                    } else {
                                        0
                                    },
                                )
                            }
                            other => other.clone(),
                        })
                        .collect();
                    (vec![id], own)
                })
                .collect()
        } else {
            vec![(affected, effects)]
        };
        for (affected, effects) in groups {
            execute(
                st,
                if let Some(until) = until {
                    GameAction::AddContinuousUntil {
                        source: self.source,
                        controller: self.controller,
                        affected,
                        effects,
                        until,
                        card: self.card,
                    }
                } else {
                    GameAction::AddContinuous {
                        source: self.source,
                        controller: self.controller,
                        affected,
                        effects,
                        until_end_of_turn,
                        card: self.card,
                    }
                },
            );
        }
    }

    /// CR 608.2h: amounts in a one-shot continuous effect are worked out once, as it begins.
    fn fix_amounts(
        &self,
        st: &GameState,
        k: usize,
        effects: Vec<ContinuousEffect>,
    ) -> Vec<ContinuousEffect> {
        effects
            .into_iter()
            .map(|e| match e {
                ContinuousEffect::ModifyPTBy { power, toughness } => {
                    let value = |s: &card_model::Signed| {
                        let n = self.amount(st, k, &s.amount) as i32;
                        if s.negative { -n } else { n }
                    };
                    ContinuousEffect::ModifyPT(value(&power), value(&toughness))
                }
                // D-119 (CR 608.2h, 613.4b): "has base power and toughness X/X" — X counted
                // now, as the effect begins, and fixed from then on.
                // D-261. CR 107.1b allows a negative base power or
                // toughness. Do not pass a source pair through unsigned X.
                ContinuousEffect::SetBasePT {
                    ref power,
                    ref toughness,
                } if matches!(power.as_deref(), Some(card_model::Amount::SourcePower))
                    && matches!(
                        toughness.as_deref(),
                        Some(card_model::Amount::SourceToughness)
                    ) =>
                {
                    let c = self.source_chars(st);
                    ContinuousEffect::SetPT(
                        c.as_ref().and_then(|c| c.power).unwrap_or(0),
                        c.and_then(|c| c.toughness).unwrap_or(0),
                    )
                }
                ContinuousEffect::SetBasePT { power, toughness } => {
                    let fixed = |a: Option<Box<card_model::Amount>>| {
                        a.map(|a| Box::new(card_model::Amount::Fixed(self.amount(st, k, &a))))
                    };
                    ContinuousEffect::SetBasePT {
                        power: fixed(power),
                        toughness: fixed(toughness),
                    }
                }
                // "Gains protection from the color of your choice" / "from the chosen color"
                // (D-108): the color chosen as this resolves, or its source's (CR 607.2d) —
                // fixed now, as the effect begins; none chosen, none gained (CR 607.5a).
                ContinuousEffect::AddKeywords(ks)
                    if crate::chosen::keywords_refer_to_chosen(&ks) =>
                {
                    ContinuousEffect::AddKeywords(crate::chosen::bind_keywords(&ks, &self.chosen))
                }
                other => other,
            })
            .collect()
    }
}
