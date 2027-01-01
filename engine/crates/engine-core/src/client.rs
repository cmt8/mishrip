//! What one seat may know: its version of the event stream (D-090). Rules text:
//! docs/rules-notes/400-hidden-information.md (CR 400.2, 400.7, 401, 402, 701.20, 708).
//!
//! The engine's events ([`crate::StepOutput::truth`]) are engine truth: they name every
//! object, hidden or not. A client (a UI, an agent, a network peer) must see them only
//! through an [`EventView`] for its seat, which
//! - keeps everything about public zones (battlefield, stack, graveyards, exile, command);
//! - keeps the seat's own hand, and what was revealed to everyone or looked at by the seat;
//! - turns every other object of a hidden zone (a library, another player's hand) into
//!   [`HIDDEN`]: the event still says that a card moved, from where to where and whose, but
//!   not which — and since an object that changes zones is a new object (CR 400.7), the ids
//!   it does carry never link a card in a hidden zone to what it was before or becomes after
//!   (a card drawn on turn 3 can't be matched to the card played on turn 5);
//! - adds [`Event::Identified`] for each object the seat newly gets to see (a card entering
//!   a public zone, drawn into its hand, revealed, looked at): the card it is. Nothing else
//!   in the redacted stream names a card in a hidden zone.
//!
//! Identities that become public later don't leak earlier hidden ones: the hidden ids were
//! never given out. An [`EventView`] is plain data (serialisable), and redaction is
//! deterministic.

use crate::events::{DamageTarget, Event};
use crate::ids::{ObjectId, PlayerId};
use crate::stack::Target;
use crate::state::GameState;
use crate::zones::Zone;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use card_model::CardDefId;
use serde::{Deserialize, Serialize};

/// What a redacted event says instead of the id of an object the seat may not identify.
pub const HIDDEN: ObjectId = ObjectId(u32::MAX);

/// Whose view of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Seat {
    /// A player: public information, their own hand, what is revealed, what they look at.
    Player(PlayerId),
    /// Someone watching who isn't playing: public information and what is revealed.
    Spectator,
    /// Engine truth (replays, debugging, a referee): nothing hidden.
    Everyone,
}

/// What the view remembers of an object it has been told about (engine-side truth, never
/// handed out).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    zone: Zone,
    owner: PlayerId,
    // None for a copied ability or a copy made after the original left.
    card: Option<CardDefId>,
    #[serde(default)]
    face_down: Option<card_model::FaceDown>,
    face: u8,
    /// Revealed to everyone, or looked at by this seat, while in a hidden zone (CR 701.20).
    shown: bool,
}

/// One seat's view of the event stream: feed it every batch of engine events, in order,
/// and hand on only what [`EventView::redact`] returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventView {
    seat: Seat,
    objects: BTreeMap<ObjectId, Known>,
    /// CR 724.4. This seat also sees the active player's information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    controlled: Option<PlayerId>,
}

impl EventView {
    /// A view for `seat`, starting from the game as it is now (call it before the first
    /// event the seat should see: right after `new_game`, or at a save point).
    pub fn new(st: &GameState, seat: Seat) -> Self {
        let objects = st
            .objects
            .values()
            .map(|o| {
                (
                    o.id,
                    Known {
                        zone: o.zone,
                        owner: o.owner,
                        card: Some(o.card),
                        face_down: o.face_down,
                        face: o.face,
                        shown: o.zone == Zone::Hand && st.revealed_in_hand(o.id),
                    },
                )
            })
            .collect();
        let controlled = st
            .turn
            .controller
            .filter(|&p| seat == Seat::Player(p))
            .map(|_| st.turn.active);
        EventView {
            seat,
            objects,
            controlled,
        }
    }

    pub fn seat(&self) -> Seat {
        self.seat
    }

