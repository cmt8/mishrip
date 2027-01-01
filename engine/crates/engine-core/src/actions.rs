//! Commit game actions through one exhaustive dispatch (spec §8.1).
//!
//! Frames propose replaceable events to the apply pipeline. The chosen
//! results reach [`execute`] or its batch entry point here. A helper
//! performs its part of an action after layer-cache invalidation, without
//! repeating dispatch or choosing an order for simultaneous events.

mod attachments;
mod combat;
mod continuous;
mod control;
mod copies;
mod counters;
mod damage;
mod departure;
mod entry;
mod history;
mod library;
mod mana;
mod objects;
mod players;
mod restart;
mod spells;
mod stack;
mod turns;
mod types;
mod zones;

use crate::effects::{ContinuousInstance, Expiry, Shield};
use crate::events::{DamageTarget, Event, LossReason};
use crate::ids::{ObjectId, PlayerId, Timestamp};
use crate::layers::Characteristics;
use crate::mana::{ManaRequirement, ManaType};
use crate::objects::{Arrived, GameObject};
use crate::stack::{StackKind, StackObject, Target};
use crate::state::GameState;
use crate::zones::{LibraryPosition, Zone};
use alloc::boxed::Box;
use alloc::vec::Vec;
use attachments::{
    attach_group, end_attachment, end_bestow, forget_attachment, perform_unattachment,
};
use card_model::{AbilityDef, AbilityId, CardDefId, ContinuousEffect, CounterKind};
pub(crate) use combat::sample_combat_source;
use combat::{enter_blocking, perform_blocks};
use continuous::{
    Duration, WHILE_SOURCE_CONTROLLED, begin_continuous, end_counter_durations,
    end_presence_durations, install_continuous,
};
use control::{gain_spell_control, record_spell_controller};
use copies::{copy_in_exile, copy_stack_object, expire_prepare_copy, prepare_copy, transform};
use damage::{change_life, life_amount, remember_dealer};
pub(crate) use damage::{permanent_excess, permanent_hit};
use departure::{leave_game, phase_in, phase_out};
pub(crate) use entry::reveal_face_down;
use entry::{
    apply_entering_effect, note_entry, reveal_components, separate_component, update_world,
};
use history::{remember_absent, remember_subject, remembered_token};
pub(crate) use history::{remember_as_it_was, remember_departing_attack, remember_graveyard_types};
use objects::{tap, untap};
use stack::forget_left_stack;
pub use types::{ActionResult, GameAction, PermanentHit};
use zones::{
    detach, insert_at_destination, perform_move, record_graveyard_arrival, update_move_links,
};
pub use zones::{move_object, move_object_face};

/// `n` of `pool` (all of them, if fewer), picked at random one after another without
/// putting back (D-117), each through [`GameAction::Random`]; in the order picked.
pub fn pick_at_random(st: &mut GameState, mut pool: Vec<ObjectId>, n: usize) -> Vec<ObjectId> {
    let mut out = Vec::new();
    while out.len() < n && !pool.is_empty() {
        let ActionResult::Random(i) = execute(
            st,
            GameAction::Random {
                below: pool.len() as u32,
            },
        ) else {
            unreachable!("Random answers with a number")
        };
        out.push(pool.remove(i as usize));
    }
    out
}

/// Track actions even before a watcher enters the battlefield.
pub(crate) fn bend(st: &mut GameState, player: PlayerId, kind: crate::turn::Bend) {
    if st.needs_bend_history() {
        execute(st, GameAction::Bend { player, kind });
    }
}

pub fn execute(st: &mut GameState, action: GameAction) -> ActionResult {
    execute_in_batch(st, action, MoveContext::default(), None, false)
}

/// Choices and observations specific to this object in a simultaneous move.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MoveContext<'a> {
    /// CR 701.6a, 400.7d. The stack object did not resolve.
    pub countered: bool,
    pub before: Option<&'a crate::triggers::Lki>,
    pub sticker_recipients:
        Option<&'a alloc::collections::BTreeMap<ObjectId, crate::CardInstanceId>>,
}

/// CR 603.10a, 608.2i. For simultaneous departures, take the
/// controller and characteristics from before any of them moved.
pub(crate) fn execute_move(
    st: &mut GameState,
    action: GameAction,
    movement: MoveContext<'_>,
) -> ActionResult {
    execute_in_batch(st, action, movement, None, false)
}

