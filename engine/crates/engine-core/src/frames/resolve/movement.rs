//! CR 400.7, 608.2c, 614. Coordinate legal zone changes, replacement
//! batches and the results available to following instructions.

use super::*;

impl ResolveFrame {
    /// CR 508.4. A specified player remains the only possible
    /// defender. Never turn a missing event player into a free choice.
    pub(super) fn attacking_entry_cause(&self, fixed_defender: bool) -> MoveCause {
        if fixed_defender {
            self.facts
                .player
                .map_or(MoveCause::Rule, |defender| MoveCause::EnterAttacking {
                    defender: Some(defender),
                })
        } else {
            MoveCause::EnterAttacking { defender: None }
        }
    }

    /// CR 608.2h. A controller gets credit only for actual arrivals,
    /// using the controller immediately before the permanent left.
    pub(super) fn moved_count(&self, st: &GameState, player: PlayerId, dest: Zone) -> u32 {
        self.noted
            .iter()
            .filter(|note| {
                note.at == dest
                    && st.objects.get(&note.object).is_some_and(|o| o.zone == dest)
                    && note.before.as_ref().is_some_and(|c| c.controller == player)
            })
            .count() as u32
    }

    /// CR 101.2, 603.7, 608.2d, 614.17. Test the resolving object,
    /// not its source. A delayed trigger can outlive the source.
    /// Spell and activation costs never pass through this filter.
    pub(super) fn prohibited_move(&self, st: &GameState, id: ObjectId, exile: bool) -> bool {
        let Some(cause) = self.object.and_then(|o| st.stack_object(o)) else {
            return false;
        };
        let triggered = matches!(
            cause.kind,
            StackKind::Ability {
                triggered: true,
                ..
            }
        );
        if (exile && !triggered) || !st.still_there(id) || st.object(id).zone != Zone::Battlefield {
            return false;
        }
        let view = crate::layers::view(st);
        let Some(affected) = view.get(&id) else {
            return false;
        };
        let yours = affected.controller == cause.controller;
        if (yours && !triggered) || (!yours && exile) {
            return false;
        }
        st.zones.battlefield.iter().any(|&source| {
            let c = &view[&source];
            c.controller == affected.controller
                && c.abilities
                    .iter()
                    .any(|&index| match st.catalog.ability(index) {
                        // D-1476. Compare to the player making the sacrifice
                        // even when the permanent has a different owner.
                        AbilityDef::OpponentsCantCauseSacrifice => !yours,
                        AbilityDef::CantMoveFromTrigger { on, exile: e } => {
                            yours
                                && *e == exile
                                && crate::layers::matches(
                                    st,
                                    on,
                                    affected,
                                    st.object(id),
                                    source,
                                    c.controller,
                                )
                        }
                        _ => false,
                    })
        })
    }

