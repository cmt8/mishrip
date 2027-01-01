//! Record player designations, commanders, emblems and dungeon progress.

use super::*;

pub(super) fn set_aside_commanders(st: &mut GameState, ids: Vec<ObjectId>) -> ActionResult {
    // CR 103.2c, 103.3. The starting decks have not yet
    // become libraries. There is no in-game zone change.
    for id in ids {
        let o = st.object(id);
        let (owner, instance, card) = (o.owner, o.card_instance, o.card);
        st.commanders.push((owner, instance));
        st.commander_cards.insert(instance, card);
        st.zones.libraries[owner.index()].retain(|&c| c != id);
        st.object_mut(id).zone = Zone::Command;
        st.zones.command.push(id);
        st.emit(Event::CommanderSetAside {
            player: owner,
            card,
            object: id,
        });
    }
    ActionResult::Done
}

pub(super) fn take_companion(st: &mut GameState, player: PlayerId) -> ActionResult {
    let card = st.companions.remove(&player).expect("revealed companion");
    st.player_mut(player).outside_companion = None;
    let id = crate::engine::allocate_card(st, player, card, Zone::Hand);
    st.zones.hands[player.index()].push(id);
    st.emit(Event::CompanionToHand {
        player,
        card,
        object: id,
    });
    ActionResult::Moved(id)
}

pub(super) fn tempt(
    st: &mut GameState,
    player: PlayerId,
    bearer: Option<ObjectId>,
) -> ActionResult {
    let ring = st
        .player_mut(player)
        .ring
        .as_mut()
        .expect("emblem precedes choice");
    // CR 701.54a. A failed choice cannot remove a designation
    // from a phased-out permanent or a former creature.
    if bearer.is_some() {
        ring.bearer = bearer;
    }
    ring.times = ring.times.saturating_add(1);
    let (id, times) = (ring.emblem, ring.times);
    if (2..=4).contains(&times) {
        st.object_mut(id)
            .emblem
            .as_mut()
            .expect("ring emblem")
            .push(times as u16 - 1);
    }
    st.emit(Event::Tempted {
        player,
        bearer,
        times,
    });
    crate::triggers::detect_tempted(st, player, bearer);
    ActionResult::Done
}

pub(super) fn create_emblem(
    st: &mut GameState,
    card: CardDefId,
    abilities: Vec<u16>,
    owner: PlayerId,
) -> ActionResult {
    // CR 114.2: put into the command zone, owned and controlled by that player.
    let id = command_object(st, card, owner, Some(abilities.clone()));
    if card == card_model::CardDefId::RING {
        st.player_mut(owner).ring = Some(crate::state::RingState {
            emblem: id,
            times: 0,
            bearer: None,
        });
    }
    st.emit(Event::EmblemCreated {
        object: id,
        player: owner,
        card,
        abilities,
    });
    ActionResult::Moved(id)
}

pub(super) fn note_investigation(st: &mut GameState, player: PlayerId) -> ActionResult {
    let first_this_turn = !st.player(player).investigated_this_turn;
    st.player_mut(player).investigated_this_turn = true;
    st.emit(Event::Investigated {
        player,
        first_this_turn,
    });
    ActionResult::Done
}

pub(super) fn complete_dungeon(st: &mut GameState, player: PlayerId) -> ActionResult {
    if let Some(visit) = st.player_mut(player).undercity.take() {
        st.zones.command.retain(|&id| id != visit.object);
        st.objects.remove(&visit.object);
        st.player_mut(player).completed_dungeons =
            st.player(player).completed_dungeons.saturating_add(1);
        if visit.room.dungeon() == card_model::Dungeon::Tomb {
            st.player_mut(player).completed_tomb = true;
        }
        st.emit(Event::CompletedDungeon {
            player,
            object: visit.object,
        });
        crate::triggers::detect_dungeon_completed(st, player);
    }
    ActionResult::Done
}

