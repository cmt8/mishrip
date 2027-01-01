//! The engine's public entry points: `new_game`, `start`, `step`.

use crate::config::GameConfig;
use crate::decision::{IllegalResponse, PendingDecision, Response};
use crate::events::Event;
use crate::frames::{Frame, Input, SetupFrame};
use crate::ids::{CardInstanceId, PlayerId};
use crate::mana::ManaPool;
use crate::objects::GameObject;
use crate::rng::GameRng;
use crate::state::{GameState, PlayerState};
use crate::turn::{Step, TurnState};
use crate::zones::{Zone, ZoneIndex};
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use card_model::{CardCatalog, CardDefId};
use core::fmt;
use serde::{Deserialize, Serialize};

/// Result of advancing the engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepOutput {
    /// What happened, as engine truth: **hidden information included** (which card was
    /// drawn, what a player looked at). For replays, hashes and referees only. Anything a
    /// player or spectator sees must go through their seat's
    /// [`crate::client::EventView::redact`] (D-090).
    pub truth: Vec<Event>,
    /// `None` = the game is over.
    pub next: Option<PendingDecision>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    /// Supported: 2 to 8 players.
    UnsupportedPlayerCount(u8),
    DeckCountMismatch {
        decks: usize,
        players: u8,
    },
    UnknownCard(CardDefId),
    /// CR 123.2a. Unknown seat, incomplete or duplicate sheets.
    InvalidStickerSheets(PlayerId),
    /// CR 903.3, 702.124: an ineligible commander or pair.
    InvalidCommander(CardDefId),
    /// D-1221. Deck or outside card failed registration checks.
    InvalidCompanion {
        player: PlayerId,
        card: CardDefId,
    },
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for SetupError {}

/// Create a game. Decks are given in list order; they are shuffled during setup (CR 103.3).
/// Call [`start`] to run until the first decision.
pub fn new_game(
    config: GameConfig,
    catalog: Arc<CardCatalog>,
    decks: &[Vec<CardDefId>],
    seed: u64,
) -> Result<GameState, SetupError> {
    new_game_with_commanders(config, catalog, decks, &[], seed)
}

/// A game where `commanders[seat]` (if given) is that player's commander (CR 903.3). Decks
/// exclude the commander. CR 903.6 / 103.2c: commanders start in the command zone.
pub fn new_game_with_commanders(
    config: GameConfig,
    catalog: Arc<CardCatalog>,
    decks: &[Vec<CardDefId>],
    commanders: &[Option<CardDefId>],
    seed: u64,
) -> Result<GameState, SetupError> {
    new_game_with_partners(config, catalog, decks, commanders, &[], seed)
}

/// CR 702.124. Both commanders of a pair begin in the command zone.
/// As in [new_game_with_commanders], deck construction is checked separately.
pub fn new_game_with_partners(
    config: GameConfig,
    catalog: Arc<CardCatalog>,
    decks: &[Vec<CardDefId>],
    commanders: &[Option<CardDefId>],
    partners: &[Option<CardDefId>],
    seed: u64,
) -> Result<GameState, SetupError> {
    new_game_with_companions(config, catalog, decks, commanders, partners, &[], seed)
}