    /// May the seat identify this object as it is now? Objects the view knows nothing of
    /// (abilities on the stack, emblems made since) are public.
    fn visible(&self, id: ObjectId) -> bool {
        match self.objects.get(&id) {
            None => true,
            Some(k) => self.sees(k),
        }
    }

    fn sees(&self, k: &Known) -> bool {
        match (self.seat, k.zone) {
            (Seat::Everyone, _) => true,
            (_, Zone::Library) => k.shown,
            (Seat::Player(p), Zone::Hand) => {
                k.owner == p || self.controlled == Some(k.owner) || k.shown
            }
            (_, Zone::Hand) => k.shown,
            _ => true,
        }
    }

    fn id(&self, id: ObjectId) -> ObjectId {
        if self.visible(id) { id } else { HIDDEN }
    }

    fn identified(&self, id: ObjectId, out: &mut Vec<Event>) {
        if let Some(k) = self.objects.get(&id)
            && self.sees(k)
            && let Some(card) = k.card
        {
            out.push(Event::Identified {
                object: id,
                // The underlying card is private in the seat view.
                // Even an opponent may track the public object by id.
                card: k
                    .face_down
                    .filter(|_| !k.shown && self.seat != Seat::Everyone)
                    .map_or(card, card_model::FaceDown::card),
                face: k.face,
                owner: k.owner,
            });
        }
    }

    /// This seat's version of a batch of engine events (in order; the view keeps track of
    /// where each object is). Pure and deterministic.
    pub fn redact(&mut self, events: &[Event]) -> Vec<Event> {
        let mut out = Vec::new();
        for e in events {
            self.one(e, &mut out);
        }
        out
    }

    // CR 724.4. Change the viewer at the exact point control changes
    // in the stream, including a return to the whole-turn controller.
    fn set_controller(
        &mut self,
        player: PlayerId,
        controller: Option<PlayerId>,
        out: &mut Vec<Event>,
    ) {
        self.controlled = None;
        if controller.map(Seat::Player) == Some(self.seat) {
            self.controlled = Some(player);
            for (&id, known) in &self.objects {
                if known.zone == Zone::Hand && known.owner == player {
                    self.identified(id, out);
                }
            }
        }
    }

