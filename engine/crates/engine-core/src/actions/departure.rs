//! Handle objects, effects and attached groups when a player leaves the game.

use super::*;

pub(super) fn phase_in_on_departure(st: &mut GameState, objects: Vec<ObjectId>) -> ActionResult {
    // The tap belongs only to this return, never an earlier
    // phase-in by a different effect. Retain existing taps.
    let taps: Vec<_> = objects
        .iter()
        .copied()
        .filter(|&id| {
            let o = st.object(id);
            !o.tapped && o.phased.and_then(|p| p.until).is_some_and(|u| u.tap)
        })
        .collect();
    // CR 610.4d. A single group can return from different effects.
    let actors: alloc::collections::BTreeMap<_, _> = taps
        .iter()
        .copied()
        .filter_map(|id| {
            st.object(id)
                .phased?
                .until?
                .tap_by
                .map(|player| (id, player))
        })
        .collect();
    phase_in(st, &objects);
    if !taps.is_empty() {
        st.generation += 1;
        tap(st, &taps, crate::events::TapCause::Effect, &|id| {
            actors.get(&id).copied()
        });
    }
    ActionResult::Done
}

/// The permanents attached to any of `hosts` in `list` (an Aura on an Aura included), not
/// already among `seen`: what phases with them (CR 702.26g).
fn attached_closure(st: &GameState, hosts: &[ObjectId], list: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    loop {
        let more: Vec<ObjectId> = list
            .iter()
            .copied()
            .filter(|id| !hosts.contains(id) && !out.contains(id))
            .filter(|id| {
                st.object(*id)
                    .attached_to
                    .is_some_and(|h| hosts.contains(&h) || out.contains(&h))
            })
            .collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// CR 702.26b, 702.26g–h (D-108): `objects` phase out, each with what is attached to it.
pub(super) fn phase_out(
    st: &mut GameState,
    objects: &[ObjectId],
    until: Option<crate::objects::PhaseReturn>,
) {
    let battlefield = st.zones.battlefield.clone();
    // In battlefield order; one that is also attached to another of them phases out
    // indirectly only (702.26h).
    let named: Vec<ObjectId> = battlefield
        .iter()
        .copied()
        .filter(|id| objects.contains(id))
        .collect();
    let indirect = attached_closure(st, &named, &battlefield);
    let direct: Vec<ObjectId> = named
        .iter()
        .copied()
        .filter(|id| !indirect.contains(id))
        .collect();
    if direct.is_empty() {
        return;
    }
    // All of them as they are now, before any moves: who controls each (it phases in during
    // that player's untap step, 702.26a) and what it is — the last known information of a
    // permanent that from now on is treated as though it doesn't exist (CR 702.26b, 608.2h).
    let going: Vec<(ObjectId, PlayerId, crate::layers::Characteristics)> = battlefield
        .iter()
        .copied()
        .filter(|id| direct.contains(id) || indirect.contains(id))
        .map(|id| {
            (
                id,
                crate::layers::controller_of(st, id),
                crate::copy::snapshot(st, id),
            )
        })
        .collect();
    for (id, by, chars) in going {
        // CR 113.7a: what refers to it now sees it as it last was, exactly as for one that
        // leaves the battlefield (one mechanism for both).
        remember_absent(st, id, &chars);
        st.zones.battlefield.retain(|x| *x != id);
        st.zones.phased_out.push(id);
        // CR 702.26f. A duration ends on phasing out the object
        // it tracks, whether that is the source or a recipient.
        end_presence_durations(st, id);
        expire_prepare_copy(st, id);
        let o = st.object_mut(id);
        o.zone = Zone::PhasedOut;
        o.phased = Some(crate::objects::Phased {
            by,
            indirectly: indirect.contains(&id),
            wait: 0,
            until: until.filter(|_| !indirect.contains(&id)),
        });
        // CR 506.4: removed from combat. (A creature attacking a planeswalker that phases out
        // goes on attacking it, which is no longer in combat: it deals no combat damage if
        // unblocked, 506.4c — `AttackInfo::planeswalker_in_combat` sees it gone.)
        if let Some(c) = st.combat.as_mut() {
            c.remove_creature(id);
        }
    }
    st.generation += 1;
    st.layer_cache.invalidate();
    st.emit(Event::PhasedOut {
        objects: direct,
        indirectly: indirect,
    });
}

/// CR 702.26c, 702.26g, 702.26i (D-108): `objects` (phased out directly) phase in, each with
/// what phased out indirectly with it. Each goes back to its place in timestamp order: it
/// didn't enter the battlefield (702.26d), so it keeps its timestamp.
pub(super) fn phase_in(st: &mut GameState, objects: &[ObjectId]) {
    let list = st.zones.phased_out.clone();
    let direct: Vec<ObjectId> = list
        .iter()
        .copied()
        .filter(|id| objects.contains(id))
        .filter(|id| st.object(*id).phased.is_some_and(|p| !p.indirectly))
        .collect();
    if direct.is_empty() {
        return;
    }
    let with: Vec<ObjectId> = attached_closure(st, &direct, &list)
        .into_iter()
        .filter(|id| st.object(*id).phased.is_some_and(|p| p.indirectly))
        .collect();
    for &id in list
        .iter()
        .filter(|id| direct.contains(id) || with.contains(id))
    {
        st.zones.phased_out.retain(|x| *x != id);
        let t = st.object(id).timestamp;
        let at = st
            .zones
            .battlefield
            .iter()
            .position(|x| st.object(*x).timestamp > t)
            .unwrap_or(st.zones.battlefield.len());
        st.zones.battlefield.insert(at, id);
        let o = st.object_mut(id);
        o.zone = Zone::Battlefield;
        o.phased = None;
    }
    // CR 702.26i: an Aura or Equipment that phased out directly phases in attached to what
    // it was attached to if that is still there (on the battlefield, phased in now or
    // phasing in with it), else unattached; the state-based actions see to the rest.
    for &id in &direct {
        if let Some(host) = st.object(id).attached_to
            && st
                .objects
                .get(&host)
                .is_none_or(|h| h.zone != Zone::Battlefield)
        {
            end_attachment(st, id);
            end_bestow(st, id);
        }
    }
    st.generation += 1;
    st.layer_cache.invalidate();
    let mut all = direct;
    all.extend(with);
    for &id in &all {
        if st.prepared.get(&id) == Some(&None) {
            prepare_copy(st, id);
        }
    }
    st.emit(Event::PhasedIn { objects: all });
}

/// CR 800.4a (2026-11-06), in order. "Effects which give that player control of any objects
/// … end": a resolved control effect of theirs stops applying in the layer walk (it gives
/// control to a player in the game only, D-108); a static one went with its source.
pub(super) fn leave_game(st: &mut GameState, p: PlayerId, movement: MoveContext<'_>) {
    reveal_face_down(st, Some(p));
    st.companions.remove(&p);
    // (1) All objects owned by that player leave the game.
    let owned: Vec<ObjectId> = st
        .objects
        .values()
        .filter(|o| o.owner == p)
        .map(|o| o.id)
        .collect();
    crate::triggers::leaving_with_player(st, &owned);
    // CR 608.2h, 800.4a. A trigger controlled by someone else
    // may have a departing permanent as source or subject. Snapshot
    // before any of this player's objects leave.
    let referenced: Vec<_> = owned
        .iter()
        .copied()
        .filter(|&id| {
            st.object(id).zone == Zone::Battlefield
                && (st
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.declared.iter().any(|a| a.attacker == id))
                    || remembered_token(st, id)
                    || st.stack.iter().any(|s| {
                        s.subject == Some(id)
                            || (s.facts.departed_dealer_controllers.is_some()
                                && s.remembered.contains(&id))
                            || matches!(s.kind,StackKind::Ability {source,..} if source==id)
                            || s.token_group.iter().any(|t| t.object == id)
                    })
                    || st.pending_triggers.iter().any(|s| {
                        s.subject == Some(id)
                            || (s.facts.departed_dealer_controllers.is_some()
                                && s.remembered.contains(&id))
                            || s.source == id
                            || s.token_group.iter().any(|t| t.object == id)
                    }))
        })
        .map(|id| (id, crate::copy::snapshot(st, id)))
        .collect();
    for &id in &owned {
        remember_departing_attack(st, id);
        if st.object(id).zone == Zone::PhasedOut {
            if remembered_token(st, id) {
                let o = st.object(id);
                let mana_value = crate::copy::base(st, id, o.face, o.last_controller).mana_value();
                execute(
                    st,
                    GameAction::RecordDepartedTokenMana {
                        object: id,
                        mana_value,
                    },
                );
            }
            remember_dealer(st, id, st.object(id).last_controller);
        }
    }
    for (id, chars) in referenced {
        remember_as_it_was(st, id, &chars);
    }
    // CR 603.6c. Phased-in permanents leaving with their owner
    // also left the battlefield. Determine control before any detach.
    let controllers: Vec<_> = owned
        .iter()
        .copied()
        .filter(|&id| st.object(id).zone == Zone::Battlefield)
        .map(|id| {
            let c = crate::layers::chars(st, id);
            (c.controller, c.is(card_model::CardType::Land))
        })
        .collect();
    for (controller, land) in controllers {
        st.player_mut(controller).permanent_left_this_turn = true;
        st.void_this_turn |= !land;
    }
    // CR 726.4, 800.4j. All simultaneous losses have already been marked.
    // APNAP starts with the active player, or their successor if gone.
    st.player_mut(p).undercity = None;
    if st.initiative == Some(p) {
        if let Some(player) = st.apnap_order().into_iter().find(|&q| q != p) {
            execute(st, GameAction::TakeInitiative { player });
        } else {
            st.initiative = None;
        }
    }
    if st.monarch == Some(p) {
        if let Some(player) = st.apnap_order().into_iter().find(|&q| q != p) {
            execute(st, GameAction::BecomeMonarch { player });
        } else {
            st.monarch = None;
        }
    }
    for id in owned {
        // The copy may already have ceased as its source left.
        if !st.objects.contains_key(&id) {
            continue;
        }
        detach(st, id);
        st.emit(Event::ObjectLeftGame { object: id });
    }
    // CR 702.26n: "game rules may cause a phased-out permanent … to be exiled once a player
    // leaves the game (800.4a)": one they control by default (put onto the battlefield under
    // their control: Bribery's example in 800.4a) is still theirs, and is exiled with the rest
    // below — as the permanent on the battlefield it is (it doesn't phase in). One that phased
    // out under their control by a control effect, which has just ended, isn't; it "phases in
    // during the next untap step after that player's next turn would have begun": the next
    // player's next untap step, or the one after if this is the player's own turn.
    let successor = st.next_in_turn_order(p);
    let own_turn = st.turn.active == p;
    for &id in &st.zones.phased_out.clone() {
        let o = st.object_mut(id);
        let Some(ph) = o.phased.as_mut() else {
            continue;
        };
        if o.controller == p && !ph.indirectly {
            o.zone = Zone::Battlefield;
            o.phased = None;
            st.zones.phased_out.retain(|x| *x != id);
            st.zones.battlefield.push(id);
        } else if ph.by == p {
            ph.by = successor;
            ph.wait = u8::from(own_turn);
        }
    }
    // CR 800.4a. Their control effects end before objects they
    // still control are removed. The spell keeps its latest targets.
    let mut restored = Vec::new();
    for spell in &mut st.stack {
        spell
            .previous_controllers
            .retain(|&q| q != p && !st.players[q.index()].has_lost);
        if spell.controller == p
            && let Some(previous) = spell.previous_controllers.pop()
        {
            spell.controller = previous;
            restored.push((spell.id, previous));
        }
    }
    for (object, controller) in restored {
        record_spell_controller(st, object, controller);
    }
    // (2) Objects on the stack they control that aren't represented by cards cease to exist.
    let abilities: Vec<ObjectId> = st
        .stack
        .iter()
        .filter(|s| s.controller == p && s.is_ability())
        .map(|s| s.id)
        .collect();
    for ability in abilities {
        st.stack.retain(|s| s.id != ability);
        st.emit(Event::AbilityRemoved {
            ability,
            reason: crate::events::StackExit::ControllerLeft,
        });
    }
    // Their delayed triggered abilities (they control them, CR 603.7d–e) are on no object
    // and would never trigger again: gone with them (D-106).
    let delayed: Vec<u32> = st
        .delayed
        .iter()
        .filter(|d| d.controller == p)
        .map(|d| d.id)
        .collect();
    st.delayed.retain(|d| d.controller != p);
    for id in delayed {
        st.emit(Event::DelayedEnded { id });
    }
    // Control effects from objects that just left have ended (layer 2 is recomputed).
    st.generation += 1;
    // (3) Objects still controlled by that player are exiled.
    let controlled: Vec<ObjectId> = st
        .objects
        .values()
        .filter(|o| matches!(o.zone, Zone::Battlefield | Zone::Stack))
        .map(|o| o.id)
        .filter(|&id| crate::layers::controller_of(st, id) == p)
        .collect();
    for id in controlled {
        perform_move(
            st,
            id,
            (Zone::Exile, LibraryPosition::Top),
            None,
            0,
            movement,
            None,
        );
    }
    // The layered view was worked out (by `controller_of`) before those moves, at this
    // generation: it is stale now. (Found by the D-069 soak: a reanimated permanent of
    // another player's, exiled as its controller left, was still in the view.) Dropping
    // the derived cache leaves the serialized state — and its hash — as it was.
    st.layer_cache.invalidate();
    // Their mana pool and life no longer matter; priority is handled by the priority frame.
    st.player_mut(p).mana_pool = Default::default();
    st.player_mut(p).restricted_mana.clear();
    st.player_mut(p).rider_mana.clear();
    st.player_mut(p).origin_mana.clear();
    super::control::leave_combat_control(st, p);
    st.turn.next_control.retain(|plan| plan.player != p);
    if st.turn.controller == Some(p) || p == st.turn.active {
        st.turn.controller = None;
    }
    st.emit(Event::PlayerLeftGame { player: p });
}
