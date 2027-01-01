//! Scenario builder for atomic rules tests (spec §10.1, XMage-style: place cards, then
//! drive with responses). Enabled only by the `test-support` feature.
//!
//! Building a scenario writes `GameState` directly instead of going through
//! `actions::execute` — the one sanctioned exception to CLAUDE.md invariant 2, because it
//! constructs a position rather than playing to it. Everything after `build()` is normal play.

use crate::config::GameConfig;
use crate::frames::{Frame, PriorityFrame, StepStage};
use crate::ids::{CardInstanceId, ObjectId, PlayerId};
use crate::objects::GameObject;
use crate::stack::{StackKind, StackObject};
use crate::state::GameState;
use crate::turn::Step;
use crate::zones::Zone;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use card_model::CardCatalog;

/// CR 406.3. Inspect the permissions recorded by the rules,
/// independently of whether a client's view discloses a card.
pub fn exile_viewers(st: &GameState, object: ObjectId) -> &[PlayerId] {
    &st.object(object).exile_viewers
}

#[derive(Debug)]
pub struct Scenario {
    pub st: GameState,
}

impl Scenario {
    /// No cards anywhere; turn 1, `PlayerId(0)` active in the precombat main phase.
    pub fn new(config: GameConfig, catalog: Arc<CardCatalog>, seed: u64) -> Self {
        let n = config.num_players as usize;
        let mut st = crate::new_game(config, catalog, &vec![Vec::new(); n], seed)
            .expect("valid scenario config");
        st.frames.clear();
        st.turn.turn_number = 1;
        st.turn.active = PlayerId(0);
        st.player_mut(PlayerId(0)).turns_started = 1;
        st.turn.step = Step::PrecombatMain;
        st.turn.starting_player = Some(PlayerId(0));
        // Scenarios start after pregame selections.
        for player in st
            .config
            .name_sticker_sheets
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            crate::actions::execute(
                &mut st,
                crate::actions::GameAction::RevealStickerSheets { player },
            );
        }
        Scenario { st }
    }

    /// Put a card named `name`, owned by `owner`, into `zone`. Library cards go on top.
    /// Battlefield permanents are not summoning sick (see [`Scenario::sick`]).
    pub fn card(&mut self, owner: PlayerId, zone: Zone, name: &str) -> ObjectId {
        let card = self
            .st
            .catalog
            .find(name)
            .unwrap_or_else(|| panic!("no card named {name:?}"));
        let id = self.st.alloc_object_id();
        let timestamp = self.st.alloc_timestamp();
        let card_instance = CardInstanceId(self.st.next_card_instance);
        self.st.next_card_instance += 1;
        self.st.objects.insert(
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
                is_token: self.st.catalog.get(card).token,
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
        if zone == Zone::Stack {
            self.st.stack.push(StackObject {
                previous_controllers: Vec::new(),
                remembered: Vec::new(),
                token_group: Vec::new(),
                id,
                controller: owner,
                kind: StackKind::Spell,
                source_lki: None,
                uncounterable: false,
                phyrexian_life: 0,
                subject: None,
                subject_lki: None,
                modes: Vec::new(),
                x: 0,
                targets: Vec::new(),
                target_gaps: Default::default(),
                divisions: Vec::new(),
                sacrificed_power: 0,
                sacrifices: Vec::new(),
                paid_discard: None,
                convokers: Vec::new(),
                departed_targets: Vec::new(),
                ninjutsu: None,
                sneak_defender: None,
                reveals_hand_source: false,
                revealed_payment: None,
                spliced: Vec::new(),
                facts: Default::default(),
                source_transforms: None,
                alt: None,
                optional: None,
                replicate_grants: Vec::new(),
                casualty_grants: Vec::new(),
                offspring_grants: Vec::new(),
                returned_mana_value: None,
                crafted_with: Vec::new(),
                chosen: Vec::new(),
            });
        } else {
            self.st.zones.list_mut(zone, owner).push(id);
        }
        id
    }

    pub fn cards(&mut self, owner: PlayerId, zone: Zone, names: &[&str]) -> Vec<ObjectId> {
        names.iter().map(|n| self.card(owner, zone, n)).collect()
    }

    /// `n` copies of `name` in `owner`'s library (so draws don't deck anyone).
    pub fn library(&mut self, owner: PlayerId, name: &str, n: usize) {
        for _ in 0..n {
            self.card(owner, Zone::Library, name);
        }
    }

    /// Put `name` into `zone` as `owner`'s commander (CR 903.3).
    pub fn commander(&mut self, owner: PlayerId, zone: Zone, name: &str) -> ObjectId {
        let id = self.card(owner, zone, name);
        let ci = self.st.object(id).card_instance;
        self.st.commanders.push((owner, ci));
        self.st.commander_cards.insert(ci, self.st.object(id).card);
        id
    }

    /// Attach Aura `aura` to `target` (CR 303.4).
    pub fn attach(&mut self, aura: ObjectId, target: ObjectId) {
        self.st.object_mut(aura).attached_to = Some(target);
        self.st.object_mut(aura).attached_player = None;
    }

    /// Attach the Aura to a player as part of the starting position.
    pub fn attach_to_player(&mut self, aura: ObjectId, player: PlayerId) {
        self.st.object_mut(aura).attached_to = None;
        self.st.object_mut(aura).attached_player = Some(player);
    }

    /// Set the combat damage `victim` has taken from commander object `commander`.
    pub fn commander_damage(&mut self, victim: PlayerId, commander: ObjectId, n: u32) {
        let ci = self.st.object(commander).card_instance;
        self.st.player_mut(victim).commander_damage.insert(ci, n);
    }

    pub fn sick(&mut self, id: ObjectId) {
        self.st.object_mut(id).summoning_sick = true;
        self.st.object_mut(id).new_since_upkeep = true;
    }

    pub fn tapped(&mut self, id: ObjectId) {
        self.st.object_mut(id).tapped = true;
    }

    /// `n` counters of `kind` on `id` (as if it had them all along).
    pub fn counters(&mut self, id: ObjectId, kind: card_model::CounterKind, n: u32) {
        self.st.object_mut(id).counters.insert(kind, n);
    }

    pub fn life(&mut self, p: PlayerId, life: i32) {
        self.st.player_mut(p).life = life;
    }

    pub fn turn(&mut self, active: PlayerId, step: Step) {
        if self.st.turn.turn_number == 1 {
            self.st.player_mut(self.st.turn.active).turns_started = 0;
            self.st.player_mut(active).turns_started = 1;
        }
        self.st.turn.active = active;
        self.st.turn.step = step;
        self.st.turn.phases.combat_completed = step >= Step::PostcombatMain;
        self.st.turn.phases.second_main_completed = step > Step::PostcombatMain;
    }

    /// The scenario begins with the active player about to receive priority in the current
    /// step (state-based actions are checked first, as always). Call `engine_core::start`.
    pub fn build(mut self) -> GameState {
        self.st.generation += 1; // invalidate the layer cache after direct writes
        // CR 704.5k. Scenario cards enter in setup order unless the test performs
        // a simultaneous batch. The builder skips the usual entry action.
        for id in self.st.zones.battlefield.clone() {
            if crate::layers::chars(&self.st, id)
                .supertypes
                .contains(&card_model::Supertype::World)
            {
                let o = self.st.object_mut(id);
                o.world_since.get_or_insert(o.timestamp);
            }
        }
        let player = self.st.first_priority_player();
        self.st.frames = vec![
            Frame::Step(StepStage::End {
                repeat_cleanup: false,
            }),
            Frame::Priority(PriorityFrame::new(player, 0)),
        ];
        // Looking for Worlds populated the cache during setup. Test fixtures
        // can still set counters or control before they start the game.
        self.st.layer_cache.invalidate();
        self.st
    }
}

/// Perform `events` as one simultaneous batch (an `Apply` batch with nothing to replace or
/// choose), then detect what they trigger — for rules tests of events no card makes
/// together yet. Like the builder, test support only.
pub fn perform_batch(st: &mut GameState, events: Vec<crate::replacement::Proposed>) {
    let mut attacking = Vec::new();
    crate::frames::perform(
        st,
        events,
        &[],
        &[],
        Default::default(),
        &mut Default::default(),
        &mut attacking,
    );
}
