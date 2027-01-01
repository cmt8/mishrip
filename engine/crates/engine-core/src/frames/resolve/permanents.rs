//! CR 608.2c, 610.4. Actions that change permanent status, attachments,
//! phasing and the face that enters the battlefield.

use super::*;

impl ResolveFrame {
    /// CR 701.27, 702.145. Examine the current faces after any
    /// preceding day or night change, before transforming any of them.
    pub(super) fn transform_options(&self, st: &GameState, what: &Selector) -> Vec<ObjectId> {
        self.matching(st, what)
            .into_iter()
            .filter(|&id| can_transform(st, id) && !self.transformed_since(st, id))
            .collect()
    }

    /// CR 610.4. An already departed source prevents phasing.
    /// A phased-out source has not changed zones (CR 702.26d).
    pub(super) fn phase_until(&self, st: &mut GameState, objects: Vec<ObjectId>, tap: bool) -> u32 {
        if objects.is_empty()
            || !st
                .objects
                .get(&self.source)
                .is_some_and(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut))
        {
            return 0;
        }
        let count = objects.len() as u32;
        let until = crate::objects::PhaseReturn {
            source: self.source,
            tap,
            // CR 610.4. Preserve the old state representation in games
            // where the identity of the player tapping cannot matter.
            tap_by: (tap && st.needs_tap_actor()).then_some(self.controller),
        };
        execute(st, GameAction::PhaseOutUntil { objects, until });
        count
    }

    pub(super) fn tap_set(&mut self, st: &mut GameState, objects: Vec<ObjectId>) {
        self.note_permanents(&objects);
        Self::tap_together(st, objects, Some(self.controller));
    }

    pub(super) fn tap_together(
        st: &mut GameState,
        mut objects: Vec<ObjectId>,
        by: Option<PlayerId>,
    ) {
        // CR 115.3, 701.26a. An object in two slots changes only once.
        let mut seen = alloc::collections::BTreeSet::new();
        objects.retain(|&id| !st.object(id).tapped && seen.insert(id));
        if !objects.is_empty() {
            execute(
                st,
                match by {
                    Some(player) => GameAction::TapByEffect { player, objects },
                    None => GameAction::TapTogether {
                        objects,
                        cause: crate::events::TapCause::Effect,
                    },
                },
            );
        }
    }

    pub(super) fn untap_set(st: &mut GameState, objects: Vec<ObjectId>) {
        if objects.is_empty() {
            return;
        }
        execute(
            st,
            GameAction::UntapTogether {
                objects,
                cause: crate::events::TapCause::Effect,
            },
        );
    }

    /// CR 701.3 (D-114): attach each of `what` to the object `to` stands for (as the
    /// instruction is reached: `Work::Attach`). Nothing to attach, or nothing on the
    /// battlefield to attach it to: nothing happens.
    pub(super) fn push_attach(
        &mut self,
        st: &GameState,
        k: usize,
        what: Vec<ObjectId>,
        to: ObjRef,
    ) {
        let hosts: Vec<ObjectId> = self
            .objs(st, k, to)
            .into_iter()
            .filter(|id| {
                st.objects
                    .get(id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            })
            .collect();
        if !what.is_empty() && !hosts.is_empty() {
            self.work.push(Work::Attach {
                what,
                hosts,
                chooser: None,
            });
        }
    }
}

/// CR 701.27d–e, 712.7: only a permanent represented by a double-faced card can transform,
/// and not into an instant or sorcery face.
pub(super) fn can_transform(st: &GameState, object: ObjectId) -> bool {
    // CR 702.145b,e. Only the bound ability itself may transform it.
    let c = crate::layers::chars(st, object);
    !c.has(card_model::Keyword::Daybound)
        && !c.has(card_model::Keyword::Nightbound)
        && transformable(st, object)
}

/// CR 712.11a–b: the face a card enters the battlefield with when it is put there
/// "transformed": its back face if it is a double-faced card (not a copy of a single face)
/// whose back face is a permanent's; otherwise it can't be and stays where it is.
pub(super) fn back_face_to_enter(st: &GameState, object: ObjectId) -> Option<u8> {
    let o = st.object(object);
    let card = st.catalog.get(o.card);
    if !card.layout.double_faced() || card.faces.is_empty() {
        return None;
    }
    if o.is_token && o.copy.as_ref().is_some_and(|v| !v.faces) {
        return None;
    }
    let back = st.catalog.get(st.catalog.face(o.card, 1));
    (!back.has_type(card_model::CardType::Instant) && !back.has_type(card_model::CardType::Sorcery))
        .then_some(1)
}