/// CR 103.2b. Each optional outside card is checked against that seat's
/// starting deck, commanders included. Existing setups and the other seats
/// retain the separate deck construction check of [new_game_with_partners].
pub fn new_game_with_companions(
    config: GameConfig,
    catalog: Arc<CardCatalog>,
    decks: &[Vec<CardDefId>],
    commanders: &[Option<CardDefId>],
    partners: &[Option<CardDefId>],
    companions: &[Option<CardDefId>],
    seed: u64,
) -> Result<GameState, SetupError> {
    if !(2..=8).contains(&config.num_players) {
        return Err(SetupError::UnsupportedPlayerCount(config.num_players));
    }
    crate::stickers::validate(&config)?;
    if decks.len() != config.num_players as usize {
        return Err(SetupError::DeckCountMismatch {
            decks: decks.len(),
            players: config.num_players,
        });
    }
    for (seat, companion) in companions.iter().copied().enumerate() {
        let Some(card) = companion else { continue };
        let Some(library) = decks.get(seat) else {
            return Err(SetupError::DeckCountMismatch {
                decks: companions.len(),
                players: config.num_players,
            });
        };
        let deck = card_model::deck::StartingDeck {
            library,
            commander: commanders.get(seat).copied().flatten(),
            partner: partners.get(seat).copied().flatten(),
            companion,
        };
        if !deck
            .problems(&catalog, config.format == crate::Format::Commander)
            .is_empty()
        {
            return Err(SetupError::InvalidCompanion {
                player: PlayerId(seat as u8),
                card,
            });
        }
    }
    let mut registration =
        companions
            .iter()
            .any(Option::is_some)
            .then(|| crate::frames::CompanionSetup {
                registered: companions.to_vec(),
                commanders: Vec::new(),
            });
    let mut st = fresh_state(config, catalog, seed);
    // CR 103.2b, 728.2. A declined companion is still registered
    // outside the game. Only a restart can ask to reveal it again.
    if registration.is_some()
        && st.catalog.defs.iter().any(|d| {
            d.abilities
                .iter()
                .any(card_model::AbilityDef::restarts_game)
        })
    {
        for (seat, card) in st.players.iter_mut().zip(companions) {
            seat.outside_companion = *card;
        }
    }
    for (seat, deck) in decks.iter().enumerate() {
        let owner = PlayerId(seat as u8);
        let commander = commanders.get(seat).copied().flatten();
        let partner = partners.get(seat).copied().flatten();
        if let Some(other) = partner
            && commander.is_none()
        {
            return Err(SetupError::InvalidCommander(other));
        }
        let entries = commander
            .into_iter()
            .chain(partner)
            .map(|c| (c, Zone::Command))
            .chain(deck.iter().map(|&c| (c, Zone::Library)));
        for (card, zone) in entries {
            // The entry of a back face is not a card of its own (CardDef::face_of).
            if card.0 as usize >= st.catalog.defs.len() || st.catalog.get(card).face_of.is_some() {
                return Err(SetupError::UnknownCard(card));
            }
            let id = allocate_card(&mut st, owner, card, zone);
            let card_instance = st.object(id).card_instance;
            if zone == Zone::Command {
                let def = st.catalog.get(card);
                // Check a pair at its second entry, once both ids are known.
                if (partner.is_none() && !def.can_command())
                    || (Some(card) == partner
                        && !def.can_partner(st.catalog.get(commander.unwrap())))
                {
                    return Err(SetupError::InvalidCommander(card));
                }
                if let Some(setup) = &mut registration {
                    // CR 103.2c. When there is an earlier reveal
                    // decision, delay this public designation.
                    setup.commanders.push(id);
                    st.object_mut(id).zone = Zone::Library;
                    st.zones.libraries[seat].push(id);
                    continue;
                }
                st.commanders.push((owner, card_instance));
                st.commander_cards.insert(card_instance, card);
                st.zones.command.push(id);
            } else {
                // CR 401.1: each player's deck becomes their library.
                st.zones.libraries[seat].push(id);
            }
        }
    }
    if let Some(setup) = registration {
        st.frames = vec![Frame::Setup(SetupFrame::BeginWithCompanions(setup))];
    }
    Ok(st)
}