    /// CR 700.3. One batch. Neither destination is a draw or a mill.
    /// End the public reveal only for the previously exposed cards.
    pub(super) fn move_piles(
        &mut self,
        st: &GameState,
        shown: Vec<ObjectId>,
        hand: Vec<ObjectId>,
        grave: Vec<ObjectId>,
    ) -> Frame {
        self.work.push(Work::FinishPiles(shown));
        let moves = hand
            .into_iter()
            .map(|id| Proposed::moving(id, Zone::Hand, MoveCause::Rule))
            .chain(
                grave
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Rule)),
            )
            .collect();
        self.apply(st, moves)
    }

    /// CR 700.3, 701.21. A prohibition affects only the sacrifice.
    pub(super) fn allowed_sacrifices(
        &self,
        st: &GameState,
        cards: impl Iterator<Item = ObjectId>,
    ) -> Vec<Proposed> {
        cards
            .filter(|&id| {
                crate::layers::can_sacrifice(st, id) && !self.prohibited_move(st, id, false)
            })
            .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
            .collect()
    }

    /// The events go through the replacement pipeline in an `ApplyFrame`; the zone changes
    /// among them are looked at when this frame resumes, if they concern "those cards".
    pub(super) fn apply(&mut self, st: &GameState, mut events: Vec<Proposed>) -> Frame {
        // Determine prohibitions before simultaneous moves or
        // remembering anything that would have moved.
        events.retain(|event| match event {
            Proposed::Move {
                object,
                cause: MoveCause::Sacrifice | MoveCause::Exploit { .. },
                ..
            } => !self.prohibited_move(st, *object, false),
            Proposed::Move {
                object,
                to: Zone::Exile,
                ..
            } => !self.prohibited_move(st, *object, true),
            _ => true,
        });
        // CR 118.12. When the discard itself is the first
        // instruction of “if you do”, it is a resolution cost.
        // Remembering or showing the cards wraps that same action.
        let payment = matches!(
            self.work
                .iter()
                .rev()
                .find(|w| !matches!(w, Work::EndNote | Work::EndShown { .. })),
            Some(Work::IfDone { .. })
        );
        for e in &mut events {
            if payment
                && let Proposed::Move { cause, .. } = e
                && matches!(cause, MoveCause::EffectDiscard { .. })
            {
                *cause = MoveCause::Discard;
            }
            // D-1743. Costs imposed during resolution and optional
            // discards still have a cause. A cost paid to cast or
            // activate, and cleanup, never pass through this path.
            e.note_discard_cause(st, self.controller);
            // CR 701.9c. The hand may already be publicly revealed.
            // An effect explicitly revealing it sets the same flag.
            if let Proposed::Move {
                object,
                cause: MoveCause::EffectDiscard { revealed } | MoveCause::Connive { revealed, .. },
                ..
            } = e
            {
                *revealed |= st.revealed_in_hand(*object);
            }
            if let Proposed::Mill { player, count, .. } = *e
                && (self.noting.is_some() || !self.noted.is_empty())
            {
                // CR 701.17c. If the player can change the amount,
                // keep candidates privately through their replacement
                // choices. settle() forgets every unmoved object.
                let pending = crate::replacement::Pending {
                    event: e.clone(),
                    applied: Vec::new(),
                };
                let n = if crate::replacement::applicable(st, &pending).is_empty() {
                    count
                } else {
                    u32::MAX
                };
                for old in top_cards(st, player, n) {
                    if self.noting.is_some() || self.noted.iter().any(|x| x.object == old) {
                        self.moving.push(Moving {
                            old,
                            card: st.object(old).card_instance,
                            to: Zone::Graveyard,
                            before: chars(st, old),
                        });
                    }
                }
            }
            if let Proposed::Move {
                object, to, cause, ..
            } = e
                && (self.noting.is_some() || self.noted.iter().any(|n| n.object == *object))
                && let Some(o) = st.objects.get(object)
            {
                let m = Moving {
                    old: *object,
                    card: o.card_instance,
                    to: *to,
                    before: if cause.destroyed_by_effect() {
                        crate::copy::snapshot(st, *object)
                    } else {
                        chars(st, *object)
                    },
                };
                // CR 713.8c, 731.3c. Blink or delayed return finds all cards.
                if !self.noting.as_ref().is_some_and(|n| n.count_permanents) {
                    self.moving.extend(o.remaining_parts().map(|part| Moving {
                        card: part.instance,
                        ..m.clone()
                    }));
                }
                self.moving.push(m);
            }
        }
        Frame::Apply(ApplyFrame::new(st, events))
    }

    /// What became of the zone changes this resolution proposed (CR 400.7: a card that
    /// moved is a new object; this resolution can still find it, CR 400.7j).
    pub(super) fn settle(&mut self, st: &GameState) {
        let mut followed = None;
        for m in core::mem::take(&mut self.moving) {
            let Some(now) = st.objects.values().find(|o| o.card_instance == m.card) else {
                continue;
            };
            if now.id == m.old {
                continue; // it didn't move (indestructible, a token that can't, …)
            }
            let findable = !matches!(m.to, Zone::Library | Zone::Hand);
            if let Some(n) = self.noted.iter_mut().find(|n| n.object == m.old) {
                (n.object, n.at, n.findable) = (now.id, m.to, findable);
                followed = Some((m.old, n.clone()));
            } else if let Some((prior, record)) = &followed
                && *prior == m.old
                && record.object != now.id
            {
                self.noted.push(NotedCard {
                    object: now.id,
                    ..record.clone()
                });
            } else if let Some(noting) = &self.noting
                && noting.only_to.is_none_or(|z| z == m.to && z == now.zone)
            {
                // CR 701.17c. A mill replaced by exile is still a mill.
                // Keep the ordinary proposed-zone check for effects that
                // specifically require the destination they named.
                // CR 701.9c. A later draw can move the discarded card
                // again before a remembered-value instruction. Do not
                // fall back to its old characteristics in that case.
                let hidden_discard =
                    now.arrived.discarded && matches!(now.zone, Zone::Library | Zone::Hand);
                let at = if noting.follow_actual || hidden_discard {
                    now.zone
                } else {
                    m.to
                };
                self.noted.push(NotedCard {
                    object: now.id,
                    at,
                    findable: !matches!(at, Zone::Library | Zone::Hand),
                    before: (!hidden_discard).then_some(m.before),
                    was_source: m.old == self.source,
                });
            }
        }
    }

    /// CR 400.7j, 713.8c. Inspect the resulting cards rather than
    /// the types of the old permanents. A token cannot return.
    pub(super) fn take_destroyed_cards(
        &mut self,
        st: &GameState,
        creatures_only: bool,
    ) -> Vec<ObjectId> {
        let cards = self
            .findable_noted(st)
            .into_iter()
            .filter(|&id| {
                let object = st.object(id);
                if object.zone != Zone::Graveyard || object.is_token {
                    return false;
                }
                let c = chars(st, id);
                (if creatures_only {
                    c.is(CardType::Creature)
                } else {
                    c.is_permanent_type()
                }) && can_enter_under(st, id, None, Some(self.controller))
            })
            .collect();
        self.noted.clear();
        cards
    }
}

