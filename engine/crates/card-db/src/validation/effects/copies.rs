//! Copy sources, modifications and token instructions.

use super::{
    Amount, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, Who, check_effect, selector,
};

impl EffectCheck<'_> {
    pub(super) fn share_tokens(&self, make: &card_model::Effect, p: &mut dyn FnMut(String)) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        use card_model::{Amount, PlayerRef};
        let number = |n: &Amount| matches!(n, Amount::Fixed(_) | Amount::X);
        let valid = match make {
            Effect::CreateToken {
                who: PlayerRef::Each,
                count,
                ..
            } => number(count),
            Effect::CreateSizedToken {
                who: PlayerRef::Each,
                count,
                stats,
                tapped: false,
                attacking: false,
                ..
            } => number(count) && number(&stats.0) && number(&stats.1),
            _ => false,
        };
        if valid {
            check_effect(make, mode, has_x, bound, p);
        } else {
            p("sharing requires a token instruction with fixed or X amounts".into());
        }
    }

    pub(super) fn copy_matching(
        &self,
        affected: &card_model::Selector,
        target: &Option<u8>,
        optional: &bool,
        exclude_target: &bool,
        except: &[card_model::CopyExcept],
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        selector(affected, p);
        let scope_ok = if *exclude_target {
            target.is_some()
                && affected.types == [card_model::CardType::Creature]
                && matches!(affected.controller, Who::You | Who::Any)
                && matches!(except, [] | [card_model::CopyExcept::NotLegendary])
        } else {
            affected.controller == Who::You && except.is_empty()
        };
        if !scope_ok
            || !mode.groups.is_empty()
            || match target {
                None => !mode.targets.is_empty(),
                Some(i) => {
                    *i != 0
                        || *optional
                        || !matches!(
                            mode.targets.as_slice(),
                            [TargetFilter::Creature | TargetFilter::Permanent(_)]
                        )
                }
            }
        {
            p("copying a group needs either one permanent target or an untargeted choice".into());
        }
    }

    pub(super) fn become_copy_of_target(
        &self,
        slot: &u8,
        what: &card_model::ObjRef,
        keep_ability: &bool,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if *slot != 0
            || *what != ObjRef::Target(1)
            || *keep_ability
            || !matches!(
                mode.targets.as_slice(),
                [
                    TargetFilter::Permanent(_) | TargetFilter::Creature,
                    TargetFilter::Permanent(_) | TargetFilter::Creature
                ]
            )
            || !matches!(
                mode.groups.as_slice(),
                [card_model::TargetGroup {
                    first: 0,
                    count: 2,
                    min: 2,
                    variable: None,
                    division: None,
                    pair: None,
                    one_graveyard: false
                }]
            )
        {
            p("copying onto a target requires two distinct mandatory permanents".into());
        }
    }

    pub(super) fn copy_permanent(
        &self,
        what: &card_model::CopyWhat,
        count: &card_model::Amount,
        except: &[card_model::CopyExcept],
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        match what {
            card_model::CopyWhat::OwnedExileCreaturesWithCounter(kind) => {
                if !matches!(e,Effect::CopyPermanent{count:Amount::Fixed(1),gains,tapped:true,attacking:true,..}if gains.is_empty()&&except.is_empty())
                    || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.first(), Some(Effect::PutInto{
                        what:ObjRef::Target(0),to:card_model::CardDest::Exile,counters,..}) if counters.as_slice()==[(*kind,1)]))
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::CardInGraveyard {
                            whose: Who::You,
                            ..
                        }]
                    )
                    || !matches!(mode.groups.as_slice(), [group] if group.first==0 && group.min==0 && group.count==1 && group.variable.is_none())
                {
                    p("marked exile copies require a matching optional graveyard target and one attacking copy per creature card".into());
                }
            }
            card_model::CopyWhat::AttachedNontokens => {
                self.obj(&ObjRef::Triggering, p);
                if !mode.targets.is_empty()
                    || !matches!(e,Effect::CopyPermanent{count:Amount::Fixed(1),gains,tapped:false,attacking:false,..}if gains.is_empty()&&except.is_empty())
                {
                    p("attachment copies need one plain copy per nontoken permanent on the triggering creature".into());
                }
            }
            card_model::CopyWhat::ChooseDifferentNames(s) => {
                selector(s, p);
                if s.token != Some(true)
                    || s.controller != Who::You
                    || !mode.targets.is_empty()
                    || !matches!(e,Effect::CopyPermanent{count:Amount::Fixed(1),gains,tapped:false,attacking:false,..}if gains.is_empty()&&except.is_empty())
                {
                    p("copies with different names require one unmodified copy per chosen token you control".into());
                }
            }
            card_model::CopyWhat::Choose(s) => {
                selector(s, p);
                if !except.is_empty() || *count != card_model::Amount::Fixed(1) {
                    p("a choice of permanent to copy needs a single unmodified copy".into());
                }
            }
            card_model::CopyWhat::Populate
            | card_model::CopyWhat::LinkedCard
            | card_model::CopyWhat::LinkedPerOpponent => {
                if !except.is_empty() || *count != card_model::Amount::Fixed(1) {
                    p("populate creates a single unmodified copy".into());
                }
            }
            card_model::CopyWhat::CombinedCreature(_) => {
                if !matches!(e, Effect::CopyPermanent {
                        count: card_model::Amount::Fixed(1),
                        gains, tapped:false, attacking:false, ..
                    } if gains.is_empty() && except.is_empty())
                {
                    p(
                        "a combined creature needs one copy with only the specified exceptions"
                            .into(),
                    );
                }
            }
            card_model::CopyWhat::DestroyedThisWay => {
                let artifact = card_model::Selector {
                    types: vec![card_model::CardType::Artifact],
                    ..Default::default()
                };
                let linked = matches!(&mode.effect,Effect::Seq(parts)
                    if matches!(parts.as_slice(),[Effect::Note(batch),follow]
                        if matches!(batch.as_ref(),Effect::EachTarget(inner)
                            if matches!(inner.as_ref(),Effect::Destroy{what:ObjRef::Target(0)}))
                        && follow.copies_destroyed_group()));
                if mode.variable_targets() != Some(card_model::VariableTargets::UpToX)
                    || mode.targets != [card_model::TargetFilter::Permanent(vec![artifact])]
                    || !linked
                {
                    p("copying destroyed artifacts requires one destruction group and its conditional copies".into());
                }
            }
            card_model::CopyWhat::DeadWithHalfStats => {
                if !except.is_empty() || !matches!(count, card_model::Amount::Fixed(1..)) {
                    p("copies of a destroyed creature require a positive count and no other exceptions".into());
                }
            }
            card_model::CopyWhat::TargetWithEntryCounters { target, number, .. } => {
                self.obj(&ObjRef::Target(*target), p);
                if *number == 0 || *count != Amount::Fixed(1) {
                    p("one token with a positive entry count required".into());
                }
            }
            card_model::CopyWhat::Obj(r) => self.obj(r, p),
            card_model::CopyWhat::AttackingOtherOpponents
            | card_model::CopyWhat::DelayedDeparture { .. }
            | card_model::CopyWhat::CastSpellToken => {}
            card_model::CopyWhat::AttackingSamePlayer => self.obj(&ObjRef::Target(0), p),
            card_model::CopyWhat::DeadForLinkedReturn
            | card_model::CopyWhat::ReplacePriorTokens
            | card_model::CopyWhat::OriginalCastTarget
            | card_model::CopyWhat::TriggeringController => self.obj(&ObjRef::Triggering, p),
            card_model::CopyWhat::SourceForPlayer(i) => {
                if !matches!(
                    mode.targets.get(*i as usize),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ) {
                    p("creating a copy for another player needs a player target".into());
                }
            }
            card_model::CopyWhat::TargetForPlayer { player, model } => {
                if !mode.groups.is_empty()
                    || !matches!(
                        mode.targets.get(*player as usize),
                        Some(TargetFilter::Player | TargetFilter::Opponent)
                    )
                    || !matches!(
                        mode.targets.get(*model as usize),
                        Some(TargetFilter::Creature | TargetFilter::Permanent(_))
                    )
                {
                    p("copy creation needs a mandatory player and permanent target".into());
                }
            }
            card_model::CopyWhat::EnteringTokens
            | card_model::CopyWhat::OneEntrant
            | card_model::CopyWhat::SacrificedPermanent
            | card_model::CopyWhat::DiscardedCreature
            | card_model::CopyWhat::YourGraveyardCreatures => {}
            card_model::CopyWhat::EachTarget => {
                let bounded = matches!(count, Amount::Fixed(1..))
                    && card_model::TargetGroup::optional_permanents(&mode.targets, &mode.groups);
                let variable = matches!(
                    (mode.variable_targets(), count),
                    (
                        Some(
                            card_model::VariableTargets::AnyNumber
                                | card_model::VariableTargets::PerOpponent { required: false }
                        ),
                        Amount::Fixed(1..)
                    ) | (Some(card_model::VariableTargets::ExactlyX), Amount::X)
                ) && matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::Creature | TargetFilter::Permanent(_)]
                );
                if !bounded && !variable {
                    p("group copy requires permanent targets and a compatible count".into());
                }
            }
            card_model::CopyWhat::Each(s) => selector(s, p),
            card_model::CopyWhat::EachOfPlayer { what, target } => {
                if !matches!(
                    mode.targets.get(*target as usize),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ) || what.controller != card_model::Who::Any
                {
                    p("copying a player's permanents requires a player target and no other controller filter".into());
                }
                selector(what, p);
            }
        }
        self.amount(count, p);
    }

    pub(super) fn grant_created_tokens(
        &self,
        create: &card_model::Effect,
        keywords: &[card_model::Keyword],
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if keywords.is_empty()
            || !matches!(
                create,
                Effect::CreateToken {
                    who: PlayerRef::You,
                    ..
                } | Effect::CreateTappedToken {
                    who: PlayerRef::You,
                    ..
                } | Effect::CreateSizedToken {
                    who: PlayerRef::You,
                    ..
                } | Effect::CreateAttackingToken {
                    who: PlayerRef::You,
                    ..
                } | Effect::CopyPermanent {
                    what: card_model::CopyWhat::Obj(ObjRef::Target(_) | ObjRef::Triggering),
                    ..
                }
            )
        {
            p("a keyword grant needs a nonempty keyword list and a token creation".into());
        }
        check_effect(create, mode, has_x, bound, p);
    }

    pub(super) fn tokens_for_moved(&self, exiled: &bool, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        let group = match &mode.effect {
            Effect::May(inner) => inner.as_ref(),
            other => other,
        };
        let valid = if let Effect::Seq(steps) = group
            && let [Effect::Note(moved), payment] = steps.as_slice()
            && payment == e
        {
            match moved.as_ref() {
                    Effect::EachTarget(inner) => *exiled
                        && matches!(**inner, Effect::Exile { what: ObjRef::Target(0) })
                        && mode.targets == [TargetFilter::Creature]
                        && mode.variable_targets() == Some(card_model::VariableTargets::ExactlyX),
                    Effect::Together(moves) => !exiled
                        && !moves.is_empty() && moves.len() == mode.targets.len()
                        && moves.iter().enumerate().all(|(i,m)| matches!(m, Effect::Destroy { what: ObjRef::Target(n) } if i == usize::from(*n))),
                    _ => false,
                }
        } else {
            false
        };
        if !valid {
            p("token recipients require the matching group of moved permanents".into());
        }
    }
}