    fn one(&mut self, e: &Event, out: &mut Vec<Event>) {
        match e {
            Event::GameRestarted { starting, cards } => {
                self.controlled = None;
                self.objects.clear();
                // CR 400.2, 728.1. Keep the new index private. Neither
                // the original mapping nor library order survives publicly.
                for c in cards {
                    self.objects.insert(
                        c.object,
                        Known {
                            owner: c.owner,
                            zone: c.zone,
                            card: Some(c.card),
                            face_down: None,
                            face: 0,
                            shown: false,
                        },
                    );
                }
                out.push(Event::GameRestarted {
                    starting: *starting,
                    cards: cards
                        .iter()
                        .copied()
                        .filter(|c| self.visible(c.object))
                        .collect(),
                });
            }
            Event::TurnBegan { .. } => {
                self.controlled = None;
                out.push(e.clone());
            }
            Event::TurnControlBegan { player, controller } => {
                out.push(e.clone());
                self.set_controller(*player, Some(*controller), out);
            }
            Event::CombatControlChanged { player, controller } => {
                out.push(e.clone());
                self.set_controller(*player, *controller, out);
            }
            Event::PlayerLeftGame { player } => {
                if self.controlled == Some(*player) || self.seat == Seat::Player(*player) {
                    self.controlled = None;
                }
                out.push(e.clone());
            }
            Event::FaceDown { object, how } => {
                if let Some(k) = self.objects.get_mut(object) {
                    k.face_down = Some(*how);
                }
                out.push(map_ids(e, &mut |id| self.id(id)));
            }
            Event::ManifestPrevented { object } => {
                if let Some(k) = self.objects.get_mut(object) {
                    k.face_down = None;
                }
                out.push(map_ids(e, &mut |id| self.id(id)));
            }
            Event::TurnedFaceUp { object } => {
                if let Some(k) = self.objects.get_mut(object) {
                    k.face_down = None;
                }
                self.identified(*object, out);
                out.push(e.clone());
            }
            Event::Mutated {
                object,
                spell,
                above,
            } => {
                let entering = self.objects.remove(spell);
                if *above
                    && let Some(top) = entering
                    && let Some(known) = self.objects.get_mut(object)
                {
                    known.card = top.card;
                    known.face = top.face;
                    known.face_down = top.face_down;
                    known.shown = false;
                }
                out.push(e.clone());
                if *above {
                    self.identified(*object, out);
                }
            }
            Event::Melded { object, partner } => {
                self.objects.remove(partner);
                if let Some(k) = self.objects.get_mut(object) {
                    k.face = 1;
                }
                out.push(e.clone());
                self.identified(*object, out);
            }
            Event::MergedSeparated {
                old,
                new,
                owner,
                card,
                to,
                position,
                ..
            }
            | Event::MeldSeparated {
                old,
                new,
                owner,
                card,
                to,
                position,
                ..
            } => {
                self.objects.insert(
                    *new,
                    Known {
                        zone: *to,
                        owner: *owner,
                        card: Some(*card),
                        face_down: None,
                        face: 0,
                        shown: false,
                    },
                );
                if self.visible(*new) {
                    out.push(e.clone());
                    self.identified(*new, out);
                } else {
                    out.push(Event::MovedUnseen {
                        old: *old,
                        new: HIDDEN,
                        owner: *owner,
                        from: Zone::Battlefield,
                        to: *to,
                        position: *position,
                    });
                }
            }
            Event::ZoneChange {
                old,
                new,
                card_instance,
                from,
                to,
                position,
                ..
            } => {
                let before = self.objects.get(old).copied();
                // CR 401.4. Even if the face-down exile objects
                // were visible, their order on the library isn't.
                let private_order = *to == Zone::Library
                    && *from == Zone::Exile
                    && before.is_some_and(|k| {
                        k.face_down == Some(card_model::FaceDown::Exiled)
                            && self.seat != Seat::Player(k.owner)
                            && self.controlled != Some(k.owner)
                            && self.seat != Seat::Everyone
                    });
                let seen_before = !private_order && self.visible(*old);
                let k = Known {
                    zone: *to,
                    owner: before.map_or(PlayerId(0), |k| k.owner),
                    card: before.and_then(|k| k.card),
                    face_down: before.and_then(|k| k.face_down).filter(|how| match how {
                        card_model::FaceDown::Foretell => *from == Zone::Hand && *to == Zone::Exile,
                        card_model::FaceDown::Exiled => {
                            matches!(from, Zone::Library | Zone::Hand) && *to == Zone::Exile
                        }
                        card_model::FaceDown::Hideaway => {
                            *from == Zone::Library && *to == Zone::Exile
                        }
                        _ => matches!(to, Zone::Stack | Zone::Battlefield),
                    }),
                    face: if matches!(to, Zone::Battlefield | Zone::Stack) {
                        before.map_or(0, |k| k.face)
                    } else {
                        0
                    },
                    shown: false,
                };
                self.objects.remove(old);
                if before.is_some() {
                    self.objects.insert(*new, k);
                }
                let seen_after = self.visible(*new);
                if seen_before
                    && seen_after
                    && (k.face_down.is_none() || self.seat == Seat::Everyone)
                {
                    out.push(e.clone());
                } else {
                    // That a card of theirs moved, not which (CR 400.2); the card instance,
                    // which would link the two objects, isn't given (CR 400.7).
                    let _ = card_instance;
                    out.push(Event::MovedUnseen {
                        owner: k.owner,
                        old: if seen_before { *old } else { HIDDEN },
                        new: if seen_after { *new } else { HIDDEN },
                        from: *from,
                        to: *to,
                        position: *position,
                    });
                }
                if seen_after {
                    self.identified(*new, out);
                }
            }
            // CR 701.20d: "If cards in a player's library are shuffled or otherwise
            // reordered, any revealed cards that are reordered stop being revealed" — put on
            // its top or bottom (in a random order or not) as much as shuffled.
            Event::Shuffled { player } | Event::LibraryArranged { player, .. } => {
                for k in self.objects.values_mut() {
                    if k.zone == Zone::Library && k.owner == *player {
                        k.shown = false;
                    }
                }
                out.push(e.clone());
            }
            Event::Revealed { player, cards } => {
                // CR 406.3, 701.20a. V1 and V2 can have mixed final
                // reveals in engine truth. Filter before identifying a
                // card or marking it public, including in an old save.
                let mut shown = Vec::with_capacity(cards.len());
                for &id in cards {
                    if let Some(k) = self.objects.get_mut(&id) {
                        if self.seat != Seat::Everyone
                            && k.zone == Zone::Exile
                            && k.face_down.is_some_and(card_model::FaceDown::private_exile)
                        {
                            continue;
                        }
                        k.shown = true;
                    }
                    self.identified(id, out);
                    shown.push(id);
                }
                if !shown.is_empty() || cards.is_empty() {
                    out.push(Event::Revealed {
                        player: *player,
                        cards: shown,
                    });
                }
            }
            Event::RandomHandLook {
                player,
                owner,
                card,
            } => {
                let allowed = self.seat == Seat::Everyone
                    || self.seat == Seat::Player(*player)
                    || self.controlled == Some(*player);
                out.push(Event::RandomHandLook {
                    player: *player,
                    owner: *owner,
                    card: if allowed { *card } else { None },
                });
            }
            Event::LookedAt { player, cards } => {
                // CR 701.20e: shown only to the player who looks.
                let mine = matches!(self.seat, Seat::Player(p) if p == *player)
                    || self.controlled == Some(*player)
                    || self.seat == Seat::Everyone;
                if mine {
                    for c in cards {
                        if let Some(k) = self.objects.get_mut(c) {
                            k.shown = true;
                        }
                    }
                }
                if mine {
                    for c in cards {
                        self.identified(*c, out);
                    }
                }
                out.push(Event::LookedAt {
                    player: *player,
                    cards: cards.iter().map(|c| self.id(*c)).collect(),
                });
            }
            // CR 701.23a: the searcher looked at the library and knows what they found;
            // everyone else learns how many cards (each `HIDDEN`), unless they are revealed.
            Event::SearchFound { player, cards } => {
                let mine = matches!(self.seat, Seat::Player(p) if p == *player)
                    || self.controlled == Some(*player)
                    || self.seat == Seat::Everyone;
                if mine {
                    for c in cards {
                        if let Some(k) = self.objects.get_mut(c) {
                            k.shown = true;
                        }
                        self.identified(*c, out);
                    }
                }
                out.push(Event::SearchFound {
                    player: *player,
                    cards: cards.iter().map(|c| self.id(*c)).collect(),
                });
            }
            // CR 701.20a/e, 402.3 (D-117): the reveal is over. The seat is told which cards
            // (as far as it knew them), then can no longer tell them from the rest of the
            // hand — unless the hand is its own. Likewise a card that
            // stays in the library after exploring (D-156).
            Event::NoLongerRevealed { cards } => {
                out.push(Event::NoLongerRevealed {
                    cards: cards.iter().map(|c| self.id(*c)).collect(),
                });
                for c in cards {
                    if let Some(k) = self.objects.get_mut(c) {
                        k.shown = false;
                    }
                }
            }
            // CR 707.10, 111.12. A copy has its own owner and a permanent
            // spell copy becomes a token without TokenCreated. Even when
            // copying from last known information, track its later moves
            // into hidden zones. Never infer a private face for a copy.
            Event::CopiedOnStack {
                copy,
                original,
                controller,
            } => {
                let source = self.objects.get(original).copied();
                self.objects.insert(
                    *copy,
                    Known {
                        zone: Zone::Stack,
                        owner: *controller,
                        card: source
                            .and_then(|k| k.face_down.map(card_model::FaceDown::card).or(k.card)),
                        face: source.map_or(0, |k| k.face),
                        face_down: None,
                        shown: false,
                    },
                );
                out.push(map_ids(e, &mut |id| self.id(id)));
            }
            Event::AbilityRemoved { ability, .. } => {
                self.objects.remove(ability);
                out.push(e.clone());
            }
            Event::CopiedInExile {
                copy: spell,
                card,
                player,
                ..
            }
            | Event::Prepared {
                spell,
                card,
                player,
                ..
            } => {
                self.objects.insert(
                    *spell,
                    Known {
                        zone: Zone::Exile,
                        owner: *player,
                        card: Some(*card),
                        face_down: None,
                        face: 0,
                        shown: false,
                    },
                );
                out.push(e.clone());
            }
            Event::CommanderSetAside {
                player,
                card,
                object,
            }
            | Event::CompanionToHand {
                player,
                card,
                object,
            } => {
                let zone = if matches!(e, Event::CommanderSetAside { .. }) {
                    Zone::Command
                } else {
                    Zone::Hand
                };
                self.objects.insert(
                    *object,
                    Known {
                        zone,
                        owner: *player,
                        card: Some(*card),
                        face_down: None,
                        face: 0,
                        shown: false,
                    },
                );
                if self.visible(*object) {
                    out.push(e.clone());
                    self.identified(*object, out);
                } else {
                    // Everyone saw this companion, but the new id
                    // cannot be linked to a later play from hand.
                    out.push(Event::CompanionToHand {
                        player: *player,
                        card: *card,
                        object: HIDDEN,
                    });
                }
            }
            Event::TokenCreated { object, card, .. } => {
                self.objects.insert(
                    *object,
                    Known {
                        zone: Zone::Battlefield,
                        owner: match e {
                            Event::TokenCreated { controller, .. } => *controller,
                            _ => PlayerId(0),
                        },
                        card: Some(*card),
                        face_down: None,
                        face: 0,
                        shown: false,
                    },
                );
                out.push(e.clone());
            }
            Event::Transformed { object, face } => {
                if let Some(k) = self.objects.get_mut(object) {
                    k.face = *face;
                }
                out.push(e.clone());
            }
            // CR 702.26d: no zone change; the view keeps where the engine keeps them.
            Event::PhasedOut {
                objects,
                indirectly,
            } => {
                for id in objects.iter().chain(indirectly) {
                    if let Some(k) = self.objects.get_mut(id) {
                        k.zone = Zone::PhasedOut;
                    }
                }
                out.push(e.clone());
            }
            Event::PhasedIn { objects } => {
                for id in objects {
                    if let Some(k) = self.objects.get_mut(id) {
                        k.zone = Zone::Battlefield;
                    }
                }
                out.push(e.clone());
            }
            Event::CeasedToExist { object } | Event::ObjectLeftGame { object } => {
                out.push(map_ids(e, &mut |id| self.id(id)));
                self.objects.remove(object);
            }
            other => out.push(map_ids(other, &mut |id| self.id(id))),
        }
    }
}

