//! CR 608.2c–f. Sequence, divide and combine instructions in their original order,
//! including the batches that can share one set of targets.

use super::*;

impl ResolveFrame {
    pub(super) fn eval_seq(&mut self, st: &GameState, k: usize, v: Vec<Effect>) -> Vec<Proposed> {
        // CR 701.66b. This continuation runs after counter replacements
        // and installation of the delayed ability, before the next effect.
        if let Some((_, _, ability)) = Effect::earthbend_parts(&v)
            && st.needs_bend_history()
        {
            self.work.push(Work::CheckEarthbend {
                first_id: st.next_effect_id,
                ability,
            });
        }
        // D-2153. Each independent copy-and-delay instruction
        // watches only the tokens from this iteration, even if
        // an earlier iteration also created tokens (CR 603.7c).
        if let [
            Effect::Note(copy),
            Effect::DelayedTrigger {
                objects: Some(ObjRef::Noted),
                ..
            },
        ] = v.as_slice()
            && matches!(
                copy.as_ref(),
                Effect::CopyPermanent {
                    what: card_model::CopyWhat::Choose(_),
                    count: Amount::Fixed(1),
                    ..
                }
            )
        {
            self.noted.clear();
            self.moving.clear();
        }
        for e in v.into_iter().rev() {
            self.queue_effect(k, e);
        }
        Vec::new()
    }

    pub(super) fn eval_divide(&mut self, st: &mut GameState, k: usize, first: u8) -> Vec<Proposed> {
        // CR 608.2b: keep the announced amount on each slot.
        // Normal target checks discard illegal shares. As with
        // Together, all the remaining events are one batch.
        let Some(d) = self
            .object
            .and_then(|id| st.stack_object(id))
            .and_then(|so| {
                so.divisions
                    .iter()
                    .find(|d| d.mode == k && d.first == first)
            })
            .cloned()
        else {
            return Vec::new(); // zero targets chosen
        };
        if d.kind == card_model::DivisionKind::Damage {
            // D-1039. Preserve indices beyond 255 just as for
            // variable counter divisions. Lost shares stay lost.
            return d
                .shares
                .into_iter()
                .enumerate()
                .filter_map(|(j, n)| {
                    let to = match self.target_at(st, k, usize::from(first) + j)? {
                        Target::Player(p) => DamageTarget::Player(p),
                        Target::Object(o) => DamageTarget::Object(o),
                    };
                    self.damage_by(st, k, DamageBy::This, to, n)
                })
                .collect();
        }
        if let card_model::DivisionKind::Counters(kind) = d.kind {
            // D-1009. A variable division can have many more
            // recipients than the printed u8 target slots.
            return d
                .shares
                .into_iter()
                .enumerate()
                .filter_map(|(j, count)| {
                    let Target::Object(object) = self.target_at(st, k, usize::from(first) + j)?
                    else {
                        return None;
                    };
                    Some(Proposed::PutCounters {
                        from_effect: true,
                        by: Some(self.controller),
                        object,
                        kind,
                        count,
                    })
                })
                .collect();
        }
        d.shares
            .into_iter()
            .enumerate()
            .flat_map(|(j, amount)| self.eval(st, k, d.kind.share(first + j as u8, amount)))
            .collect()
    }