/// Shared state for initial setup and CR 728.1. Fields introduced for
/// a new game mechanic are reset here by default on a restart too.
pub(crate) fn fresh_state(config: GameConfig, catalog: Arc<CardCatalog>, seed: u64) -> GameState {
    let n = config.num_players as usize;
    GameState {
        players: (0..n)
            .map(|i| PlayerState {
                id: PlayerId(i as u8),
                life: config.starting_life,
                life_gained_this_turn: 0,
                life_lost_this_turn: 0,
                damage_received_this_turn: 0,
                noncombat_damage_received_this_turn: 0,
                took_combat_damage_this_turn: false,
                enabled_freerunning_this_turn: false,
                noncombat_damage_by_color: Default::default(),
                speed: 0,
                speed_triggered_this_turn: false,
                descended_this_turn: false,
                additional_descents_this_turn: 0,
                first_graveyard_land_this_turn: None,
                sacrifices_this_turn: Default::default(),
                activated_equip_this_turn: false,
                activated_artifact_this_turn: false,
                activated_targeting_creature: false,
                planeswalker_activations: Vec::new(),
                loyalty_uses_left: Vec::new(),
                attackers_declared_this_turn: Default::default(),
                attacked_with_token_this_turn: false,
                repeat_attacks_this_turn: Default::default(),
                blockers_declared_this_turn: Default::default(),
                attacked_by_this_turn: Default::default(),
                attacked_with_types: Default::default(),
                attackers_last_turn: Default::default(),
                players_attacked_last_turn: Default::default(),
                exerted_this_turn: Default::default(),
                exerted_until_untap: Default::default(),
                has_lost: false,
                last_counts: None,
                selected_sticker_sheets: None,
                outside_companion: None,
                played_land_outside_hand: false,
                graveyard_departures_this_turn: 0,
                mana_pool: ManaPool::default(),
                turns_started: 0,
                lands_played_this_turn: 0,
                drew_from_empty_library: false,
                commander_damage: BTreeMap::new(),
                commander_casts: BTreeMap::new(),
                restricted_mana: Vec::new(),
                rider_mana: Vec::new(),
                origin_mana: Vec::new(),
                drawn_this_turn: 0,
                discarded_this_turn: 0,
                nonlands_discarded_this_turn: 0,
                energy_removed_this_turn: 0,
                searched_own_library_this_turn: false,
                creature_or_walker_dealt_excess_this_turn: false,
                counter_totals_this_turn: Default::default(),
                investigated_this_turn: false,
                permanent_left_this_turn: false,
                citys_blessing: false,
                enduring_story: false,
                ring: None,
                undercity: None,
                completed_dungeons: 0,
                completed_tomb: false,
                cast_this_turn: Vec::new(),
                named_casts: Default::default(),
                protect_next_spell: Vec::new(),
                next_flash: Vec::new(),
                next_spell_grants: Vec::new(),
                counters: BTreeMap::new(),
            })
            .collect(),
        config,
        seed,
        observed_mana_origins: crate::mana::ObservedOrigins::observed(&catalog),
        named_combat_damage: catalog
            .defs
            .iter()
            .flat_map(|def| def.abilities.iter().chain(&def.granted))
            .filter_map(card_model::AbilityDef::watched_combat_name)
            .map(|name| (alloc::string::String::from(name), Default::default()))
            .collect(),
        catalog,
        rng: GameRng::from_seed_u64(seed),
        next_object_id: 0,
        next_card_instance: 0,
        next_timestamp: 0,
        objects: BTreeMap::new(),
        prepared: BTreeMap::new(),
        harnessed: Default::default(),
        pairs: Vec::new(),
        zones: ZoneIndex::new(n),
        stack: Vec::new(),
        hidden_top: None,
        continuous: Vec::new(),
        shields: Vec::new(),
        lasting: Vec::new(),
        delayed: Vec::new(),
        left_stack: Vec::new(),
        loyalty_activated: Vec::new(),
        zone_entries: Vec::new(),
        creatures_entered_last_turn: Vec::new(),
        resolved_this_turn: Vec::new(),
        triggered_this_turn: Vec::new(),
        actions_taken_this_turn: Vec::new(),
        temporary_copies: Default::default(),
        modes_this_turn: Default::default(),
        modes_this_game: Default::default(),
        counters_placed_this_turn: Default::default(),
        combat_damage_types_this_turn: Default::default(),
        void_this_turn: false,
        attack_this_turn: Default::default(),
        block_requirements: Default::default(),
        activated_this_turn: Vec::new(),
        used_play_rules: Vec::new(),
        activated_this_game: Vec::new(),
        monarch: None,
        initiative: None,
        monarch_at_turn_start: None,
        time_of_day: None,
        next_effect_id: 0,
        commanders: Vec::new(),
        companions: BTreeMap::new(),
        commander_cards: BTreeMap::new(),
        commander_moved: Vec::new(),
        transforming: None,
        pending_triggers: Vec::new(),
        last_check_acted: false,
        layer_cache: Default::default(),
        has_state_triggers: Default::default(),
        has_control_triggers: Default::default(),
        has_hand_reveal: Default::default(),
        has_attachment_protection: Default::default(),
        protected_attachments: BTreeMap::new(),
        tracks_attack_types: Default::default(),
        tracks_last_combat: Default::default(),
        combat_history_cards: Default::default(),
        attack_power_history_cards: Default::default(),
        bend_history_cards: Default::default(),
        graveyard_history_cards: Default::default(),
        tap_history_cards: Default::default(),
        damage_history_cards: Default::default(),
        creature_hit_history_cards: Default::default(),
        lore_history_cards: Default::default(),
        land_origin_cards: Default::default(),
        turn: TurnState {
            turn_number: 0,
            active: PlayerId(0),
            step: Step::Untap,
            starting_player: None,
            restarted_players: None,
            resume_after: None,
            extra_turns: Vec::new(),
            phases: Default::default(),
            draws_before_step: 0,
            previous_casts: None,
            last_combat: Default::default(),
            attack_this_combat: Default::default(),
            combat_damage_since_last_turn: Default::default(),
            bending: Default::default(),
            damaged_another_creature: Default::default(),
            lore_placements: Default::default(),
            greatest_attack_power: 0,
            ignored_search_bans: Vec::new(),
            combat_control: Default::default(),
            next_control: Vec::new(),
            controller: None,
            deciding_for: None,
        },
        combat: None,
        frames: vec![Frame::Setup(SetupFrame::Begin)],
        pending: None,
        result: None,
        generation: 0,
        log_hash: crate::hash::StableHasher::default().finish(),
        event_count: 0,
        decision_count: 0,
        out: Vec::new(),
    }
}

/// Create a physical card entering the game, before indexing its zone.
/// Shared by initial setup and the companion special action.
pub(crate) fn allocate_card(
    st: &mut GameState,
    owner: PlayerId,
    card: CardDefId,
    zone: Zone,
) -> crate::ObjectId {
    let card_instance = CardInstanceId(st.next_card_instance);
    st.next_card_instance += 1;
    place_card(st, owner, card, zone, card_instance)
}