impl ResolveFrame {
    pub(super) fn eval_redirect_combat(&mut self, st: &mut GameState) -> Vec<Proposed> {
        if st.turn.at_boundary(card_model::PhaseBoundary::Combat) {
            // CR 508.4. Include creatures put onto the battlefield
            // attacking. Do not include creatures already removed.
            let attackers: Vec<_> = st
                .combat
                .iter()
                .flat_map(|combat| combat.attackers.iter().map(|attack| attack.attacker))
                .collect();
            for &object in &attackers {
                execute(st, GameAction::RemoveFromCombat { object });
            }
            Self::untap_set(st, attackers.clone());
            execute(
                st,
                GameAction::GrantExtraPhases {
                    after: card_model::PhaseBoundary::Combat,
                    phase: card_model::AddedPhase::Combat,
                    count: 1,
                    followed_by_main: false,
                    delayed: None,
                    redirected: (!attackers.is_empty()).then_some(crate::turn::RedirectedAttack {
                        source: self.source,
                        controller: self.controller,
                        attackers,
                    }),
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_exile_except_convoker_types(
        &mut self,
        st: &mut GameState,
        also: Vec<CardType>,
    ) -> Vec<Proposed> {
        // CR 608.2h. A single pass in battlefield order
        // includes each permanent once, before any moves.
        let convokers = self.convokers(st);
        let moves = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let c = chars(st, id);
                also.iter().any(|&kind| c.is(kind))
                    || c.is(CardType::Creature)
                        && !convokers
                            .iter()
                            .any(|paid| c.shares_creature_type(&paid.last))
            })
            .map(|id| move_to(id, CardDest::Exile))
            .collect();
        self.queue_moves(moves);
        Vec::new()
    }

    pub(super) fn eval_turn_face_up(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
        reveal_creature: bool,
    ) -> Vec<Proposed> {
        if let Some(object) = self.obj(st, k, what)
            && st.object(object).zone == Zone::Battlefield
            && st.object(object).face_down.is_some()
        {
            if reveal_creature {
                // CR 701.20a. Reveal the physical card first.
                // Only a creature card permits the decision.
                st.emit(Event::Revealed {
                    player: self.controller,
                    cards: vec![object],
                });
                if st
                    .catalog
                    .get(st.object(object).card)
                    .has_type(CardType::Creature)
                    && crate::layers::can_turn_face_up(st, object)
                {
                    self.work.push(Work::May {
                        k,
                        effect: Box::new(Effect::TurnFaceUp {
                            what,
                            reveal_creature: false,
                        }),
                    });
                }
            } else {
                self.work.push(Work::TurnUp(object));
            }
        }
        Vec::new()
    }

    pub(super) fn eval_tap_targets_by_control(
        &mut self,
        st: &mut GameState,
        k: usize,
        untap_yours: bool,
    ) -> Vec<Proposed> {
        // CR 115.3. One artifact creature may occupy two
        // slots, but untapping it is one attempt.
        let mut seen = alloc::collections::BTreeSet::new();
        let objects: Vec<_> = (0..self.targets[k].len())
            .filter_map(|i| {
                let slot = self.target_gaps.slot(k, i);
                let Target::Object(id) = self.target_at(st, k, slot)? else {
                    return None;
                };
                (seen.insert(id)
                    && (crate::layers::controller_of(st, id) == self.controller) == untap_yours)
                    .then_some(id)
            })
            .collect();
        if untap_yours {
            Self::untap_set(st, objects);
        } else {
            Self::tap_together(st, objects, Some(self.controller));
        }
        Vec::new()
    }

    pub(super) fn eval_ninjutsu(&mut self, st: &mut GameState) -> Vec<Proposed> {
        // CR 702.49, 400.7. No second search by card name if
        // the source left and later came back, even for a copy.
        let Some(defender) = self
            .object
            .and_then(|id| st.stack_object(id))
            .and_then(|so| so.ninjutsu?.defender)
        else {
            return Vec::new();
        };
        if !st
            .objects
            .get(&self.source)
            .is_some_and(|o| matches!(o.zone, Zone::Hand | Zone::Command))
        {
            return Vec::new();
        }
        let mut ev = Proposed::moving(
            self.source,
            Zone::Battlefield,
            MoveCause::Ninjutsu(defender),
        );
        if let Proposed::Move {
            tapped, controller, ..
        } = &mut ev
        {
            *tapped = true;
            *controller = Some(self.controller);
        }
        vec![ev]
    }
}