pub(super) fn enter_dungeon_room(
    st: &mut GameState,
    player: PlayerId,
    room: card_model::DungeonRoom,
) -> ActionResult {
    if !st.in_game(player) {
        return ActionResult::Done;
    }
    if st
        .player(player)
        .undercity
        .is_some_and(|d| d.room.final_room())
    {
        // CR 701.49c. No need to wait for the old trigger here.
        execute(st, GameAction::CompleteDungeon { player });
    }
    let object = if let Some(visit) = st.player(player).undercity {
        debug_assert!(visit.room.exits().contains(&room));
        visit.object
    } else {
        debug_assert_eq!(room, room.dungeon().entrance());
        command_object(st, room.dungeon().card(), player, None)
    };
    st.player_mut(player).undercity = Some(crate::state::DungeonVisit { object, room });
    st.emit(if room.dungeon() == card_model::Dungeon::Undercity {
        Event::EnteredUndercityRoom {
            player,
            object,
            room,
        }
    } else {
        Event::EnteredDungeonRoom {
            player,
            object,
            room,
        }
    });
    crate::triggers::queue_card_trigger(st, object, room.ability());
    ActionResult::Done
}

pub(super) fn become_monarch(st: &mut GameState, player: PlayerId) -> ActionResult {
    // CR 603.2e. Reaffirming the current designation does not trigger.
    if st.in_game(player) && st.monarch != Some(player) {
        st.monarch = Some(player);
        // CR 610.3b. The specified event can precede resolution.
        for trigger in &mut st.pending_triggers {
            trigger.facts.note_monarch(player);
        }
        for item in &mut st.stack {
            if matches!(
                item.kind,
                StackKind::Ability {
                    triggered: true,
                    ..
                }
            ) {
                item.facts.note_monarch(player);
            }
        }
        st.emit(Event::BecameMonarch { player });
    }
    ActionResult::Done
}

/// CR 114.2, 309.2. Both emblems and dungeons go straight to the command zone.
fn command_object(
    st: &mut GameState,
    card: card_model::CardDefId,
    owner: PlayerId,
    emblem: Option<Vec<u16>>,
) -> ObjectId {
    let id = st.alloc_object_id();
    let timestamp = st.alloc_timestamp();
    let card_instance = crate::ids::CardInstanceId(st.next_card_instance);
    st.next_card_instance += 1;
    st.objects.insert(
        id,
        GameObject {
            id,
            card_instance,
            meld: None,
            merged: Vec::new(),
            copy_history: None,
            card,
            owner,
            controller: owner,
            zone: Zone::Command,
            timestamp,
            tapped: false,
            damage_marked: 0,
            tapped_this_turn: false,
            targeted_by_this_turn: Vec::new(),
            damage_history: None,
            summoning_sick: false,
            new_since_upkeep: false,
            face_down: None,
            class_level: None,
            doors: Default::default(),
            solved: false,
            monstrosity: None,
            renowned: false,
            name_stickers: Vec::new(),
            suspected: false,
            saddled: false,
            mounts_saddled: Vec::new(),
            vehicles_crewed: Vec::new(),
            next_adapt: false,
            counters: Default::default(),
            is_token: false,
            deathtouch_damage: false,
            counter_stamps: Default::default(),
            phased: None,
            world_since: None,
            attached_to: None,
            attached_player: None,
            exiled_until: None,
            last_controller: owner,
            protector: None,
            face: 0,
            transforms: 0,
            adventure: None,
            special_exile: None,
            exile_viewers: alloc::vec::Vec::new(),
            cast_with: None,
            kicked_with: None,
            spent_to_cast: Default::default(),
            noted_mana: Vec::new(),
            linked_choices: Vec::new(),
            offspring_with: None,
            chosen: Vec::new(),
            copy: None,
            text_change: None,
            token_pt: None,
            spell_copy: false,
            goaded: Vec::new(),
            arrived: Arrived {
                turn: st.turn.turn_number,
                drawn: false,
                discarded: false,
                milled: false,
                from: None,
                cast: None,
            },
            emblem,
        },
    );
    st.zones.command.push(id);
    id
}
