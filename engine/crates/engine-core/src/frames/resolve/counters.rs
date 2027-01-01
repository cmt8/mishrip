//! CR 122. Counter placement, transfer and removal instructions.

use super::*;

impl ResolveFrame {
    /// CR 107.1b, 608.2b–c,h, 701.15 (2026-11-06). Check the
    /// original seat of each target once, goad the group, then read
    /// all powers before putting the counters on the source.
    pub(super) fn goad_for_power(&self, st: &mut GameState, k: usize) -> Vec<Proposed> {
        let creatures = self.targeted_permanents(st, k);
        for &object in &creatures {
            execute(
                st,
                GameAction::Goad {
                    object,
                    by: self.controller,
                },
            );
        }
        let Some(object) = self.obj(st, k, ObjRef::This) else {
            return Vec::new();
        };
        let power: i64 = creatures
            .into_iter()
            .map(|id| i64::from(chars(st, id).power.unwrap_or_default()))
            .sum();
        let count = power.clamp(0, i64::from(u32::MAX)) as u32;
        if count == 0 {
            return Vec::new();
        }
        vec![Proposed::PutCounters {
            object,
            from_effect: true,
            by: Some(self.controller),
            kind: card_model::CounterKind::PlusOne,
            count,
        }]
    }

    /// CR 122.5 (2026-11-06). Check both ends first. Only live,
    /// legal battlefield objects can supply or receive counters.
    pub(super) fn counter_moves(
        &self,
        st: &GameState,
        k: usize,
        route: &card_model::CounterRoute,
        kind: Option<card_model::CounterKind>,
        count: card_model::MoveCount,
    ) -> CounterMoves {
        use card_model::{CounterRoute, MoveCount};
        let one = |r| self.obj(st, k, r).into_iter().collect::<Vec<_>>();
        let (donors, recipients) = match route {
            CounterRoute::Between { from, to } => (one(*from), one(*to)),
            CounterRoute::Gather { from, to } => (self.matching(st, from), one(*to)),
            CounterRoute::Distribute { from, to } => (one(*from), self.matching(st, to)),
        };
        let mut plan = CounterMoves {
            positive: count == MoveCount::OneOrMore,
            ..CounterMoves::default()
        };
        for from in donors {
            let to: Vec<_> = recipients
                .iter()
                .copied()
                .filter(|&id| id != from)
                .collect();
            let Some(&first) = to.first() else { continue };
            // CR 122.5. Never remove a counter whose destination
            // cannot receive it. Each kind can have different options.
            let mut available = removable(st, Target::Object(from), kind);
            available.retain(|&(kind, _)| {
                to.iter()
                    .any(|&id| crate::layers::can_put_counters(st, id, kind))
            });
            match count {
                MoveCount::One if available.len() > 1 => {
                    let options = available
                        .into_iter()
                        .map(|(kind, _)| OptionDesc::CounterMove {
                            from,
                            to: Some(first),
                            kind,
                        })
                        .collect();
                    plan.choices.push((1, options));
                }
                MoveCount::EachMissing => {
                    for (kind, _) in available {
                        if st.object(first).counters_of(kind) == 0 {
                            plan.transfers.push((from, first, kind, 1));
                        }
                    }
                }
                MoveCount::Any | MoveCount::OneOrMore => {
                    for (kind, n) in available {
                        let options = to
                            .iter()
                            .copied()
                            .filter(|&id| crate::layers::can_put_counters(st, id, kind))
                            .map(Some)
                            .chain([None])
                            .map(|to| OptionDesc::CounterMove { from, to, kind })
                            .collect();
                        plan.choices.push((n, options));
                    }
                }
                MoveCount::One | MoveCount::All => {
                    for (kind, n) in available {
                        let n = if count == MoveCount::One { 1 } else { n };
                        plan.transfers.push((from, first, kind, n));
                    }
                }
            }
        }
        plan.choices.reverse();
        plan
    }

