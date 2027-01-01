//! CR 701.6. Countering spells and abilities and acting on the result.

use super::*;

impl ResolveFrame {
    pub(super) fn eval_counter_ability(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Effect,
    ) -> Vec<Proposed> {
        let what = match effect {
            Effect::CounterAndDestroySource { what } => what,
            _ => TargetRef::Target(0),
        };
        let Some(Target::Object(id)) = self.target(st, k, what) else {
            return Vec::new();
        };
        let Some(StackKind::Ability { source, .. }) = st.stack_object(id).map(|so| &so.kind) else {
            return Vec::new();
        };
        let source = *source;
        let moves = counter_on_stack(st, id, CardDest::Graveyard, self.controller, self.object);
        // CR 701.6, 611.2b. Test the actual counter result and
        // the current permanent, not what activated or triggered.
        if st.stack_object(id).is_none()
            && st
                .objects
                .get(&source)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            if let Effect::CounterAndPreventActivations { rule } = effect {
                self.rule_on_permanent(st, source, rule, true, None);
                return moves;
            }
            if matches!(effect, Effect::CounterAndDestroySource { .. }) {
                // CR 701.8. The permanent isn't a target, but
                // ordinary destruction restrictions still apply.
                return vec![Proposed::moving(
                    source,
                    Zone::Graveyard,
                    MoveCause::Destroy,
                )];
            }
            let current = chars(st, source);
            if [
                CardType::Artifact,
                CardType::Creature,
                CardType::Planeswalker,
            ]
            .iter()
            .any(|&kind| current.is(kind))
            {
                self.add_continuous(
                    st,
                    k,
                    vec![source],
                    vec![ContinuousEffect::LoseAllAbilities],
                    false,
                    Some(card_model::EffectBoundary::WhileSourceOnBattlefield),
                );
            }
        }
        moves
    }

    pub(super) fn eval_exile_spell_for_linked_cast(&mut self, st: &mut GameState) -> Vec<Proposed> {
        let (Some(player), Some(id), Some(ability)) =
            (self.facts.player, self.subject, self.ability)
        else {
            return Vec::new();
        };
        if !st.in_game(player)
            || !st
                .stack_object(id)
                .is_some_and(|so| so.kind == StackKind::Spell)
        {
            return Vec::new();
        }
        self.noted.clear();
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::OfferLinkedSpell(player));
        vec![Proposed::moving(
            id,
            Zone::Exile,
            MoveCause::LinkedExile {
                source: self.source,
                ability,
            },
        )]
    }

    pub(super) fn eval_exile_spell_for_shared_type(&mut self, st: &mut GameState) -> Vec<Proposed> {
        let Some(player) = self.facts.player.filter(|p| st.in_game(*p)) else {
            return Vec::new();
        };
        let Some((live, types)) = self.subject_spell_types(st) else {
            return Vec::new();
        };
        self.noted.clear();
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::FindSpellType {
            player,
            types,
            previous: None,
        });
        if let Some(id) = live {
            vec![Proposed::moving(id, Zone::Exile, MoveCause::Rule)]
        } else {
            Vec::new()
        }
    }

    pub(super) fn eval_counter_unless_each_paid(
        &mut self,
        st: &mut GameState,
        price: u32,
    ) -> Vec<Proposed> {
        // CR 405.3, 608.2h. Capture each controller and its
        // stack objects before opening any mana payments.
        let groups = st
            .apnap_order()
            .into_iter()
            .filter(|p| *p != self.controller)
            .filter_map(|p| {
                let ids: Vec<_> = st
                    .stack
                    .iter()
                    .filter(|s| s.controller == p && Some(s.id) != self.object)
                    .map(|s| s.id)
                    .collect();
                (!ids.is_empty()).then_some((p, ids))
            })
            .collect();
        self.work.push(Work::PayForStack {
            price,
            groups,
            chosen: Vec::new(),
        });
        Vec::new()
    }

    pub(super) fn eval_counter_stack(
        &mut self,
        st: &mut GameState,
        group: card_model::CounterGroup,
        count: bool,
    ) -> Vec<Proposed> {
        use card_model::CounterGroup::*;
        let ids: Vec<_> = st
            .stack
            .iter()
            .filter(|item| {
                if Some(item.id) == self.object {
                    return false;
                }
                let spell = item.kind == StackKind::Spell;
                let opponent = item.controller != self.controller;
                match group {
                    OtherSpells => spell,
                    OtherAbilities => !spell,
                    OpposingAbilities => opponent && !spell,
                    OpposingSpells => opponent && spell,
                    OpposingSpellsAndAbilities => opponent,
                }
            })
            .map(|item| item.id)
            .collect();
        let mark = st.out.len();
        let mut moves = Vec::new();
        for id in ids {
            moves.extend(counter_on_stack(
                st,
                id,
                CardDest::Graveyard,
                self.controller,
                self.object,
            ));
        }
        if count {
            self.x = st.out[mark..]
                .iter()
                .filter(|e| matches!(e, Event::Countered { .. }))
                .count() as u32;
        }
        moves
    }

    pub(super) fn eval_counter_with_commander_bonus(
        &mut self,
        st: &mut GameState,
        k: usize,
        scry: u32,
        draw: u32,
    ) -> Vec<Proposed> {
        let Some(Target::Object(id)) = self.target_at(st, k, 0) else {
            return Vec::new();
        };
        // CR 115.9, 903.3d (2026-11-06). A commander spell
        // isn't a commander permanent. Check before countering.
        if st.stack_object(id).is_some_and(|spell| {
            spell.all_targets().any(|target| {
                matches!(target,Target::Object(obj) if st.zones.battlefield.contains(obj)
                        && st.is_commander(*obj) && chars(st,*obj).controller==self.controller)
            })
        }) {
            // CR 101.3. The spell need not be counterable.
            self.queue_effect(
                k,
                Effect::Seq(vec![
                    Effect::Scry {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(scry),
                    },
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(draw),
                    },
                ]),
            );
        }
        counter_on_stack(st, id, CardDest::Graveyard, self.controller, self.object)
    }
}