/// CR 120.4, 510.2. Queue history until the other simultaneous
/// damage has been processed, before triggers are checked.
pub(crate) fn execute_in_batch(
    st: &mut GameState,
    action: GameAction,
    movement: MoveContext<'_>,
    hits: Option<&mut Vec<(ObjectId, DamageTarget, u32, bool)>>,
    separate_life_loss: bool,
) -> ActionResult {
    st.generation += 1;
    match action {
        GameAction::KeepAttachments {
            source,
            attachments,
        } => {
            if let Some(ids) = attachments {
                st.protected_attachments.insert(source, ids);
            } else {
                st.protected_attachments.remove(&source);
            }
            ActionResult::Done
        }
        GameAction::HandVisibility {
            player,
            cards,
            shown,
        } => {
            st.emit(if shown {
                Event::Revealed { player, cards }
            } else {
                Event::NoLongerRevealed { cards }
            });
            ActionResult::Done
        }
        GameAction::PlaceNameSticker {
            player,
            object,
            id,
            after,
        } => {
            crate::stickers::place(st, player, object, id, after);
            ActionResult::Done
        }
        GameAction::RevealStickerSheets { player } => {
            crate::stickers::reveal(st, player);
            ActionResult::Done
        }
        GameAction::RevealCompanion { player, card } => {
            st.companions.insert(player, card);
            st.emit(Event::CompanionRevealed { player, card });
            ActionResult::Done
        }
        GameAction::Restart { starting, exempt } => restart::restart(st, starting, &exempt),
        GameAction::SetAsideCommanders(ids) => players::set_aside_commanders(st, ids),
        GameAction::Encode {
            card,
            bearer,
            trigger,
        } => objects::encode(st, card, bearer, trigger),
        GameAction::TakeCompanion { player } => players::take_companion(st, player),
        GameAction::MoveZone {
            object,
            to,
            position,
            controller,
            tapped,
            counters,
            face,
            copy,
            entering,
            meld,
        } => zones::move_zone(
            st,
            movement,
            zones::ZoneMove {
                object,
                to,
                position,
                controller,
                tapped,
                counters,
                face,
                copy,
                entering,
                meld,
            },
        ),
        GameAction::ChooseLinked {
            source,
            player,
            choice,
        } => objects::choose_linked(st, source, player, choice),
        GameAction::ChangeTypeWord {
            player,
            object,
            word,
        } => copies::change_type_word(st, player, object, word),
        GameAction::ChangeText { object, text } => copies::change_text(st, object, text),
        GameAction::WorldEnteredTogether { object, since } => {
            st.object_mut(object).world_since = Some(since);
            ActionResult::Done
        }
        GameAction::Mutate {
            object,
            spell,
            above,
        } => entry::mutate(st, object, spell, above),
        GameAction::RegisterEntryCopy {
            object,
            prior,
            until_turned_down,
        } => copies::register_entry_copy(st, object, prior, until_turned_down),
        GameAction::CopyWhileTurningUp { object, values } => {
            copies::copy_while_turning_up(st, object, values)
        }
        GameAction::CopyUntilCleanup { object, prior } => {
            st.temporary_copies.entry(object).or_insert(prior);
            ActionResult::Done
        }
        GameAction::LinkDeathCopy {
            card,
            token,
            ability,
        } => objects::link_death_copy(st, card, token, ability),
        GameAction::LinkCreatedToken {
            object,
            source,
            ability,
        } => {
            let o = st.object_mut(object);
            debug_assert!(o.is_token && o.zone == Zone::Battlefield);
            o.copy_history.get_or_insert_default().created_with = Some((source, ability));
            ActionResult::Done
        }
        GameAction::BecomeCopy {
            object,
            origin,
            values,
            until_end_of_turn,
        } => copies::become_copy(
            st,
            object,
            origin,
            values,
            crate::copy::CopyEnd::Ordinary { until_end_of_turn },
        ),
        GameAction::BecomeCopyUntilTurn {
            object,
            origin,
            values,
            controller,
        } => copies::become_copy(
            st,
            object,
            origin,
            values,
            crate::copy::CopyEnd::NextTurn(controller),
        ),
        GameAction::CreateToken {
            creator,
            token_pt,
            entering,
            token,
            controller,
            tapped,
            counters,
            copy,
        } => entry::create_token(
            st,
            entry::TokenCreation {
                creator,
                token_pt,
                entering,
                token,
                controller,
                tapped,
                counters,
                copy,
            },
        ),
        GameAction::FaceDown { object, how } => copies::face_down(st, object, how),
        GameAction::ShowPayment { object, card } => spells::show_payment(st, object, card),
        GameAction::Splice { object, cards } => spells::splice(st, object, cards),
        GameAction::GrantSearchCard { object, player } => {
            let o = st.object_mut(object);
            debug_assert_eq!(o.zone, Zone::Exile);
            o.special_exile = Some(crate::objects::SpecialExile::SearchGrant { player });
            ActionResult::Done
        }
        GameAction::GrantPrivatePlay {
            object,
            player,
            permission,
        } => {
            let o = st.object_mut(object);
            debug_assert_eq!(o.zone, Zone::Exile);
            debug_assert_eq!(o.face_down, Some(card_model::FaceDown::Exiled));
            o.special_exile =
                Some(crate::objects::SpecialExile::PrivatePlay { player, permission });
            execute(st, GameAction::LookInExile { object, player })
        }
        GameAction::LookInExile { object, player } => {
            let o = st.object_mut(object);
            debug_assert_eq!(o.zone, Zone::Exile);
            if !o.exile_viewers.contains(&player) {
                o.exile_viewers.push(player);
            }
            ActionResult::Done
        }
        GameAction::RevealInExile { object } => copies::reveal_in_exile(st, object),
        GameAction::CancelManifest { object } => {
            if st.still_there(object) && st.object_mut(object).face_down.take().is_some() {
                st.emit(Event::ManifestPrevented { object });
            }
            ActionResult::Done
        }
        GameAction::TurnFaceUp { object } => copies::turn_face_up(st, object),
        GameAction::SetNextAdapt { object, active } => objects::set_next_adapt(st, object, active),
        GameAction::NoteCrew {
            ability,
            vehicle,
            crew,
        } => combat::note_crew(st, ability, vehicle, crew),
        GameAction::NoteSaddlers { mount, riders } => combat::note_saddlers(st, mount, riders),
        GameAction::Saddle { object } => combat::saddle(st, object),
        GameAction::Bend { player, kind } => {
            st.turn.bending.entry(player).or_default().insert(kind);
            crate::triggers::detect_bend(st, player);
            ActionResult::Done
        }
        GameAction::BecomeRenowned { object } => {
            if st.zones.battlefield.contains(&object) && !st.object(object).renowned {
                st.object_mut(object).renowned = true;
                st.emit(Event::BecameRenowned { object });
                crate::triggers::detect_renowned(st, object);
            }
            ActionResult::Done
        }
        GameAction::BecomeMonstrous { object, amount } => {
            objects::become_monstrous(st, object, amount)
        }
        GameAction::SolveCase { object } => objects::solve_case(st, object),
        GameAction::SetClassLevel { object, level } => objects::set_class_level(st, object, level),
        GameAction::PutCounters { object, kind, n } => counters::put_counters(st, object, kind, n),
        GameAction::PutPlayerCounters { player, kind, n } => {
            if n > 0 {
                let have = st.player_mut(player).counters.entry(kind).or_default();
                *have = have.saturating_add(n);
                st.emit(Event::PlayerCountersPut { player, kind, n });
            }
            ActionResult::Done
        }
        GameAction::RemovePlayerCounters { player, kind, n } => {
            counters::remove_player_counters(st, player, kind, n)
        }
        GameAction::PayAllCounters {
            source,
            kind,
            ability,
        } => {
            let before = st.object(source).counters_of(kind);
            if before > 0 {
                counters::remove_counters(st, source, kind, before);
                let paid = before.saturating_sub(st.object(source).counters_of(kind));
                // CR 707.10. This activation only uses facts.amount
                // for its payment (D-2801).
                if let Some(so) = st.stack.iter_mut().find(|s| s.id == ability) {
                    so.facts.amount = paid;
                }
            }
            ActionResult::Done
        }
        GameAction::RemoveCounters { object, kind, n } => {
            counters::remove_counters(st, object, kind, n)
        }
        GameAction::CeaseToExist { object } => {
            detach(st, object);
            st.emit(Event::CeasedToExist { object });
            ActionResult::Done
        }
        GameAction::AddContinuous {
            source,
            controller,
            affected,
            effects,
            until_end_of_turn,
            card,
        } => begin_continuous(
            st,
            source,
            controller,
            affected,
            effects,
            if until_end_of_turn {
                Duration::Turn
            } else {
                Duration::Game
            },
            card,
        ),
        GameAction::GrantSpell {
            spell,
            source,
            controller,
            effects,
            until_end_of_turn,
            card,
        } => begin_continuous(
            st,
            source,
            controller,
            alloc::vec![spell],
            effects,
            Duration::Spell { until_end_of_turn },
            card,
        ),
        GameAction::GiveControl { grants } => control::give_control(st, grants),
        GameAction::ExchangeControl {
            source,
            card,
            grants,
        } => control::exchange_control(st, source, card, grants),
        GameAction::ControlGroups {
            source,
            card,
            groups,
            haste,
            until_end_of_turn,
        } => control::control_groups(st, source, card, groups, haste, until_end_of_turn),
        GameAction::MarkAirbent { object } => {
            let o = st.object_mut(object);
            if o.zone == Zone::Exile && !o.is_token && !o.spell_copy && o.face_down.is_none() {
                o.special_exile = Some(crate::objects::SpecialExile::Airbent);
            }
            ActionResult::Done
        }
        GameAction::LinkExile {
            object,
            source,
            ability,
            viewer,
        } => objects::link_exile(st, object, source, ability, viewer),
        GameAction::LockDoor {
            player,
            object,
            door,
        } => objects::lock_door(st, player, object, door),
        GameAction::UnlockDoor {
            player,
            object,
            door,
        } => objects::unlock_door(st, player, object, door),
        GameAction::MarkPlotted { object } => objects::mark_plotted(st, object),
        GameAction::FollowMadness { old, new } => objects::follow_madness(st, old, new),
        GameAction::ManaHaste {
            spell,
            source,
            ability,
        } => continuous::mana_haste(st, spell, source, ability),
        GameAction::SuspendHaste { spell } => continuous::suspend_haste(st, spell),
        GameAction::AddLasting {
            fixed_count,
            source,
            controller,
            abilities,
            about,
            until_end_of_turn,
            while_source,
            objects,
            until_your_next_turn,
            until_your_turn_begins,
            until_your_next_end_step,
            until_end_of_combat,
            while_controlled,
            while_counter,
            affected_player,
            spell_name,
        } => continuous::add_lasting(
            st,
            continuous::LastingEffect {
                fixed_count,
                source,
                controller,
                abilities,
                about,
                until_end_of_turn,
                while_source,
                objects,
                until_your_next_turn,
                until_your_turn_begins,
                until_your_next_end_step,
                until_end_of_combat,
                while_controlled,
                while_counter,
                affected_player,
                spell_name,
            },
        ),
        GameAction::Tempt { player, bearer } => players::tempt(st, player, bearer),
        GameAction::CopyInExile { original, player } => {
            copies::copy_face_up_exile(st, original, player)
        }
        GameAction::CopyResolvedSpell {
            original,
            player,
            card,
        } => copy_in_exile(st, original, player, card),
        GameAction::CreateEmblem {
            card,
            abilities,
            owner,
        } => players::create_emblem(st, card, abilities, owner),
        GameAction::AddDelayed { delayed } => stack::add_delayed(st, delayed),
        GameAction::RemoveDelayed { id } => {
            if st.delayed.iter().any(|d| d.id == id) {
                st.delayed.retain(|d| d.id != id);
                st.emit(Event::DelayedEnded { id });
            }
            ActionResult::Done
        }
        GameAction::AddReflection { player, reflection } => {
            stack::add_reflection(st, player, reflection)
        }
        GameAction::AddShield { target, amount } => continuous::add_shield(st, target, amount),
        GameAction::NoteResolved { source, ability } => stack::note_resolved(st, source, ability),
        GameAction::NoteActionTaken {
            source,
            ability,
            player,
        } => {
            st.actions_taken_this_turn
                .push((source, st.catalog.printed_ability(ability), player));
            ActionResult::Done
        }
        GameAction::NoteMode {
            source,
            ability,
            mode,
            restriction,
        } => {
            let used = match restriction {
                card_model::ModeRestriction::ThisTurn => &mut st.modes_this_turn,
                card_model::ModeRestriction::ThisGame => &mut st.modes_this_game,
            };
            used.insert((source, st.catalog.printed_ability(ability), mode));
            ActionResult::Done
        }
        GameAction::NoteTriggered { source, ability } => {
            st.triggered_this_turn
                .push((source, st.catalog.printed_ability(ability)));
            ActionResult::Done
        }
        GameAction::UsePrice {
            source,
            ability,
            player,
        } => spells::use_price(st, source, ability, player),
        GameAction::UseLinkedLand { source, ability } => {
            st.used_play_rules
                .push((source, st.catalog.printed_ability(ability)));
            ActionResult::Done
        }
        GameAction::UseZoneCast {
            card,
            source,
            ability,
            player,
        } => spells::use_zone_cast(st, card, source, ability, player),
        GameAction::UseGraveyardPlay {
            source,
            ability,
            player,
            card,
            kind,
        } => spells::use_graveyard_play(st, source, ability, player, card, kind),
        GameAction::GrantLoyaltyUses {
            source,
            player,
            ability,
            count,
        } => spells::grant_loyalty_uses(st, source, player, ability, count),
        GameAction::NoteLoyalty {
            source,
            player,
            permission,
        } => objects::note_loyalty(st, source, player, permission),
        GameAction::UseExileChoice {
            player,
            card,
            ability,
        } => spells::use_exile_choice(st, player, card, ability),
        GameAction::NoteTargeted { object, by } => {
            let players = &mut st.object_mut(object).targeted_by_this_turn;
            if let Err(pos) = players.binary_search(&by) {
                players.insert(pos, by);
            }
            ActionResult::Done
        }
        GameAction::NoteCreatureTargetActivation { player } => {
            st.player_mut(player).activated_targeting_creature = true;
            ActionResult::Done
        }
        GameAction::NoteArtifactActivation { player } => {
            st.player_mut(player).activated_artifact_this_turn = true;
            ActionResult::Done
        }
        GameAction::NoteEquip { player } => {
            st.player_mut(player).activated_equip_this_turn = true;
            ActionResult::Done
        }
        GameAction::NoteActivated { source, ability } => {
            spells::note_activated(st, source, ability)
        }
        GameAction::Harness { object } => spells::harness(st, object),
        GameAction::Prepare { object } => {
            if !st.prepared.contains_key(&object) {
                prepare_copy(st, object);
            }
            ActionResult::Done
        }
        GameAction::Unprepare { object } => {
            if st.prepared.contains_key(&object) && st.still_there(object) {
                expire_prepare_copy(st, object);
                st.prepared.remove(&object);
                st.emit(Event::Unprepared { object });
            }
            ActionResult::Done
        }
        GameAction::HideTopForPlot(player) => {
            st.hidden_top = Some(player);
            ActionResult::Done
        }
        GameAction::RevealChangedTop => {
            st.hidden_top = None;
            ActionResult::Done
        }
        GameAction::NoteActivationPayment { ability, paid_from } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == ability) {
                so.facts.paid_from = paid_from;
            }
            ActionResult::Done
        }
        GameAction::NoteCast {
            previous,
            player,
            spell,
            jump_start,
            paid_from,
            phyrexian_life,
        } => spells::note_cast(
            st,
            previous,
            player,
            spell,
            jump_start,
            paid_from,
            phyrexian_life,
        ),
        GameAction::Suspect {
            object,
            source,
            controller,
            card,
            cant_block,
        } => combat::suspect(st, object, source, controller, card, cant_block),
        GameAction::Goad { object, by } => combat::goad(st, object, by),
        GameAction::EndGoads { by } => combat::end_goads(st, by),
        GameAction::LandManaUntilCast {
            source,
            controller,
            land,
            card,
            grant,
            exiled,
        } => begin_continuous(
            st,
            source,
            controller,
            alloc::vec![land],
            alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![grant])],
            exiled.map_or(Duration::Game, |id| {
                Duration::Until(Expiry::CastFromExile(id))
            }),
            card,
        ),
        GameAction::AddContinuousUntil {
            source,
            controller,
            affected,
            effects,
            until,
            card,
        } => begin_continuous(
            st,
            source,
            controller,
            affected,
            effects,
            Duration::Until(Expiry::Boundary(until)),
            card,
        ),
        GameAction::ForgetWaitingTriggers => stack::forget_waiting_triggers(st),
        GameAction::RequireCombatAttack { object, player } => {
            combat::require_combat_attack(st, object, player)
        }
        GameAction::EndCombat => combat::end_combat(st),
        GameAction::EndUntilYourTurn { of } => continuous::end_until_your_turn(st, of),
        GameAction::AddRegenerationShield { object } => {
            continuous::add_regeneration_shield(st, object)
        }
        GameAction::Regenerate { object } => objects::regenerate(st, object),
        GameAction::ConsumeShield { id, n } => {
            if let Some(sh) = st.shields.iter_mut().find(|s| s.id == id) {
                sh.remaining -= n.min(sh.remaining);
            }
            st.shields.retain(|s| s.remaining > 0);
            ActionResult::Done
        }
        GameAction::CommanderCast { player, card } => {
            *st.player_mut(player)
                .commander_casts
                .entry(card)
                .or_default() += 1;
            ActionResult::Done
        }
        GameAction::AttachToPlayer { aura, player } => {
            attachments::attach_to_player(st, aura, player)
        }
        GameAction::Attach { aura, to } => attachments::attach(st, aura, to),
        GameAction::AttachTogether { attachments } => {
            attach_group(st, &attachments, Vec::new());
            ActionResult::Done
        }
        GameAction::AttachWithChoices {
            attachments,
            choices,
        } => {
            attach_group(st, &attachments, choices);
            ActionResult::Done
        }
        GameAction::NewTimestamp { object } => {
            let t = st.alloc_timestamp();
            st.object_mut(object).timestamp = t;
            ActionResult::Done
        }
        GameAction::Unattach { object } => {
            crate::triggers::detect_unattached(st, |id, _| id == object);
            perform_unattachment(st, object);
            ActionResult::Done
        }
        GameAction::UnattachTogether { objects } => {
            crate::triggers::detect_unattached(st, |id, _| objects.contains(&id));
            for object in objects {
                perform_unattachment(st, object);
            }
            ActionResult::Done
        }
        GameAction::Pair {
            player,
            first,
            second,
        } => {
            if first != second && st.can_pair(player, first) && st.can_pair(player, second) {
                st.pairs.push((player, [first, second]));
                st.emit(Event::Paired { first, second });
            }
            ActionResult::Done
        }
        GameAction::Unpair { member } => {
            if let Some(i) = st.pairs.iter().position(|(_, pair)| pair.contains(&member)) {
                let (_, [first, second]) = st.pairs.remove(i);
                st.emit(Event::Unpaired { first, second });
            }
            ActionResult::Done
        }
        GameAction::ControlChanged { object, controller } => {
            control::control_changed(st, object, controller)
        }
        GameAction::RemoveFromCombat { object } => combat::remove_from_combat(st, object),
        GameAction::SetProtector { battle, player } => {
            st.object_mut(battle).protector = Some(player);
            st.generation += 1;
            st.emit(Event::BattleProtected { battle, player });
            ActionResult::Done
        }
        GameAction::SetChosen {
            object,
            player,
            chosen,
        } => objects::set_chosen(st, object, player, chosen),
        GameAction::RecordAttackLki {
            attacker,
            had_destination,
        } => combat::record_attack_lki(st, attacker, had_destination),
        GameAction::RecordGraveyardTypes { object, types } => {
            history::record_graveyard_types(st, object, types)
        }
        GameAction::RecordDamageController { object, controller } => {
            damage::record_damage_controller(st, object, controller)
        }
        GameAction::RecordDepartedTokenMana { object, mana_value } => {
            history::record_departed_token_mana(st, object, mana_value)
        }
        GameAction::RecordTokenLki { object, values } => {
            history::record_token_lki(st, object, values)
        }
        GameAction::RecordSourceLki {
            ability,
            chars,
            is_token,
            tapped,
            attacking,
        } => history::record_source_lki(st, ability, chars, is_token, tapped, attacking),
        GameAction::RecordPendingSourceLki {
            source,
            chars,
            is_token,
            tapped,
            attacking,
        } => history::record_pending_source_lki(st, source, chars, is_token, tapped, attacking),
        GameAction::RecordDepartedAura { source, host, card } => {
            for t in &mut st.pending_triggers {
                if t.source == source && t.subject == Some(host) && t.facts.moved.is_some() {
                    t.facts.aura_card = Some(card);
                }
            }
            ActionResult::Done
        }
        GameAction::RecordGraveyardTarget {
            spell,
            object,
            chars,
        } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == spell) {
                so.departed_targets.push((object, chars));
            }
            ActionResult::Done
        }
        GameAction::RecordSubjectLki { ability, chars } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == ability) {
                so.subject_lki = Some(chars);
            }
            ActionResult::Done
        }
        GameAction::EndUntapRestrictions { ids } | GameAction::EndEntryCopies { ids } => {
            st.lasting.retain(|e| !ids.contains(&e.id));
            ActionResult::Done
        }
        GameAction::ConsumeDrawReplacement { id } => {
            st.lasting.retain(|e| e.id != id);
            ActionResult::Done
        }
        GameAction::SkipUntap | GameAction::SkipUntapStep { .. } => {
            if let GameAction::SkipUntapStep { id } = action {
                st.lasting.retain(|e| e.id != id);
            }
            st.turn.step = crate::turn::Step::Upkeep;
            ActionResult::Done
        }
        GameAction::SkipExtraTurn { player } => turns::skip_extra_turn(st, player),
        GameAction::SkipPhase => {
            st.turn.skip_phase();
            ActionResult::Done
        }
        GameAction::BeginSecondMain => {
            st.turn.begin_second_main();
            ActionResult::Done
        }
        GameAction::SkipUpkeep | GameAction::SkipDrawStep => {
            if matches!(action, GameAction::SkipUpkeep) && st.turn.phases.resume.is_none() {
                st.turn.phases.first_upkeep_deferred = true;
            }
            st.turn.step = st
                .turn
                .next_step()
                .expect("a skipped upkeep or draw step is not the end of a turn");
            ActionResult::Done
        }
        GameAction::BeginEndStep { active } => {
            st.lasting
                .retain(|e| !(e.until_your_next_end_step && e.controller == active));
            ActionResult::Done
        }
        GameAction::BeginUpkeep { active } => turns::begin_upkeep(st, active),
        GameAction::Exert {
            player,
            object,
            linked,
        } => {
            debug_assert!(st.still_there(object));
            st.player_mut(player).exerted_this_turn.insert(object);
            st.player_mut(player).exerted_until_untap.insert(object);
            st.emit(Event::Exerted { player, object });
            crate::triggers::detect_exerted(st, player, object, linked);
            ActionResult::Done
        }
        GameAction::EndExert { player } => {
            st.player_mut(player).exerted_until_untap.clear();
            ActionResult::Done
        }
        GameAction::RequireBlock(r) => combat::require_block(st, r),
        GameAction::RequireAttack { object, opponents } => {
            st.attack_this_turn.insert(object, opponents.clone());
            st.emit(Event::AttackRequired { object, opponents });
            ActionResult::Done
        }
        GameAction::ExpireEndOfTurn => continuous::expire_end_of_turn(st),
        GameAction::Discover { player, amount } => {
            st.emit(Event::Discovered { player, amount });
            crate::triggers::detect_discovered(st, player, amount);
            ActionResult::Done
        }
        GameAction::NoteInvestigation { player } => players::note_investigation(st, player),
        GameAction::Draw { player } => library::draw(st, player),
        GameAction::ShuffleExcept { player, found } => library::shuffle_except(st, player, found),
        GameAction::ShuffleBelow { player, keep } => {
            let end = crate::players::library_cut(st, player, keep);
            let lib = &mut st.zones.libraries[player.index()];
            st.rng.shuffle(&mut lib[..end]);
            st.emit(Event::Shuffled { player });
            ActionResult::Done
        }
        GameAction::Shuffle { player } => {
            let mut lib = core::mem::take(&mut st.zones.libraries[player.index()]);
            st.rng.shuffle(&mut lib);
            st.zones.libraries[player.index()] = lib;
            st.emit(Event::Shuffled { player });
            ActionResult::Done
        }
        GameAction::SendOnAdventure { spell, player } => {
            st.object_mut(spell).adventure = Some(player);
            ActionResult::Done
        }
        GameAction::SetTimeOfDay(now) => copies::set_time_of_day(st, now),
        GameAction::Transform { object } => {
            transform(st, core::slice::from_ref(&object));
            ActionResult::Done
        }
        GameAction::ChooseTransformOpponent { opponent } => {
            copies::choose_transform_opponent(st, opponent)
        }
        GameAction::TransformTogether(objects) => {
            transform(st, &objects);
            ActionResult::Done
        }
        GameAction::PhaseOut { objects } => {
            phase_out(st, &objects, None);
            ActionResult::Done
        }
        GameAction::PhaseOutUntil { objects, until } => {
            phase_out(st, &objects, Some(until));
            ActionResult::Done
        }
        GameAction::PhaseInOnDeparture { objects } => departure::phase_in_on_departure(st, objects),
        GameAction::PhaseIn { objects } => {
            phase_in(st, &objects);
            ActionResult::Done
        }
        GameAction::EnterBlocking { pairs } => {
            enter_blocking(st, pairs);
            ActionResult::Done
        }
        GameAction::DeclareBlockers { blocks } => {
            perform_blocks(st, None, &blocks);
            ActionResult::Done
        }
        GameAction::DeclareDefenderBlocks { player, blocks } => {
            perform_blocks(st, Some(player), &blocks);
            ActionResult::Done
        }
        GameAction::ReselectAttack {
            attacker,
            defender,
            planeswalker,
            battle,
        } => combat::reselect_attack(st, attacker, defender, planeswalker, battle),
        GameAction::NoteRequiredAttackers(required) => {
            st.combat
                .as_mut()
                .expect("declared attackers")
                .required_attackers = required;
            ActionResult::Done
        }
        GameAction::DeclareAttackers { player, attacks } => {
            combat::declare_attackers(st, player, attacks)
        }
        GameAction::EnterCombat {
            battle,
            attacker,
            defender,
            planeswalker,
        } => combat::enter_combat(st, battle, attacker, defender, planeswalker),
        GameAction::TapByEffect { player, objects } => {
            tap(st, &objects, crate::events::TapCause::Effect, &|_| {
                Some(player)
            });
            ActionResult::Done
        }
        GameAction::TapTogether { objects, cause } => {
            tap(st, &objects, cause, &|_| None);
            ActionResult::Done
        }
        GameAction::Tap { object, cause } => {
            tap(st, &[object], cause, &|_| None);
            ActionResult::Done
        }
        GameAction::Untap { object, cause } => {
            untap(st, [object], cause);
            ActionResult::Done
        }
        GameAction::UntapTogether { objects, cause } => {
            // An object can occur in overlapping lists. Process it only
            // once even if a replacement leaves it tapped (CR 122.1d).
            let mut seen = alloc::collections::BTreeSet::new();
            untap(st, objects.into_iter().filter(|id| seen.insert(*id)), cause);
            ActionResult::Done
        }
        GameAction::AddMana {
            origin,
            amount,
            player,
            mana,
            source,
        } => mana::add_mana(st, origin, amount, player, mana, source),
        GameAction::RememberManaType {
            source,
            ability,
            mana,
        } => {
            let ability = st.catalog.printed_ability(ability);
            let notes = &mut st.object_mut(source).noted_mana;
            notes.retain(|(a, _)| *a != ability);
            notes.push((ability, mana));
            ActionResult::Done
        }
        GameAction::PayMana {
            note_for,
            spell,
            player,
            requirement,
            generic,
        } => mana::pay_mana(st, note_for, spell, player, requirement, generic),
        GameAction::AddCarriedMana {
            origin,
            amount,
            player,
            mana,
            ability,
            chosen,
            source,
        } => mana::add_carried_mana(
            st,
            mana::CarriedMana {
                origin,
                amount,
                player,
                mana,
                ability,
                chosen,
                source,
            },
        ),
        GameAction::ReleaseRestrictedMana {
            player,
            entry,
            amount,
            on,
        } => mana::release_restricted_mana(st, player, entry, amount, on),
        GameAction::SpendOriginMana {
            player,
            entry,
            amount,
        } => mana::spend_origin_mana(st, player, entry, amount),
        GameAction::SpendRiderMana {
            player,
            entry,
            amount,
            on,
        } => mana::spend_rider_mana(st, player, entry, amount, on),
        GameAction::NextFlash { player, kind } => {
            // Identical permissions always expire together.
            let waiting = &mut st.player_mut(player).next_flash;
            if !waiting.contains(&kind) {
                waiting.push(kind);
            }
            ActionResult::Done
        }
        GameAction::NextTapPayment { player, grant } => {
            st.player_mut(player)
                .next_spell_grants
                .push(crate::state::NextSpellGrant::Payment(grant));
            ActionResult::Done
        }
        GameAction::NextCascade {
            player,
            source,
            card,
            trigger,
        } => spells::next_cascade(st, player, source, card, trigger),
        GameAction::ProtectNextSpell { player, types } => {
            st.player_mut(player).protect_next_spell.push(types);
            ActionResult::Done
        }
        GameAction::SetUncounterable { object } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == object) {
                so.uncounterable = true;
            }
            ActionResult::Done
        }
        GameAction::SetAbilitySubject { ability, object } => {
            stack::set_ability_subject(st, ability, object)
        }
        GameAction::SetDivision { object, choice } => stack::set_division(st, object, choice),
        GameAction::GainSpellControl { object, controller } => {
            gain_spell_control(st, object, controller);
            ActionResult::Done
        }
        GameAction::SetTargets { object, targets } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == object) {
                so.targets = targets;
            }
            st.emit(Event::TargetsChanged { object });
            ActionResult::Done
        }
        GameAction::NoteReturnedManaValue { spell, returned } => {
            let value = crate::layers::chars(st, returned).mana_value();
            if let Some(so) = st.stack.iter_mut().find(|so| so.id == spell) {
                so.returned_mana_value = Some(value);
            }
            ActionResult::Done
        }
        GameAction::SneakPaid { spell, defender } => {
            if let Some(so) = st.stack.iter_mut().find(|so| so.id == spell) {
                so.sneak_defender = Some(defender);
            }
            ActionResult::Done
        }
        GameAction::NinjutsuPaid { ability, defender } => {
            spells::ninjutsu_paid(st, ability, defender)
        }
        GameAction::NoteConvoker { object, creature } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == object) {
                so.convokers.push((creature, None));
            }
            ActionResult::Done
        }
        GameAction::RememberCraftMaterial { activation, card } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == activation) {
                so.crafted_with.push(card);
            }
            ActionResult::Done
        }
        GameAction::RememberPaidExile { activation, card } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == activation) {
                so.remembered.push(card);
            }
            ActionResult::Done
        }
        GameAction::SetPaidDiscard { object, card } => {
            if let Some(so) = st.stack.iter_mut().find(|s| s.id == object) {
                so.paid_discard = Some(card);
            }
            ActionResult::Done
        }
        GameAction::RecordDiscard {
            player,
            card,
            revealed,
        } => spells::record_discard(st, player, card, revealed),
        GameAction::RecordSacrifice {
            player,
            object,
            kinds,
        } => spells::record_sacrifice(st, player, object, kinds),
        GameAction::SetSacrifices { object, sacrifices } => {
            spells::set_sacrifices(st, object, sacrifices)
        }
        GameAction::EmptyManaPool {
            player,
            keep,
            convert,
        } => mana::empty_mana_pool(st, player, keep, convert),
        GameAction::Damage {
            source,
            target,
            amount,
            combat,
            deathtouch,
            infect,
            wither,
        } => damage::damage(
            st,
            hits,
            separate_life_loss,
            damage::Damage {
                source,
                target,
                amount,
                combat,
                deathtouch,
                infect,
                wither,
            },
        ),
        GameAction::RecordPermanentExcess(player) => {
            st.player_mut(player)
                .creature_or_walker_dealt_excess_this_turn = true;
            ActionResult::Done
        }
        GameAction::RecordLorePlacements(placements) => {
            st.turn.lore_placements.extend(placements);
            ActionResult::Done
        }
        GameAction::RecordCounterTotals(totals) => counters::record_counter_totals(st, totals),
        GameAction::RecordCombatDamageTypes(types, names) => {
            combat::record_combat_damage_types(st, types, names)
        }
        GameAction::EnableFreerunning(player) => {
            st.player_mut(player).enabled_freerunning_this_turn = true;
            ActionResult::Done
        }
        GameAction::RecordNoncombatDamage(hits) => damage::record_noncombat_damage(st, hits),
        GameAction::RecordDamageDealers(hits) => damage::record_damage_dealers(st, hits),
        GameAction::RecordDamage(hits) => damage::record_damage(st, hits),
        GameAction::GainLife { player, amount } => {
            if amount > 0 {
                change_life(st, player, life_amount(amount));
            }
            ActionResult::Done
        }
        GameAction::LoseLife { player, amount } => {
            if amount > 0 {
                change_life(st, player, -life_amount(amount));
            }
            ActionResult::Done
        }
        GameAction::RemoveDamage { object } => {
            st.object_mut(object).damage_marked = 0;
            st.emit(Event::DamageRemoved { object });
            ActionResult::Done
        }
        GameAction::NoteLibrarySearch { player } => {
            st.player_mut(player).searched_own_library_this_turn = true;
            st.emit(Event::SearchedLibrary { player });
            crate::triggers::detect_own_search(st, player);
            ActionResult::Done
        }
        GameAction::GetEnduringStory { player } => {
            if st.in_game(player) && !st.player(player).enduring_story {
                st.player_mut(player).enduring_story = true;
                st.emit(Event::GotEnduringStory { player });
            }
            ActionResult::Done
        }
        GameAction::GetCitysBlessing { player } => {
            if st.in_game(player) && !st.player(player).citys_blessing {
                st.player_mut(player).citys_blessing = true;
                st.emit(Event::GotCitysBlessing { player });
            }
            ActionResult::Done
        }
        GameAction::IncreaseSpeed { player } => {
            if st.in_game(player) && st.player(player).speed < 4 {
                let speed = st.player(player).speed + 1;
                st.player_mut(player).speed = speed;
                st.emit(Event::SpeedIncreased { player, speed });
            }
            ActionResult::Done
        }
        GameAction::MarkSpeedTrigger { player } => {
            st.player_mut(player).speed_triggered_this_turn = true;
            ActionResult::Done
        }
        GameAction::TakeInitiative { player } => {
            if st.in_game(player) {
                st.initiative = Some(player);
                st.emit(Event::TookInitiative { player });
                crate::triggers::took_initiative(st, player);
            }
            ActionResult::Done
        }
        GameAction::CompleteDungeon { player } => players::complete_dungeon(st, player),
        GameAction::EnterDungeonRoom { player, room } => {
            players::enter_dungeon_room(st, player, room)
        }
        GameAction::BecomeMonarch { player } => players::become_monarch(st, player),
        GameAction::GrantExtraPhases {
            after,
            phase,
            count,
            followed_by_main,
            delayed,
            redirected,
        } => turns::grant_extra_phases(
            st,
            after,
            phase,
            count,
            followed_by_main,
            delayed,
            redirected,
        ),
        GameAction::ScheduleCombatControl { player, controller } => {
            control::schedule_combat_control(st, player, controller)
        }
        GameAction::BeginCombatControl => control::begin_combat_control(st),
        GameAction::ScheduleControl {
            player,
            controller,
            extra,
        } => control::schedule_control(st, player, controller, extra),
        GameAction::GrantExtraTurns(grant) => turns::grant_extra_turns(st, grant),
        GameAction::WinGame { player } => {
            if st.in_game(player) && crate::players::can_win_by_effect(st, player) {
                crate::sba::finish(st, Some(player));
            }
            ActionResult::Done
        }
        GameAction::LoseGame { player, reason } => {
            // CR 800.4i. Only a multiplayer game can continue
            // after this player leaves it.
            if st.players_in_game() > 2 {
                st.player_mut(player).last_counts =
                    Some(crate::state::PlayerCounts::current(st, player));
            }
            st.player_mut(player).has_lost = true;
            st.emit(Event::PlayerLost { player, reason });
            ActionResult::Done
        }
        GameAction::PutAbilityOnStack {
            controller,
            source,
            source_card,
            ability,
            triggered,
            source_lki,
            subject,
            subject_lki,
            facts,
            remembered,
            token_group,
        } => stack::put_ability_on_stack(
            st,
            stack::StackAbility {
                controller,
                source,
                source_card,
                ability,
                triggered,
                source_lki,
                subject,
                subject_lki,
                facts,
                remembered,
                token_group,
            },
        ),
        GameAction::SetStackChoices {
            object,
            modes,
            x,
            targets,
            target_gaps,
        } => stack::set_stack_choices(st, object, modes, x, targets, target_gaps),
        GameAction::DoubleSpellX { object } => stack::double_spell_x(st, object),
        GameAction::NoteGrantedReplicate {
            object,
            grant,
            count,
        } => spells::note_granted_replicate(st, object, grant, count),
        GameAction::IgnoreSearchBan {
            player,
            source,
            ability,
        } => {
            let ignored = &mut st.turn.ignored_search_bans;
            if let Some((_, _, players)) = ignored
                .iter_mut()
                .find(|(id, a, _)| *id == source && *a == ability)
            {
                players.push(player);
            } else {
                ignored.push((source, ability, alloc::vec![player]));
            }
            st.emit(Event::SearchBanIgnored {
                player,
                source,
                ability,
            });
            ActionResult::Done
        }
        GameAction::NoteGrantedOffspring { object, grant } => {
            st.stack
                .iter_mut()
                .find(|s| s.id == object)
                .expect("announced")
                .offspring_grants
                .push(grant);
            ActionResult::Done
        }
        GameAction::NoteGrantedCasualty { object, grant } => {
            spells::note_granted_casualty(st, object, grant)
        }
        GameAction::SetOptionalCost { object, kind } => {
            st.stack
                .iter_mut()
                .find(|s| s.id == object)
                .expect("announced")
                .optional = Some(kind);
            ActionResult::Done
        }
        GameAction::EndBestow { spell } => {
            st.stack
                .iter_mut()
                .find(|s| s.id == spell)
                .expect("resolving spell")
                .alt = None;
            ActionResult::Done
        }
        GameAction::SetCastAlt { object, ability } => spells::set_cast_alt(st, object, ability),
        GameAction::RemoveAbility { ability, reason } => stack::remove_ability(st, ability, reason),
        GameAction::CopyStackObject {
            original,
            controller,
            except,
            written_on,
        } => copy_stack_object(st, original, controller, Some((&except, written_on)), None),
        GameAction::CopyForTarget {
            original,
            controller,
            target,
        } => copy_stack_object(st, original, controller, None, Some(target)),
        GameAction::LeaveGame { player } => {
            leave_game(st, player, movement);
            ActionResult::Done
        }
        GameAction::OrderComponents { owner, zone, cards } => {
            entry::order_components(st, owner, zone, cards)
        }
        GameAction::OrderGraveyard { player, cards } => library::order_graveyard(st, player, cards),
        GameAction::ArrangeLibrary {
            player,
            top,
            bottom,
            random_bottom,
        } => library::arrange_library(st, player, top, bottom, random_bottom),
        GameAction::SetMonarchExile { card, controller } => {
            debug_assert_eq!(st.object(card).zone, Zone::Exile);
            st.object_mut(card).special_exile =
                controller.map(
                    |controller| crate::objects::SpecialExile::UntilOpponentMonarch { controller },
                );
            ActionResult::Done
        }
        GameAction::SetExileDuration { card, source } => {
            debug_assert_eq!(st.object(card).zone, Zone::Exile);
            st.object_mut(card).exiled_until = source;
            ActionResult::Done
        }
        GameAction::Random { below } => ActionResult::Random(st.rng.below(u64::from(below)) as u32),
    }
}