/// CR 728.2. Create a fresh object for a physical card without
/// changing the identity tracked by commander designation.
pub(crate) fn place_card(
    st: &mut GameState,
    owner: PlayerId,
    card: CardDefId,
    zone: Zone,
    card_instance: CardInstanceId,
) -> crate::ObjectId {
    let id = st.alloc_object_id();
    let timestamp = st.alloc_timestamp();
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
            zone,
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
            emblem: None,
            arrived: Default::default(),
        },
    );
    id
}

/// Run until the first decision (or return the current one if already suspended).
///
/// What an embedder may rely on (D-090):
/// - **The engine is a pure state machine.** It never calls out: whenever a player must
///   choose, it stops and returns that decision (`StepOutput::next`); nothing advances until
///   [`step`] answers it. No I/O, threads, clocks or ambient randomness: the same game
///   (`new_game` arguments and seed) answered with the same responses gives the same events
///   and the same state, on every platform (`GameState::log_hash` fingerprints it).
/// - **`StepOutput::truth` is engine truth**, hidden information included. Show a player
///   (or an agent, or a spectator) only what their seat's
///   [`crate::client::EventView::redact`] returns, and their [`crate::player_view`].
/// - A `GameState` is plain data: clone it to explore, serialise it to save.
pub fn start(st: &mut GameState) -> StepOutput {
    if st.pending.is_some() || st.is_over() {
        return StepOutput {
            truth: Vec::new(),
            next: st.pending.clone(),
        };
    }
    crate::day_night::sync(st);
    crate::ascend::sync(st);
    crate::protection::sync_attachments(st);
    run(st, None)
}

/// Answer the current pending decision and run until the next one.
///
/// An illegal response is rejected **before any mutation**: the state is left unchanged
/// (its hash too), and the same decision is still pending. Responses are checked only
/// against the decision's shape and options (`PendingDecision::validate`): every option
/// offered is legal. Deterministic (see [`start`]); the events in the output are engine
/// truth — redact them per seat ([`crate::client::EventView`]).
pub fn step(st: &mut GameState, resp: Response) -> Result<StepOutput, IllegalResponse> {
    let pending = st
        .pending
        .as_ref()
        .ok_or(IllegalResponse::NoPendingDecision)?;
    pending.validate(&resp)?;
    let mut decision = st.pending.take().expect("checked above");
    // The actor keeps their own costs, mana, targets and priority.
    if let Some(actor) = st.turn.deciding_for.take() {
        decision.player = actor;
    }
    st.decision_count += 1;
    Ok(run(
        st,
        Some(Input {
            decision,
            response: resp,
        }),
    ))
}

fn run(st: &mut GameState, mut input: Option<Input>) -> StepOutput {
    let mut revealed_hands = crate::players::revealed_hands(st);
    loop {
        if st.is_over() {
            st.frames.clear();
            break;
        }
        // CR 603.8. Check between instructions, before
        // taking any waiting trigger out of its APNAP frame.
        if st.transforming.is_some() {
            if !matches!(st.frames.last(), Some(Frame::AsTransforms { .. })) {
                st.frames.push(Frame::AsTransforms { resume: None });
            }
        } else {
            crate::triggers::detect_state(st);
        }
        let frame = st
            .frames
            .pop()
            .expect("frame stack exhausted without game over");
        let first_new = st.next_object_id;
        let before_control = crate::layers::before_control_change(st);
        let flow = frame.run(st, input.take());
        crate::day_night::sync(st);
        crate::ascend::sync(st);
        crate::layers::sync_control(st, before_control);
        crate::protection::sync_attachments(st);
        revealed_hands = crate::players::sync_revealed_hands(st, revealed_hands, first_new);
        match flow {
            crate::frames::Flow::Continue(frames) => st.frames.extend(frames),
            crate::frames::Flow::Suspend(frame, decision)
                if st.transforming.is_some()
                    && !matches!(frame.as_ref(), Frame::AsTransforms { .. }) =>
            {
                st.frames.push(Frame::AsTransforms {
                    resume: Some(alloc::boxed::Box::new((*frame, decision))),
                });
            }
            crate::frames::Flow::Suspend(frame, mut decision) => {
                // CR 724.5. Only change who supplies the response.
                if decision.player == st.turn.active
                    && let Some(controller) = st.turn.controller
                {
                    st.turn.deciding_for = Some(decision.player);
                    decision.player = controller;
                }
                st.frames.push(*frame);
                st.pending = Some(decision);
                break;
            }
        }
        debug_assert!(input.is_none(), "input not consumed by the suspended frame");
    }
    StepOutput {
        truth: core::mem::take(&mut st.out),
        next: st.pending.clone(),
    }
}