    pub(super) fn eval_each_target(
        &mut self,
        st: &mut GameState,
        k: usize,
        inner: Box<Effect>,
    ) -> Vec<Proposed> {
        // D-192, CR 608.2b. Bind the same printed slot to each
        // legal target, retaining its own legality and LKI. A
        // per-target instruction never suspends on this binding.
        // Restore the chosen order before applying the event batch.
        let first = inner.repeated_slot().expect("validated repeated target");
        // D-1469, CR 121.2c. Each selected player completes
        // their draws before the next in turn order starts.
        if let Effect::Draw {
            amount: Amount::Fixed(count),
            ..
        } = inner.as_ref()
        {
            return self
                .players_apnap(st, k, PlayerRef::TargetedPlayers)
                .into_iter()
                .filter_map(|player| Proposed::draws(player, *count))
                .collect();
        }
        // D-734, D-1409. Store concrete seats before the
        // first decision. CR 101.4 puts both sacrifices and
        // discards in active player order.
        if let Effect::LoseLife { amount, .. } = inner.as_ref() {
            return self.lose_life_for(st, k, self.targeted_players(st, k), amount);
        }
        if matches!(*inner, Effect::Discard { .. } | Effect::Sacrifice { .. }) {
            let (choice, amount) = match *inner {
                Effect::Sacrifice { amount, what, .. } => {
                    (PlayerChoice::Sacrifice(Box::new(what)), amount)
                }
                Effect::Discard { amount, .. } => (PlayerChoice::Discard, amount),
                _ => unreachable!(),
            };
            self.begin_player_choices(
                choice,
                self.amount(st, k, &amount),
                self.players_apnap(st, k, PlayerRef::TargetedPlayers),
            );
            return Vec::new();
        }
        // CR 608.2b–c. Move the surviving targets together
        // with their counters. Do not queue work that could
        // outlive a temporary target binding.
        if let Effect::PutInto {
            to: CardDest::Exile,
            counters,
            ..
        } = &*inner
        {
            return (0..self.targets[k].len())
                .filter_map(|i| {
                    let Target::Object(card) = self.target_at(st, k, i)? else {
                        return None;
                    };
                    let mut mv = move_to(card, CardDest::Exile);
                    if let Proposed::Move {
                        counters: marks, ..
                    } = &mut mv
                    {
                        marks.extend(counters.iter().copied());
                    }
                    Some(mv)
                })
                .collect();
        }
        // CR 401.4, 401.7. These are a single batch of
        // moves. Different opponents may control cards
        // with the same owner, who orders just their group.
        if let Effect::PutInto {
            below,
            to: CardDest::LibraryTop,
            ..
        } = &*inner
        {
            let objects: Vec<_> = (0..self.targets[k].len())
                .filter_map(|i| match self.target_at(st, k, i)? {
                    Target::Object(id) => Some(id),
                    _ => None,
                })
                .collect();
            // D-636, CR 701.24d. Shuffle even when the player
            // chose zero cards. The order before shuffling is immaterial.
            if inner.shuffled_target() {
                self.work.push(Work::Shuffle {
                    players: vec![self.controller],
                });
                let moves = objects
                    .into_iter()
                    .map(|o| move_to(o, CardDest::LibraryTop))
                    .collect();
                self.queue_moves(moves);
                return Vec::new();
            }
            self.put_library_group(st, objects, CardDest::LibraryTop, *below);
            return Vec::new();
        }
        // CR 608.2b. The surviving cards enter as one event,
        // including when selected from different graveyards.
        if matches!(
            *inner,
            Effect::May(_)
                | Effect::ReturnToBattlefield { .. }
                | Effect::PutInto {
                    to: CardDest::Battlefield { .. },
                    ..
                }
        ) {
            let controller =
                (!matches!(*inner, Effect::ReturnToBattlefield { .. })).then_some(self.controller);
            if controller.is_some_and(|p| !st.in_game(p)) {
                return Vec::new();
            }
            let cards: Vec<_> = (0..self.targets[k].len())
                .filter_map(|i| {
                    let Target::Object(id) = self.target_at(st, k, i)? else {
                        return None;
                    };
                    // CR 304.4, 307.4. A subtype can match a
                    // kindred instant or sorcery. It stays put.
                    if st.objects.get(&id)?.zone != Zone::Graveyard
                        || !chars(st, id).is_permanent_type()
                    {
                        return None;
                    }
                    Some(id)
                })
                .collect();
            if let Effect::PutInto { entering, .. } = inner.as_ref() {
                self.return_targets(cards, controller, entering, None, false);
            } else if !cards.is_empty() {
                self.work.push(Work::ReturnTargets {
                    cards,
                    controller,
                    optional: matches!(*inner, Effect::May(_)),
                });
            }
            return Vec::new();
        }
        // D-732. One layer timestamp for the whole set
        // and a single duration tracking the original source.
        if let Effect::ApplyUntil { effects, until, .. } = inner.as_ref() {
            let objects = (0..self.targets[k].len())
                .filter_map(|i| match self.target_at(st, k, i)? {
                    Target::Object(id) if st.object(id).zone == Zone::Battlefield => Some(id),
                    _ => None,
                })
                .collect();
            self.add_continuous(st, k, objects, effects.clone(), false, Some(*until));
            return Vec::new();
        }
        // CR 608.2. Apply one effect to the entire legal set.
        let animation = inner.creature_animation();
        if let Effect::Apply {
            effects,
            until_end_of_turn,
            ..
        } = &*inner
            && (animation.is_some()
                || effects.iter().all(|part| {
                    matches!(
                        part,
                        ContinuousEffect::GainControl
                            | ContinuousEffect::AddKeywords(_)
                            | ContinuousEffect::GrantAbilities(_)
                    ) || part.shared_stat_change()
                }))
        {
            let objects: Vec<_> = (0..self.targets[k].len())
                .filter_map(|i| match self.target_at(st, k, i)? {
                    Target::Object(id) if st.object(id).zone == Zone::Battlefield => Some(id),
                    _ => None,
                })
                .collect();
            // CR 603.7c. A delayed sacrifice follows exactly
            // this group, regardless of subsequent type changes.
            if animation.is_some_and(|(types, ..)| types.is_empty()) {
                self.note_permanents(&objects);
            }
            self.add_continuous(st, k, objects, effects.clone(), *until_end_of_turn, None);
            return Vec::new();
        }
        // CR 702.26, 701.3. Phase the whole group together (a
        // selected attachment can also be on a selected host).
        // Attach the selected Equipment as one instruction.
        // CR 603.10. Untap all legal targets together too.
        if matches!(
            *inner,
            Effect::PhaseOut { .. } | Effect::Attach { .. } | Effect::Untap { .. }
        ) {
            let objects = self.targeted_permanents(st, k);
            if let Effect::Attach { to, .. } = *inner {
                self.push_attach(st, k, objects, to);
            } else if matches!(*inner, Effect::Untap { .. }) {
                Self::untap_set(st, objects);
            } else if !objects.is_empty() {
                execute(st, GameAction::PhaseOut { objects });
            }
            return Vec::new();
        }
        let mut events = Vec::new();
        // Targets are compact, but target_info is indexed by expanded
        // slot. The two differ when the first optional target was skipped.
        let start = self.target_gaps.before(k, first);
        for i in start..self.targets[k].len() {
            let slot = self.target_gaps.slot(k, i);
            if self.target_at(st, k, slot).is_none() {
                continue;
            }
            self.targets[k].swap(start, i);
            self.target_info[k].swap(first, slot);
            // D-2313. Resolve a fixed placement on this bound
            // slot before the temporary target binding ends.
            // Accumulate every placement in the same batch.
            if let Effect::If { test, then } = inner.as_ref()
                && inner.target_counters_by_control().is_some()
            {
                if self.decides(st, k, test) == Some(true) {
                    events.extend(self.eval(st, k, (**then).clone()));
                }
            } else {
                events.extend(self.eval(st, k, (*inner).clone()));
            }
            self.target_info[k].swap(first, slot);
            self.targets[k].swap(start, i);
        }
        events
    }

