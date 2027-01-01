//! Damage sources, prevention, redirection and fighting.

use super::{
    CardType, Effect, EffectCheck, ObjRef, TargetFilter, TargetRef, check_effect, selector,
};

impl EffectCheck<'_> {
    pub(super) fn cant_be_regenerated(
        &self,
        inner: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if !matches!(
            *inner,
            Effect::Destroy { .. }
                | Effect::DestroyAll(_)
                | Effect::DestroyByCombatHistory(_)
                | Effect::DestroyMatching { .. }
        ) {
            p("\"can't be regenerated\" is about a destroy instruction".into());
        }
        check_effect(inner, mode, has_x, bound, p);
    }

    pub(super) fn damage_by_each(
        &self,
        sources: &card_model::Selector,
        recipient: &Option<card_model::ObjRef>,
        fixed: &Option<u32>,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        selector(sources, p);
        let valid = match recipient {
            None => sources.types == [card_model::CardType::Creature] && fixed.is_none(),
            Some(ObjRef::Triggering) => fixed.is_some(),
            Some(ObjRef::Target(i)) => mode
                .targets
                .get(*i as usize)
                .is_some_and(TargetFilter::requires_creature),
            _ => false,
        };
        if !valid || *fixed == Some(0) {
            p("expected positive damage or power to a creature from each source".into());
        }
    }

    pub(super) fn fight_or_exchange(
        &self,
        first: &card_model::ObjRef,
        second: &card_model::ObjRef,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        for r in [first, second] {
            match r {
                ObjRef::Target(i)
                    if matches!(
                        mode.targets.get(*i as usize),
                        Some(TargetFilter::Creature | TargetFilter::Permanent(_))
                    ) => {}
                ObjRef::Target(0)
                    if matches!(
                        self.e,
                        Effect::ExchangeControl {
                            first: ObjRef::Triggering,
                            ..
                        }
                    ) && mode.targets == [TargetFilter::EntrantsSharedTypeExchange] => {}
                ObjRef::This | ObjRef::Triggering | ObjRef::Host => {}
                ObjRef::Grantor if matches!(self.e, card_model::Effect::Fight { .. }) => {}
                _ => p(format!("expected one permanent of a pair, got {r:?}")),
            }
        }
    }

    pub(super) fn deal_damage(
        &self,
        to: &card_model::TargetRef,
        a: &card_model::Amount,
        by: &card_model::DamageBy,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let creature = |n: u8| {
            matches!(mode.targets.get(n as usize), Some(TargetFilter::Creature))
                || matches!(mode.targets.get(n as usize),Some(TargetFilter::Permanent(v)) if !v.is_empty()&&v.iter().all(|s|s.types==[CardType::Creature]))
        };
        if *by == card_model::DamageBy::ThisWithExcess
            && (!matches!(to, TargetRef::Target(j) if creature(*j)) || a.per_player())
        {
            p("excess damage to a controller needs damage to a targeted creature".into());
        }
        if let card_model::DamageBy::TramplingTarget(i) = by
            && (!creature(*i)
                || !matches!(to,TargetRef::Target(j) if j!=i && creature(*j))
                || !matches!(a,card_model::Amount::OfTarget{slot,what:card_model::Measure::Power} if slot==i))
        {
            p("conditional excess damage needs two creature targets and the first creature's power".into());
        }
        if let card_model::DamageBy::Target(i) = by {
            match mode.targets.get(*i as usize) {
                Some(TargetFilter::Creature | TargetFilter::Permanent(_)) => {}
                other => p(format!(
                    "DamageBy::Target({i}) needs a permanent, got {other:?}"
                )),
            }
        }
        match to {
            TargetRef::Players(r) => self.player(r, p),
            TargetRef::Object(r) => self.obj(r, p),
            TargetRef::AttackDestination
            | TargetRef::EventRecipient
            | TargetRef::OtherCreaturesAndPlayers => {}
            TargetRef::Target(_) => match self.slot(to) {
                None => p(format!("{to:?} has no target slot")),
                Some(TargetFilter::Spell | TargetFilter::SpellMatching(_)) => {
                    p("can't deal damage to a spell".into())
                }
                Some(_) => {}
            },
        }
        self.amount(a, p);
    }

    pub(super) fn choose_damage_redirect(
        &self,
        what: &card_model::Selector,
        p: &mut dyn FnMut(String),
    ) {
        selector(what, p);
        if what.types.is_empty()
            || !what.types.iter().all(CardType::can_be_dealt_damage)
            || *what
                != (card_model::Selector {
                    types: what.types.clone(),
                    controller: card_model::Who::You,
                    ..card_model::Selector::default()
                })
        {
            p("choose a creature, planeswalker or battle you control for the damage".into());
        }
    }

    pub(super) fn prevent_next(&self, to: &card_model::TargetRef, p: &mut dyn FnMut(String)) {
        let e = self.e;
        if let Effect::PreventNextCounted { amount: a, .. } = e {
            self.amount(a, p);
        }
        match to {
            TargetRef::Players(r) => self.player(r, p),
            TargetRef::Object(r) => self.obj(r, p),
            TargetRef::AttackDestination
            | TargetRef::EventRecipient
            | TargetRef::OtherCreaturesAndPlayers => {
                p("an attack or damage recipient is only supported for damage".into())
            }
            TargetRef::Target(_) => match self.slot(to) {
                None => p(format!("{to:?} has no target slot")),
                Some(f)
                    if f.allows_players()
                        || (f.allows_permanents()
                            && !matches!(f, TargetFilter::CardInGraveyard { .. })) => {}
                Some(_) => p("a prevention shield needs a permanent or player".into()),
            },
        }
    }
}
