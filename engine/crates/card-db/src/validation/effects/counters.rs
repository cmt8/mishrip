//! Counter recipients, movement, removal and counter-based choices.

use super::{Amount, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, selector};

impl EffectCheck<'_> {
    pub(super) fn random_missing_counter(
        &self,
        kinds: &[card_model::CounterKind],
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if kinds.len() < 2
            || kinds
                .iter()
                .enumerate()
                .any(|(i, k)| kinds[..i].contains(k))
            || !mode.targets.is_empty()
            || !mode.groups.is_empty()
        {
            p("random missing counters need distinct kinds and no targets".into());
        }
    }

    pub(super) fn put_chosen_counter(
        &self,
        what: &card_model::ObjRef,
        fixed: &Option<card_model::CounterKind>,
        kinds: &[card_model::CounterKind],
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        self.obj(what, p);
        let optional = *what == ObjRef::Target(0)
            && mode.targets.len() == 1
            && matches!(mode.groups.as_slice(),[g] if g.first==0 && g.min==0 && g.count==1 && g.variable.is_none());
        if kinds.len() < 2
            || fixed.is_some_and(|k| kinds.contains(&k))
            || kinds
                .iter()
                .enumerate()
                .any(|(i, k)| kinds[..i].contains(k))
            || (!optional && !mode.groups.is_empty())
            || !matches!(
                what,
                ObjRef::This
                    | ObjRef::Host
                    | ObjRef::Noted
                    | ObjRef::Target(_)
                    | ObjRef::Triggering
            )
        {
            p("a counter choice needs distinct kinds and a single permanent".into());
        }
    }

    pub(super) fn add_existing_counter(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !mode.groups.is_empty()
            || !matches!(
                mode.targets.as_slice(),
                [TargetFilter::Permanent(_) | TargetFilter::PlayerOr(_) | TargetFilter::Player]
            )
        {
            p("choosing a counter requires one permanent or player target".into());
        }
    }

    pub(super) fn add_lore_to_copies(&self, max: &u32, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        if *max == 0
            || !mode.groups.is_empty()
            || !matches!(mode.targets.as_slice(), [TargetFilter::Permanent(_)])
            || !matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[
                    Effect::Note(created),put,Effect::DelayedTrigger{objects:Some(ObjRef::Noted),window:card_model::DelayWindow::Next,..}
                ] if put==e && matches!(created.as_ref(),Effect::CopyPermanent{
                    what:card_model::CopyWhat::Obj(ObjRef::Target(0)),count:Amount::Fixed(1),..})))
        {
            p("adding lore to copies requires a positive bound and a recorded token group from a single permanent target".into());
        }
    }

    pub(super) fn choose_counters_from_exile(
        &self,
        what: &card_model::Selector,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        selector(what, p);
        if mode.targets != [TargetFilter::Creature]
            || !mode.groups.is_empty()
            || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                    [Effect::Note(exile),Effect::ChooseCountersFromExile{..},..] if matches!(exile.as_ref(),Effect::Exile{what:ObjRef::Target(0)})))
        {
            p("a counter choice based on exile needs a preceding targeted creature exile".into());
        }
    }

    pub(super) fn blight(
        &self,
        who: &card_model::PlayerRef,
        count: &u32,
        p: &mut dyn FnMut(String),
    ) {
        self.player(who, p);
        if *count == 0
            || !matches!(
                who,
                PlayerRef::You | PlayerRef::Target(_) | PlayerRef::Each | PlayerRef::EachOpponent
            )
        {
            p("blight requires a positive amount and an explicit affected player or group".into());
        }
    }

    pub(super) fn put_counters_all(
        &self,
        what: &card_model::Selector,
        controller: &Option<u8>,
        by_target: &bool,
        count: &card_model::Amount,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if *by_target && controller.is_none() {
            p("a targeted counter placer requires a player target".into());
        }
        if let Some(i) = controller
            && !matches!(
                mode.targets.get(usize::from(*i)),
                Some(TargetFilter::Player | TargetFilter::Opponent)
            )
        {
            p("PutCountersAll requires a targeted player as controller".into());
        }
        selector(what, p);
        self.amount(count, p);
    }

    pub(super) fn move_counters(
        &self,
        route: &card_model::CounterRoute,
        count: &card_model::MoveCount,
        kind: &Option<card_model::CounterKind>,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        use card_model::{CounterRoute, MoveCount};
        if matches!(count, MoveCount::EachMissing | MoveCount::OneOrMore)
            && (kind.is_some()
                || !matches!(
                    (count, route),
                    (
                        MoveCount::EachMissing,
                        CounterRoute::Between {
                            from: ObjRef::Target(0),
                            to: ObjRef::This
                        }
                    ) | (
                        MoveCount::OneOrMore,
                        CounterRoute::Between {
                            from: ObjRef::This,
                            to: ObjRef::Target(0)
                        }
                    )
                )
                || mode.targets.len() != 1
                || !mode.groups.is_empty())
        {
            p("moving counters of missing kinds or a positive total requires one target and this source".into());
        }
        let permanent = |r: &ObjRef, p: &mut dyn FnMut(String)| {
            self.obj(r, p);
            match r {
                ObjRef::This | ObjRef::Triggering => {}
                ObjRef::Target(i)
                    if matches!(
                        mode.targets.get(*i as usize),
                        Some(TargetFilter::Creature | TargetFilter::Permanent(_))
                    ) => {}
                _ => p("a counter move needs a permanent at each end".into()),
            }
        };
        match route {
            CounterRoute::Between { from, to } => {
                permanent(from, p);
                permanent(to, p);
            }
            CounterRoute::Gather { from, to } => {
                selector(from, p);
                permanent(to, p);
                if *count == MoveCount::One {
                    p("ambiguous single counter across permanents".into());
                }
            }
            CounterRoute::Distribute { from, to } => {
                permanent(from, p);
                selector(to, p);
                if *count != MoveCount::Any {
                    p("distributing counters requires an optional quantity".into());
                }
            }
        }
    }

    pub(super) fn remove_counters(
        &self,
        from: &card_model::CounterSubject,
        kind: &Option<card_model::CounterKind>,
        count: &Option<card_model::Amount>,
        up_to: &bool,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        use card_model::CounterSubject;
        let choice = *up_to || kind.is_none() && count.is_some();
        if let Some(n) = count {
            self.amount(n, p);
        } else if *up_to
            && !(kind.is_none()
                && mode.groups.is_empty()
                && matches!(from,CounterSubject::Target(i) if mode.targets.get(*i as usize).is_some_and(|f|f.allows_permanents()&&!f.allows_players())))
        {
            p("unbounded counter removal requires a single permanent target".into());
        }
        match from {
            CounterSubject::Target(i) => match mode.targets.get(*i as usize) {
                Some(f) if f.allows_permanents() || f.allows_players() => {}
                _ => p(format!("no permanent or player target in slot {i}")),
            },
            CounterSubject::Object(r) => {
                self.obj(r, p);
                if matches!(
                    r,
                    ObjRef::ThisCard
                        | ObjRef::DepartedAura { .. }
                        | ObjRef::TriggeringCard
                        | ObjRef::DiscardedCard
                        | ObjRef::Noted
                ) {
                    p("counter removal needs one permanent".into());
                }
            }
            CounterSubject::Players(r) => {
                self.player(r, p);
                if choice {
                    p("choosing counters across players".into());
                }
            }
            CounterSubject::Each(s) => {
                selector(s, p);
                if choice {
                    p("choosing counters across permanents".into());
                }
            }
        }
    }

    pub(super) fn mark_counter_recipients(
        &self,
        each: &Option<card_model::Selector>,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if let Some(affected) = each {
            selector(affected, p);
            if !mode.targets.is_empty() {
                p("a simultaneous counter batch has no targets".into());
            }
        } else if !matches!(
            mode.targets.as_slice(),
            [TargetFilter::Permanent(_) | TargetFilter::Creature]
        ) {
            p("a counter placement needs a single permanent target".into());
        }
    }
}