    pub(super) fn eval_together(
        &mut self,
        st: &mut GameState,
        k: usize,
        v: Vec<Effect>,
    ) -> Vec<Proposed> {
        // CR 608.2c, 903.9b. Collect both public zones before
        // replacement choices, then move the whole group at once.
        if Effect::returns_own_commanders(&v) {
            return [CardZone::Command, CardZone::Graveyard]
                .into_iter()
                .flat_map(|zone| zone_cards(st, zone, self.controller))
                .filter(|&id| st.is_commander(id))
                .map(|id| move_to(id, CardDest::Hand))
                .collect();
        }
        // CR 122.6, 614.16. If the source is itself the
        // target of the same placement, merge the two units
        // of that kind before any modifiers apply.
        if let Some((first, second)) = Effect::source_and_target_counters(&v)
            && self.obj(st, k, ObjRef::Target(0)) == Some(self.source)
        {
            return core::iter::once(first)
                .chain(second)
                .flat_map(|kind| {
                    self.eval(
                        st,
                        k,
                        Effect::PutCounters {
                            what: ObjRef::This,
                            kind,
                            count: Amount::Fixed(2),
                        },
                    )
                })
                .collect();
        }
        // D-1033. Do not place each target separately. The
        // replacements and each owner's order apply to the group.
        if let [
            Effect::PutInto {
                to: to @ (CardDest::LibraryTop | CardDest::LibraryBottom),
                below,
                ..
            },
            _,
            ..,
        ] = v.as_slice()
            && v.iter().all(|e| {
                matches!(e, Effect::PutInto {
                        what: ObjRef::Target(_), shuffle: false, to: dest, below: n, ..
                    } if dest == to && n == below)
            })
        {
            let mut objects = Vec::new();
            for part in &v {
                if let Effect::PutInto { what, .. } = part
                    && let Some(id) = self.obj(st, k, *what)
                    && !objects.contains(&id)
                {
                    objects.push(id);
                }
            }
            self.put_library_group(st, objects, *to, *below);
            return Vec::new();
        }
        // CR 614.16, 616.1. One instruction creating
        // several kinds of tokens for the same player
        // is one event, including during replacements.
        let mixed = v.len() > 1
            && v.iter().all(|e| {
                matches!(
                    e,
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        ..
                    }
                )
            });
        let damage_pair = matches!(
            v.as_slice(),
            [
                Effect::DealDamage { .. },
                Effect::DealDamage { .. } | Effect::DamageEach { .. }
            ]
        );
        let mut events: Vec<_> = v.into_iter().flat_map(|e| self.eval(st, k, e)).collect();
        if mixed && let Some((Proposed::CreateTokens { more, .. }, rest)) = events.split_first_mut()
        {
            more.extend(rest.iter().map(|e| {
                let Proposed::CreateTokens { token, count, .. } = e else {
                    unreachable!("ordinary tokens")
                };
                (*token, *count)
            }));
            events.truncate(1);
        }
        // D-258. The first recipient can also receive the
        // second amount from this source. Combine them before
        // prevention, replacements and damage triggers.
        if damage_pair
            && let Some((
                Proposed::Damage {
                    source,
                    target,
                    amount,
                    ..
                },
                rest,
            )) = events.split_first_mut()
            && let Some((i, extra)) = rest.iter().enumerate().find_map(|(i, e)| match e {
                Proposed::Damage {
                    source: by,
                    target: to,
                    amount: n,
                    ..
                } if by == source && to == target => Some((i, *n)),
                _ => None,
            })
        {
            *amount = amount.saturating_add(extra);
            events.remove(i + 1);
        }
        // CR 115.3. A permanent can fill multiple independent
        // slots. One instruction must propose destroying it only
        // once, including before regeneration or other replacements.
        if let [a @ Proposed::Move { .. }, b] = events.as_slice()
            && a == b
        {
            events.pop();
        } else if events.len() > 2
            && events.iter().all(|e| {
                matches!(
                    e,
                    Proposed::Move {
                        cause: MoveCause::Destroy,
                        ..
                    }
                )
            })
        {
            let mut seen = alloc::collections::BTreeSet::new();
            events.retain(|e| matches!(e, Proposed::Move {object,..} if seen.insert(*object)));
        }
        events
    }
}