    pub(super) fn counter_recipients(
        &self,
        st: &GameState,
        k: usize,
        from: &card_model::CounterSubject,
    ) -> Vec<Target> {
        use card_model::CounterSubject;
        match from {
            CounterSubject::Each(s) => self
                .matching(st, s)
                .into_iter()
                .map(Target::Object)
                .collect(),
            // CR 608.2b. Use a permanent legal as resolution began.
            // An earlier instruction might have changed its power.
            CounterSubject::Target(i) | CounterSubject::Object(ObjRef::Target(i)) => {
                if let Some(t) = self.target_known(k, *i) {
                    vec![Target::Object(t.object)]
                } else if let Some(Target::Player(p)) = self.target(st, k, TargetRef::Target(*i)) {
                    vec![Target::Player(p)]
                } else {
                    Vec::new()
                }
            }
            CounterSubject::Object(r) => self
                .obj(st, k, *r)
                .map(Target::Object)
                .into_iter()
                .collect(),
            CounterSubject::Players(who) => self
                .players(st, k, *who)
                .into_iter()
                .map(Target::Player)
                .collect(),
        }
    }
}

/// CR 101.4. All choices precede the placements. Attribute
/// each placement to the player who selected the creature.
pub(super) fn chosen_counter_placements(
    chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    kind: card_model::CounterKind,
    count: u32,
) -> Vec<Proposed> {
    chosen
        .into_iter()
        .filter_map(|(player, cards)| {
            Some(Proposed::PutCounters {
                from_effect: true,
                by: Some(player),
                object: *cards.first()?,
                kind,
                count,
            })
        })
        .collect()
}

pub(super) fn removable(
    st: &GameState,
    from: Target,
    kind: Option<card_model::CounterKind>,
) -> Vec<(card_model::CounterKind, u32)> {
    let mut counters = existing_counters(st, from, kind);
    if let Target::Object(id) = from {
        counters.retain(|&(k, _)| crate::layers::can_remove_counters(st, id, k));
    }
    counters
}

pub(super) fn existing_counters(
    st: &GameState,
    from: Target,
    kind: Option<card_model::CounterKind>,
) -> Vec<(card_model::CounterKind, u32)> {
    let counters = match from {
        Target::Player(p) if st.in_game(p) => &st.player(p).counters,
        Target::Object(o)
            if st
                .objects
                .get(&o)
                .is_some_and(|o| o.zone == Zone::Battlefield) =>
        {
            &st.object(o).counters
        }
        _ => return Vec::new(),
    };
    counters
        .iter()
        .filter(|(k, n)| **n > 0 && kind.is_none_or(|kind| kind == **k))
        .map(|(&k, &n)| (k, n))
        .collect()
}

pub(super) fn add_existing_counter(
    by: PlayerId,
    to: Target,
    kind: card_model::CounterKind,
) -> Proposed {
    match to {
        Target::Object(object) => Proposed::PutCounters {
            object,
            kind,
            count: 1,
            by: Some(by),
            from_effect: true,
        },
        Target::Player(player) => Proposed::PlayerCounters {
            player,
            kind,
            count: 1,
            by: Some(by),
        },
    }
}

pub(super) fn remove_counters(from: Target, kind: card_model::CounterKind, n: u32) -> Proposed {
    match from {
        Target::Object(object) => Proposed::RemoveCounters { object, kind, n },
        Target::Player(player) => Proposed::RemovePlayerCounters { player, kind, n },
    }
}

/// CR 701.10e: for each of `objects` still on the battlefield, `PutCounters` of as many
/// counters as it has of each kind (of `kind`, if given), in the order of the counter kinds.
pub(super) fn double_counters(
    st: &GameState,
    by: PlayerId,
    objects: Vec<ObjectId>,
    kind: Option<card_model::CounterKind>,
) -> Vec<Proposed> {
    objects
        .into_iter()
        .filter_map(|id| st.objects.get(&id).filter(|o| o.zone == Zone::Battlefield))
        .flat_map(|o| {
            o.counters
                .iter()
                .filter(|(c, n)| **n > 0 && kind.is_none_or(|kind| kind == **c))
                .map(|(c, n)| Proposed::PutCounters {
                    from_effect: true,
                    by: Some(by),
                    object: o.id,
                    kind: *c,
                    count: *n,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