/// Every object id `e` names, in field order (for a client that indexes events by object).
pub fn object_ids(e: &Event) -> Vec<ObjectId> {
    let mut out = Vec::new();
    map_ids(e, &mut |id| {
        out.push(id);
        id
    });
    out
}

/// `e` with each object id it names passed through `f`.
fn map_ids(e: &Event, f: &mut dyn FnMut(ObjectId) -> ObjectId) -> Event {
    let mut e = e.clone();
    let mut one = |id: &mut ObjectId| *id = f(*id);
    use Event as E;
    match &mut e {
        E::GameRestarted { cards, .. } => {
            for c in cards {
                one(&mut c.object);
            }
        }
        E::Drew { card, .. } | E::Discarded { card, .. } | E::Cycled { card, .. } => one(card),
        E::RandomPermanentChosen { nominees, selected, .. } => {
            nominees.iter_mut().for_each(&mut one);
            selected.iter_mut().for_each(&mut one);
        }
        // D-103: the cards a player may play (each id as the seat may know it).
        E::MayPlay { cards, .. } => cards.iter_mut().for_each(&mut one),
        E::LinkedChoice {source,value,..} => {
            one(source);
            match value {
                crate::objects::LinkedValue::Permanent(id)|crate::objects::LinkedValue::CraftMaterial(id)=>one(id),
                crate::objects::LinkedValue::Opponent(_) | crate::objects::LinkedValue::Player(_) | crate::objects::LinkedValue::LifeTotal(_) | crate::objects::LinkedValue::EquipmentIdentity { .. }=>{},
            }
        }
        E::Paired{first,second} | E::Unpaired{first,second} => {
            one(first);
            one(second);
        }
        // A permanent's counter replaced an event (public, CR 122.1c–h).
        E::CounterInstead {
            object, instead_of, ..
        } => {
            one(object);
            if let crate::events::Instead::Damage { source, .. } = instead_of {
                one(source);
            }
        }
        E::AbilityActivated {
            ability, source, ..
        } => {
            one(ability);
            one(source);
        }
        E::CopiedInExile { original:object, copy:spell, .. } |
        E::Prepared { object, spell, .. } => {
            one(object);
            one(spell);
        }
        E::Harnessed { object } |
        E::Unprepared { object } |
        E::ModesChosen { object, .. }
        | E::XChosen { object, .. }
        | E::AdditionalCostChosen { object, .. }
        | E::MonocoloredHybridChosen{object,..}
        | E::HybridChosen { object, .. }
        | E::PhyrexianChosen { object, .. }
        | E::LifeForColorChosen { object, .. }
        | E::Fizzled { object }
        | E::Countered { object }
        | E::Sacrificed { object, .. }
        | E::ObjectLeftGame { object }
        | E::TokenCreated { object, .. }
        | E::CommanderSetAside{object,..}
        | E::CompanionToHand{object,..}
        | E::Explored { object, .. }
        | E::Connived { object, .. }
        | E::CaseSolved { object }
        | E::AdaptPermission{object,..}
        | E::BecameSaddled{object}
        | E::NameStickerPlaced { object, .. }
        | E::BecameRenowned { object }
        | E::BecameMonstrous { object, .. }
        | E::Suspected { object }
        | E::ClassLevelChanged { object, .. }
        | E::CountersPut { object, .. }
        | E::CountersRemoved { object, .. }
        | E::CeasedToExist { object }
        | E::ControlChanged { object, .. }
        | E::Tapped { object, .. }
        | E::Untapped { object, .. }
        | E::DamageRemoved { object }
        | E::Unattached { object }
        | E::RemovedFromCombat { object }
        | E::Transformed { object, .. }
        | E::TurnedFaceUp { object }
        | E::RevealedComponent { object, .. }
        | E::TurnUpCost { object, .. }
        | E::MorphSacrifice { object, .. }
        | E::FaceDown { object, .. }
        | E::ManifestPrevented { object }
        | E::DoorLocked { object,.. }
        | E::DoorUnlocked { object,.. }
        | E::Plotted { object }
        | E::Chose { object, .. }
        // D-113: a choice made on resolution is public.
        | E::InstructionChosen { object, .. }
        | E::NumbersRevealed{object,..}
        | E::CardNameChosen{object,..}
        | E::Regenerated { object }
        | E::BecameCopy { object, .. }
        | E::CopyEffectEnded { object }
        | E::TargetsChanged { object }
        | E::EmblemCreated { object, .. }
        | E::Identified { object, .. }
        | E::ResolutionBegan { object }
        | E::MayChosen { object, .. }
        | E::UnlessPaid { object, .. }
        // Goad (CR 701.15): about a permanent, public.
        | E::Exerted { object, .. }
        | E::AttackRequired { object, .. }
        | E::RandomDefenderChosen { object, .. }
        | E::Goaded { object, .. }
        | E::GoadEnded { object, .. } => one(object),
        E::BlockRequired { blocker,attacker,.. } => {
            one(blocker);
            one(attacker);
        }
        E::Amassed { army, .. } => army.iter_mut().for_each(&mut one),
        E::TargetsChosen { object, targets } | E::DivisionChosen { object, targets, .. } => {
            one(object);
            for t in targets {
                if let Target::Object(o) = t {
                    one(o);
                }
            }
        }
        E::AbilityRemoved { ability, .. } => one(ability),
        E::ContinuousEffectBegan {
            source,
            affected,
            about,
            ..
        } => {
            one(source);
            affected.iter_mut().for_each(&mut one);
            if let Some(a) = about {
                one(a);
            }
        }
        E::DamagePrevented { target, .. } => {
            if let DamageTarget::Object(o) = target {
                one(o);
            }
        }
        E::Replaced { source } => one(source),
        E::TextChanged { object } | E::TypeWordChanged {object,..} => one(object),
        E::AttachedToPlayer{aura,..}=>one(aura),
        E::Attached { aura, to } => {
            one(aura);
            one(to);
        }
        E::Triggered { source, .. } => one(source),
        E::SearchBanIgnored{source,..}=>one(source),
        E::PaidToSave { at_stake, .. } => one(at_stake),
        E::ZoneCastChosen{source,..}|E::PriceChosen{source,..}=>one(source),
        E::GraveyardPlayChosen{source,card,..}=>{one(source);one(card);}
        E::LandPlayed { land, .. } => one(land),
        E::SpellCast { spell, .. } => one(spell),
        // D-103: both on the stack (public).
        E::CastWhileResolving { spell, by, .. } => {
            one(spell);
            one(by);
        }
        // D-106: the source and the objects, each as the seat may know it.
        E::DelayedCreated {
            source, objects, ..
        } => {
            one(source);
            objects.iter_mut().for_each(&mut one);
        }
        E::Resolved { spell } => one(spell),
        E::ManaAdded { source, .. } | E::ManaBundleAdded{source,..} => {
            if let Some(s) = source {
                one(s);
            }
        }
        E::AttackerDeclared { attacker, .. } => one(attacker),
        E::AttackReselected { attacker, planeswalker, battle, .. } => {
            one(attacker);
            if let Some(id) = planeswalker { one(id); }
            if let Some(id) = battle { one(id); }
        }
        // D-108: phasing is public (CR 702.26b–d; the permanents keep their ids).
        E::PhasedOut {
            objects,
            indirectly,
        } => {
            objects.iter_mut().for_each(&mut one);
            indirectly.iter_mut().for_each(&mut one);
        }
        E::PhasedIn { objects } => objects.iter_mut().for_each(&mut one),
        // D-110: mana pools are public (CR 106.4b); the spell or source paid for is on the
        // stack or the battlefield, or an ability's source wherever it works from.
        E::CarriedManaSpent { on, .. } => {
            if let Some(o) = on {
                one(o);
            }
        }
        E::EnteredAttacking {
            attacker,
            planeswalker,
            ..
        } => {
            one(attacker);
            if let Some(p) = planeswalker {
                one(p);
            }
        }
        E::BlockerDeclared { blocker, attacker } | E::EnteredBlocking { blocker, attacker } => {
            one(blocker);
            one(attacker);
        }
        E::DamageDealt { source, target, .. } => {
            one(source);
            if let DamageTarget::Object(o) = target {
                one(o);
            }
        }
        E::Tempted { bearer, .. } => bearer.iter_mut().for_each(&mut one),
        E::Revealed { cards, .. }
        | E::GraveyardOrdered { cards,.. }
        | E::LookedAt { cards, .. }
        | E::SearchFound { cards, .. }
        | E::NoLongerRevealed { cards } => cards.iter_mut().for_each(&mut one),
        E::CopiedOnStack { copy, original, .. } => {
            one(copy);
            one(original);
        }
        E::BattleProtected { battle, .. } => one(battle),
        E::AttacksBattle { attacker, battle, .. } => {
            one(attacker);
            one(battle);
        }
        E::AttacksPlaneswalker {
            attacker,
            planeswalker,
        } => {
            one(attacker);
            one(planeswalker);
        }
        E::SpellXDoubled{spell,..}=>one(spell),
        E::Voted{votes,..}=>{
            for vote in votes{
                if let crate::decision::Ballot::Permanent(id)=vote{one(id);}
            }
        }
        E::Mutated{object,spell,..}=>{one(object);one(spell);}
        E::Melded{object,partner}=>{one(object);one(partner);}
        E::MergedSeparated{old,new,..} | E::MeldSeparated{old,new,..} | E::ZoneChange { old, new, .. } | E::MovedUnseen { old, new, .. } => {
            one(old);
            one(new);
        }
        // No object in them.
        E::GameStarted { .. }
        | E::StickerSheetsRevealed { .. }
        | E::StartingPlayerChosen { .. }
        | E::ClashPositionChosen { .. }
        | E::Clashed { .. }
        | E::RandomPlayerChosen { .. }
        | E::Foraged { .. }
        | E::RandomHandLook{..}
        | E::CompanionRevealed { .. }
        | E::Shuffled { .. }
        | E::MulliganDeclared { .. }
        | E::CombatControlScheduled {..}
        | E::CombatControlChanged {..}
        | E::TurnControlScheduled {..}
        | E::TurnControlBegan{..}
        | E::TurnBegan { .. }
        | E::StepBegan { .. }
        | E::RepeatedDrawEvents { .. }
        | E::DrewFromEmptyLibrary { .. }
        | E::PriorityPassed { .. }
        | E::PlayerLeftGame { .. }
        | E::BlockDeclarationIllegal { .. }
        | E::ManaPaid { .. }
        | E::ManaConverted { .. }
        | E::ManaEmptied { .. }
        // D-110: an ability of a card, nothing hidden.
        | E::ManaCarries { .. }
        | E::LifeChanged { .. }
        | E::SpeedIncreased{..}
        | E::TookInitiative {..}
        | E::EnteredDungeonRoom {..}
        | E::EnteredUndercityRoom {..}
        | E::CompletedDungeon {..}
        | E::BecameMonarch { .. }
        | E::GotCitysBlessing { .. }
        | E::GotEnduringStory { .. }
        | E::TimeOfDayChanged { .. }
        | E::PlayerLost { .. }
        | E::GameOver { .. }
        | E::SearchedLibrary { .. }
        // D-117: whose library, by whom; no card.
        | E::SearchedLibraryOf { .. }
        | E::LookedAtLibrary { .. }
        | E::ExtraPhasesGranted { .. }
        | E::ExtraTurnsGranted { .. }
        | E::DieChosen { .. }
        | E::DieIgnored { .. }
        | E::DiceRolled { .. }
        | E::CoinFlipped { .. }
        | E::FriendsAndFoes { .. }
        | E::Investigated { .. }
        | E::Discovered { .. }
        | E::Scried { .. }
        | E::Surveilled { .. }
        | E::ManifestedDread { .. }
        | E::LibraryArranged { .. }
        | E::TokensCapped { .. }
        | E::AttackCost { .. }
        | E::BlockCost { .. }
        | E::AttackManaCost { .. }
        // Counters on a player: public (CR 122.1; nothing hidden is named).
        | E::PlayerCountersPut { .. }
        | E::PlayerCountersRemoved { .. }
        // D-106: a delayed ability's id, nothing hidden.
        | E::EffectEndsAt{..}
        | E::DelayedEnded { .. } => {}
    }
    e
}