/// A destination as (zone, position in a library, enters tapped).
pub(super) fn card_dest(to: CardDest) -> (Zone, crate::zones::LibraryPosition, bool) {
    use crate::zones::LibraryPosition;
    match to {
        CardDest::Hand => (Zone::Hand, LibraryPosition::Top, false),
        CardDest::BattlefieldAttacking { .. } | CardDest::AttackDefenderOrWalker => {
            (Zone::Battlefield, LibraryPosition::Top, true)
        }
        CardDest::Battlefield { tapped } | CardDest::BattlefieldWithCounters { tapped, .. } => {
            (Zone::Battlefield, LibraryPosition::Top, tapped)
        }
        CardDest::Graveyard => (Zone::Graveyard, LibraryPosition::Top, false),
        CardDest::Exile => (Zone::Exile, LibraryPosition::Top, false),
        CardDest::LibraryTop => (Zone::Library, LibraryPosition::Top, false),
        CardDest::LibraryBottom => (Zone::Library, LibraryPosition::Bottom, false),
        // Validated to occur only where nothing is moved (a search that leaves its cards).
        CardDest::Stay => unreachable!("cards that stay aren't moved"),
    }
}

/// The engine's zone for a zone an effect takes cards from.
pub(super) fn card_zone(z: CardZone) -> Zone {
    match z {
        CardZone::Library => Zone::Library,
        CardZone::Hand => Zone::Hand,
        CardZone::Graveyard => Zone::Graveyard,
        CardZone::Command => Zone::Command,
        CardZone::Exile => Zone::Exile,
        CardZone::Battlefield => Zone::Battlefield,
    }
}

/// CR 303.4g, 608.2d, 614.17. A choice to put a card onto
/// the battlefield must be possible before entry replacements.
pub(super) fn can_put_onto_battlefield(
    st: &GameState,
    id: ObjectId,
    specified: Option<ObjectId>,
) -> bool {
    can_enter_under(st, id, specified, None)
}

/// CR 303.4f, 608.2d. Determine legal Aura hosts with the controller
/// that the instruction assigns to the incoming permanent.
pub(super) fn can_enter_under(
    st: &GameState,
    id: ObjectId,
    specified: Option<ObjectId>,
    under: Option<PlayerId>,
) -> bool {
    let mut proposal = move_to(id, CardDest::Battlefield { tapped: false });
    if let (Some(player), Proposed::Move { controller, .. }) = (under, &mut proposal) {
        *controller = Some(player);
    }
    !crate::layers::entry_prohibited(st, id)
        && crate::replacement::aura_hosts(st, &proposal).is_none_or(|(_, hosts)| match specified {
            Some(host) => hosts.contains(&Target::Object(host)),
            None => !hosts.is_empty(),
        })
}

/// The proposed move of `object` to a destination.
pub(super) fn move_to(object: ObjectId, to: CardDest) -> Proposed {
    move_with_cause(object, to, MoveCause::Rule)
}

pub(super) fn move_with_cause(object: ObjectId, to: CardDest, cause: MoveCause) -> Proposed {
    let (zone, at, enters_tapped) = card_dest(to);
    let mut mv = Proposed::moving(object, zone, cause);
    if let Proposed::Move {
        position,
        tapped,
        counters,
        ..
    } = &mut mv
    {
        *position = at;
        *tapped = enters_tapped;
        if let CardDest::BattlefieldWithCounters { kind, number, .. } = to {
            counters.push((kind, number));
        }
    }
    mv
}
