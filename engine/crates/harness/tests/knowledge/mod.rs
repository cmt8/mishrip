//! What one seat may know, kept independently of the engine's redaction:
//! where each object is, and which hidden ones the seat has been shown (CR 400.2, 402.3,
//! 701.20). Shared by `client_view.rs` (streams and views) and `client_boundary.rs` (what goes
//! over the wire).
#![allow(dead_code)]

use engine_core::client::{HIDDEN, Seat, object_ids};
use engine_core::events::Event;
use engine_core::stack::Target;
use engine_core::view::{ObjectView, PlayerView};
use engine_core::zones::Zone;
use engine_core::{GameState, ObjectId, PlayerId};
use std::collections::{BTreeMap, BTreeSet};

// CR 111.6–8, 401.2, 704.5d–e. Reconstruct the cards independently.
// Before the state check a token or spell copy may occupy a position
// in this zone, even though it is never a library card.
fn physical_library(
    st: &GameState,
    player: PlayerId,
) -> impl DoubleEndedIterator<Item = &ObjectId> {
    st.zones.libraries[player.index()].iter().filter(|id| {
        let object = st.object(**id);
        !object.is_token && !object.spell_copy
    })
}

pub struct Model {
    pub seat: Seat,
    objects: BTreeMap<ObjectId, (Zone, PlayerId)>,
    shown: BTreeSet<ObjectId>,
    /// The printed source and card named in a public choice sent to this seat.
    pub named: BTreeMap<ObjectId, (card_model::CardDefId, card_model::CardDefId)>,
    /// Identities in the most recent public reveal, independent of private looks.
    last_reveal: Vec<ObjectId>,
    /// From the public control events, independent of the live projection.
    controls_turn: Option<PlayerId>,
}

impl Model {
    pub fn new(st: &GameState, seat: Seat) -> Self {
        Model {
            seat,
            objects: st
                .objects
                .values()
                .map(|o| (o.id, (o.zone, o.owner)))
                .collect(),
            shown: BTreeSet::new(),
            named: BTreeMap::new(),
            last_reveal: Vec::new(),
            controls_turn: match seat {
                Seat::Player(p) if st.turn.controller == Some(p) => Some(st.turn.active),
                _ => None,
            },
        }
    }

    pub fn knows(&self, id: ObjectId) -> bool {
        if self.seat == Seat::Everyone {
            return true;
        }
        match self.objects.get(&id) {
            // Abilities on the stack, objects made since that aren't cards in hidden zones.
            None => true,
            Some((Zone::Library, _)) => self.shown.contains(&id),
            Some((Zone::Hand, owner)) => {
                self.seat == Seat::Player(*owner)
                    || self.controls_turn == Some(*owner)
                    || self.shown.contains(&id)
            }
            Some(_) => true,
        }
    }

    /// The objects in hidden zones the seat doesn't know now.
    pub fn unknown(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.objects.keys().copied().filter(|id| !self.knows(*id))
    }

    pub fn apply(&mut self, e: &Event) {
        match e {
            Event::GameRestarted { cards, .. } => {
                self.objects = cards
                    .iter()
                    .map(|c| (c.object, (c.zone, c.owner)))
                    .collect();
                self.named.clear();
                self.last_reveal.clear();
                self.shown.clear();
                self.controls_turn = None;
            }
            Event::TurnBegan { .. } => self.controls_turn = None,
            Event::CombatControlChanged { player, controller } => {
                self.controls_turn = controller
                    .filter(|&p| self.seat == Seat::Player(p))
                    .map(|_| *player);
            }
            Event::TurnControlBegan { player, controller }
                if self.seat == Seat::Player(*controller) =>
            {
                self.controls_turn = Some(*player)
            }
            Event::PlayerLeftGame { player }
                if self.controls_turn == Some(*player) || self.seat == Seat::Player(*player) =>
            {
                self.controls_turn = None
            }
            Event::Mutated { spell: partner, .. } | Event::Melded { partner, .. } => {
                self.objects.remove(partner);
                self.shown.remove(partner);
            }
            Event::MergedSeparated { new, owner, to, .. }
            | Event::MeldSeparated { new, owner, to, .. } => {
                self.objects.insert(*new, (*to, *owner));
            }
            Event::ZoneChange { old, new, to, .. } => {
                let owner = self.objects.remove(old).map_or(PlayerId(0), |(_, o)| o);
                self.shown.remove(old);
                self.objects.insert(*new, (*to, owner));
            }
            Event::CopiedOnStack {
                copy, controller, ..
            } => {
                self.objects.insert(*copy, (Zone::Stack, *controller));
            }
            Event::CopiedInExile { copy, player, .. }
            | Event::Prepared {
                spell: copy,
                player,
                ..
            } => {
                self.objects.insert(*copy, (Zone::Exile, *player));
            }
            Event::AbilityRemoved { ability, .. } => {
                self.objects.remove(ability);
            }
            Event::TokenCreated {
                object, controller, ..
            } => {
                self.objects
                    .insert(*object, (Zone::Battlefield, *controller));
            }
            Event::Revealed { cards, .. } => {
                self.shown.extend(cards.iter().copied());
                self.last_reveal.clone_from(cards);
            }
            // CR 701.20a, 402.3: a reveal or look in a hand is over; only the owner can tell
            // those cards apart from the rest of the hand.
            Event::NoLongerRevealed { cards } => {
                for c in cards {
                    self.shown.remove(c);
                }
            }
            Event::LookedAt { player, cards }
                if self.seat == Seat::Player(*player) || self.controls_turn == Some(*player) =>
            {
                self.shown.extend(cards.iter().copied())
            }
            // CR 701.23a: the searcher looked through the library and knows what it found.
            Event::SearchFound { player, cards }
                if self.seat == Seat::Player(*player) || self.controls_turn == Some(*player) =>
            {
                self.shown.extend(cards.iter().copied())
            }
            // CR 701.20d: shuffled or otherwise reordered (put on the top or the bottom).
            Event::Shuffled { player } | Event::LibraryArranged { player, .. } => {
                let lib: Vec<ObjectId> = self
                    .objects
                    .iter()
                    .filter(|(_, (z, o))| *z == Zone::Library && o == player)
                    .map(|(id, _)| *id)
                    .collect();
                for id in lib {
                    self.shown.remove(&id);
                }
            }
            _ => {}
        }
    }

    /// Check what the seat was told of the engine event `truth`, then learn it.
    pub fn check(&mut self, truth: &Event, told: &[Event]) {
        if let Event::Revealed { cards, .. } = truth
            && !cards.is_empty()
            && cards
                .iter()
                .all(|id| matches!(self.objects.get(id), Some((Zone::Library, _))))
        {
            assert!(told.contains(truth), "{:?} missed {truth:?}", self.seat);
        }
        let before: Vec<(ObjectId, bool)> = told
            .iter()
            .flat_map(object_ids)
            .map(|id| (id, id == HIDDEN || self.knows(id)))
            .collect();
        self.apply(truth);
        for e in told {
            if let Event::Chose {
                object,
                chosen: card_model::Chosen::CardName { source, card, .. },
                ..
            } = e
            {
                assert_eq!(e, truth);
                self.named.insert(*object, (*source, *card));
            }
            match e {
                Event::Identified { object, .. } => {
                    assert!(self.knows(*object), "{:?} told {e:?}", self.seat)
                }
                Event::MergedSeparated { old, new, .. }
                | Event::MeldSeparated { old, new, .. }
                | Event::ZoneChange { old, new, .. }
                | Event::MovedUnseen { old, new, .. } => {
                    let old_ok = *old == HIDDEN || before.iter().any(|(id, k)| id == old && *k);
                    assert!(old_ok, "{:?} told {e:?} for {truth:?}", self.seat);
                    assert!(
                        *new == HIDDEN || self.knows(*new),
                        "{:?} told {e:?} for {truth:?}",
                        self.seat
                    );
                }
                _ => {
                    for id in object_ids(e) {
                        let ok = id == HIDDEN
                            || before.iter().any(|(i, k)| *i == id && *k)
                            || self.knows(id);
                        assert!(ok, "{:?} told {e:?} for {truth:?}", self.seat);
                    }
                }
            }
        }
    }

    /// Every object `v` (this seat's view) names is one the seat's events have made known,
    /// but for the pending decision and what it shows the seat deciding, and a library's
    /// top card a rule lets the seat see (CR 401.5). Also: what each kind of seat gets.
    pub fn check_view(&self, st: &GameState, v: &PlayerView) {
        // Reconstruct the public pile independently from the spell
        // and the library. Require every nondeciding seat to have learned
        // each identity from events before seeing it in a view.
        use engine_core::ChoiceKind;
        let mut library = Vec::new();
        // CR 701.20a. An opponent's offer keeps exactly the announced top
        // card visible. A public search can instead name a card farther down.
        if let Some(d) = &st.pending
            && let Some(engine_core::frames::Frame::Resolve(f)) = st.frames.last()
        {
            use engine_core::frames::Work;
            let public = match (&d.kind, f.work.last()) {
                (ChoiceKind::MayAbility, Some(Work::OfferTopForDamage { card, .. }))
                | (
                    ChoiceKind::PayUnlessCost,
                    Some(Work::OfferExileByLife {
                        revealed: Some(card),
                        ..
                    }),
                ) => {
                    assert_eq!(physical_library(st, f.controller).next_back(), Some(card));
                    Some(*card)
                }
                (
                    ChoiceKind::ChooseTopDestination,
                    Some(Work::FoundDestination {
                        card,
                        revealed: true,
                        ..
                    }),
                ) => {
                    assert!(d.options.iter().all(|o| matches!(o,
                        engine_core::OptionDesc::LibraryCard { card: id, .. } if id == card)));
                    Some(*card)
                }
                _ => None,
            };
            if let Some(id) = public {
                assert_eq!(self.last_reveal, [id]);
                assert!(self.shown.contains(&id));
                assert_eq!(self.objects.get(&id), Some(&(Zone::Library, f.controller)));
                library.push(id);
            }
        }
        // CR 701.20a. A dig can be public even when another player chooses
        // the cards. Rebuild the group from the actual library, then require
        // that the event stream told this seat exactly those identities.
        if let Some(d) = st.pending.as_ref()
            && let Some(engine_core::frames::Frame::Resolve(f)) = st.frames.last()
            && let Some(engine_core::frames::Work::Dig {
                player,
                chooser,
                n,
                spec,
                ..
            }) = f.work.last()
            && spec.reveal
            && (d.kind == ChoiceKind::ChooseCards
                || (d.kind == ChoiceKind::ChoosePlayer
                    && player == chooser
                    && d.player == *player
                    && matches!(spec.take, card_model::Take::OpponentPicksOne(_))))
        {
            let cards = physical_library(st, *player)
                .rev()
                .take(*n as usize)
                .copied()
                .collect::<Vec<_>>();
            assert_eq!(
                self.last_reveal, cards,
                "public dig without a matching reveal"
            );
            assert!(cards.iter().all(|id| self.shown.contains(id)));
            library.extend(cards);
        }
        // Only this clash's two actual top cards can be
        // public, and each one needs a corresponding reveal event.
        if st
            .pending
            .as_ref()
            .is_some_and(|d| matches!(d.kind, ChoiceKind::ClashBottom { .. }))
            && let Some(engine_core::frames::Frame::Resolve(f)) = st.frames.last()
            && let Some(engine_core::frames::Work::Clash { opponent, .. }) = f.work.last()
        {
            for p in [f.controller, *opponent] {
                if let Some(&id) = physical_library(st, p).next_back() {
                    assert!(self.shown.contains(&id), "clash without a public reveal");
                    library.push(id);
                }
            }
        }
        // Resolve the actual printed instruction, including
        // the body of an activated or triggered ability. A new library
        // top exposed after a move is not part of the earlier reveal.
        if st.pending.as_ref().is_some_and(|d| {
            matches!(
                d.kind,
                ChoiceKind::ChoosePlayer
                    | ChoiceKind::SeparatePiles
                    | ChoiceKind::TakePile
                    | ChoiceKind::OrderGraveyard
                    | ChoiceKind::OrderBottom
            )
        }) && let Some(engine_core::frames::Frame::Resolve(f)) = st.frames.last()
            && let Some(engine_core::frames::Work::Piles { .. }) = f.work.last()
            && let Some(item) = st.stack.last()
        {
            use card_model::{AbilityDef, Amount, Body, Effect};
            let body = match item.kind {
                engine_core::stack::StackKind::Spell => {
                    st.card_def(item.id).abilities.iter().find_map(|a| {
                        if let AbilityDef::Spell(body) = a {
                            Some(body)
                        } else {
                            None
                        }
                    })
                }
                engine_core::stack::StackKind::Ability { ability, .. } => {
                    match st.catalog.ability(ability) {
                        AbilityDef::Activated { body, .. } | AbilityDef::Triggered { body, .. } => {
                            Some(body)
                        }
                        _ => None,
                    }
                }
            };
            if let Some(Body::Effect(mode)) = body {
                let count = match &mode.effect {
                    Effect::RevealPiles(n)
                    | Effect::DivideRevealed {
                        count: Amount::Fixed(n),
                        ..
                    } => Some(*n as usize),
                    Effect::DivideRevealed {
                        count: Amount::Domain,
                        ..
                    } => {
                        let mut types = BTreeSet::new();
                        for &id in &st.zones.battlefield {
                            let c = engine_core::layers::chars(st, id);
                            if c.controller == item.controller && c.is(card_model::CardType::Land) {
                                types.extend(c.land_types.iter().copied());
                            }
                        }
                        Some(types.len())
                    }
                    _ => None,
                };
                if let Some(n) = count {
                    let mut top: Vec<_> = physical_library(st, item.controller)
                        .rev()
                        .take(n)
                        .copied()
                        .collect();
                    top.sort_by_key(|id| (&st.card_def(*id).name, *id));
                    assert_eq!(
                        self.last_reveal, top,
                        "public piles without a matching reveal"
                    );
                    assert!(top.iter().all(|id| self.shown.contains(id)));
                    library.extend(top);
                }
            }
        }
        // A *reveal* from a library stays public during the
        // offer to cast. A private look does not. Require evidence
        // for every card at this seat, independent of the view and
        // the subset the acting player can cast. A nested cast may
        // already have removed some of the revealed objects.
        for frame in &st.frames {
            use card_model::LibraryCast;
            use engine_core::frames::{Frame, Work};
            let Frame::Resolve(f) = frame else { continue };
            let ([
                ..,
                Work::FinishLibraryCast { kind, cards },
                Work::PlayNow { .. },
            ]
            | [.., Work::FinishLibraryCast { kind, cards }]) = f.work.as_slice()
            else {
                continue;
            };
            match kind {
                LibraryCast::Look { .. }
                | LibraryCast::LookTop
                | LibraryCast::InstantOrSorceryByPower { .. }
                | LibraryCast::CountedLook { .. } => continue,
                LibraryCast::EqualTrigger
                | LibraryCast::BelowTrigger
                | LibraryCast::SharedType
                | LibraryCast::OddOrDraw => {
                    assert_eq!(cards.len(), 1);
                    if matches!(f.work.last(), Some(Work::PlayNow { .. })) {
                        assert_eq!(cards, &self.last_reveal);
                        assert_eq!(
                            cards.first(),
                            physical_library(st, f.controller).next_back()
                        );
                    }
                }
                LibraryCast::Ripple(n) => assert!(cards.len() <= *n as usize),
                LibraryCast::UpToTrigger => {}
            }
            for &id in cards {
                if st.objects.get(&id).is_some_and(|o| o.zone == Zone::Library) {
                    assert_eq!(self.objects.get(&id), Some(&(Zone::Library, f.controller)));
                    assert!(
                        self.shown.contains(&id),
                        "library cast without a public reveal"
                    );
                    library.push(id);
                }
            }
        }
        // The lands remain public as their destinations
        // are assigned. Check the actual reveal at every seat,
        // independently of the private search and eligible subset.
        if let Some(d) = st.pending.as_ref()
            && d.kind == ChoiceKind::ChooseCards
            && let Some(engine_core::frames::Frame::Resolve(f)) = st.frames.last()
            && let Some(engine_core::frames::Work::Piles { cards, .. }) = f.work.last()
        {
            assert_eq!(cards, &self.last_reveal);
            assert!(cards.len() >= 2 && d.options.len() >= 2);
            assert!(d.options.iter().all(|o|matches!(o,engine_core::OptionDesc::Card{card} if self.last_reveal.contains(card))));
            for &id in &self.last_reveal {
                assert!(self.shown.contains(&id));
                assert_eq!(self.objects.get(&id), Some(&(Zone::Library, f.controller)));
                library.push(id);
            }
        }
        // The separator's private look does not authorize the
        // other seats to see either pile. Only the subsequent public
        // event can expose the exact face-up subset, in its public order.
        if let Some(d) = st.pending.as_ref()
            && matches!(
                d.kind,
                ChoiceKind::ChoosePlayer
                    | ChoiceKind::ChoosePileForHand { .. }
                    | ChoiceKind::OrderGraveyard
            )
            && let Some(engine_core::frames::Frame::Resolve(f)) = st.frames.last()
            && let Some(engine_core::frames::Work::PrivatePiles { cards, face_up, .. }) =
                f.work.last()
        {
            let mut top: Vec<_> = physical_library(st, f.controller)
                .rev()
                .take(cards.len())
                .copied()
                .collect();
            top.sort_by_key(|id| (&st.card_def(*id).name, *id));
            assert_eq!(&top, cards);
            if !face_up.is_empty() {
                assert_eq!(
                    &self.last_reveal, face_up,
                    "face-up pile without its public reveal"
                );
                assert!(self.last_reveal.iter().all(|id| self.shown.contains(id)
                    && self.objects.get(id) == Some(&(Zone::Library, f.controller))));
                top.retain(|id| self.last_reveal.contains(id));
                assert_eq!(top, self.last_reveal);
                library.extend(top);
            }
            if let ChoiceKind::ChoosePileForHand { recipient } = d.kind {
                assert_eq!(recipient, f.controller);
                assert_eq!(
                    d.options,
                    [
                        engine_core::OptionDesc::Pile {
                            cards: face_up.clone()
                        },
                        engine_core::OptionDesc::FaceDownPile {
                            count: cards.len() - face_up.len()
                        },
                    ]
                );
            }
        }
        // A completed two-card search on an entry trigger
        // becomes public before the opponent is chosen. The private
        // first pick never authorizes a view. The options may be
        // sorted by name independently of the order of the reveal.
        if let Some(d) = st.pending.as_ref()
            && matches!(
                d.kind,
                ChoiceKind::ChoosePlayer | ChoiceKind::ChooseFound { to_hand: true }
            )
            && let Some(so) = st.stack.last()
            && let engine_core::stack::StackKind::Ability {
                ability,
                triggered: true,
                ..
            } = so.kind
            && matches!(
                st.catalog.ability(ability),
                card_model::AbilityDef::Triggered {
                    body: card_model::Body::Effect(card_model::Mode {
                        effect: card_model::Effect::ChooseCards {
                            selection: Some(card_model::CardSelectionRule::DividePair),
                            reveal: true,
                            ..
                        },
                        ..
                    }),
                    ..
                }
            )
        {
            assert_eq!(self.last_reveal.len(), 2);
            assert_ne!(self.last_reveal[0], self.last_reveal[1]);
            for &id in &self.last_reveal {
                assert!(self.shown.contains(&id));
                assert_eq!(self.objects.get(&id), Some(&(Zone::Library, so.controller)));
                if d.kind != ChoiceKind::ChoosePlayer {
                    assert!(
                        d.options
                            .contains(&engine_core::OptionDesc::Card { card: id })
                    );
                }
                library.push(id);
            }
        }
        // Demand a public reveal, even for the searcher. Neither a
        // private SearchFound nor the pending options authorize this view.
        if let Some(d) = st.pending.as_ref()
            && matches!(
                d.kind,
                ChoiceKind::ChoosePlayer
                    | ChoiceKind::ChooseFound { .. }
                    | ChoiceKind::OrderGraveyard
            )
            && let Some(spell) = st.stack.last()
            && !spell.is_ability()
            && st.card_def(spell.id).abilities.iter().any(|a| {
                let card_model::AbilityDef::Spell(card_model::Body::Effect(mode)) = a else {
                    return false;
                };
                match &mode.effect {
                    card_model::Effect::DivideSearch { .. } => d.kind != ChoiceKind::ChoosePlayer,
                    card_model::Effect::ChooseCards {
                        selection:
                            Some(
                                card_model::CardSelectionRule::DivideDistinct(_)
                                | card_model::CardSelectionRule::DivideDistinctLands(_),
                            ),
                        ..
                    } => true,
                    _ => false,
                }
            })
        {
            library.extend(self.last_reveal.iter().copied().filter(|id| {
                self.shown.contains(id)
                    && self.objects.get(id) == Some(&(Zone::Library, spell.controller))
            }));
        }
        self.check_view_with_public_library(st, v, &library);
    }

    /// Independently supply the cards a resolving instruction
    /// keeps revealed. The event stream must have exposed each one.
    pub fn check_view_with_public_library(
        &self,
        st: &GameState,
        v: &PlayerView,
        library: &[ObjectId],
    ) {
        for &id in library {
            assert_eq!(st.object(id).zone, Zone::Library);
            assert!(self.knows(id));
        }
        let seat = self.seat;
        assert_eq!(v.seat, seat);
        // CR 724.4. Turn and search control can expose separate hands.
        assert_eq!(v.turn_controller, st.turn.controller);
        assert_eq!(v.deciding_for, st.turn.deciding_for);
        let search = st.pending.as_ref().and_then(|d| match d.kind {
            engine_core::ChoiceKind::ControlledSearch { owner }
            | engine_core::ChoiceKind::GrantSearch { owner, .. } => Some((d.player, owner)),
            _ => None,
        });
        let search_owner = search.and_then(|(who, owner)| {
            (seat == Seat::Player(who)
                || matches!(seat,Seat::Player(p) if st.turn.deciding_for==Some(p)))
            .then_some(owner)
        });
        let controls: Vec<_> = self.controls_turn.into_iter().chain(search_owner).collect();
        let mut named: Vec<ObjectId> = Vec::new();
        let objects = |list: &[ObjectView], named: &mut Vec<ObjectId>| {
            for o in list {
                named.push(o.id);
                named.extend(o.attached_to);
                let obj = st.object(o.id);
                assert_eq!(o.face_down, obj.face_down);
                if let Some(how) = obj.face_down {
                    // CR 708.5. A public object doesn't give its
                    // owner's seat a right to inspect the printing.
                    let controller = if obj.zone == Zone::PhasedOut {
                        obj.last_controller
                    } else {
                        engine_core::layers::controller_of(st, o.id)
                    };
                    let can_see = seat == Seat::Everyone
                        || match how {
                            card_model::FaceDown::Exiled | card_model::FaceDown::Hideaway => {
                                matches!(seat,Seat::Player(p) if engine_core::testing::exile_viewers(st,o.id).contains(&p))
                                    || controls.iter().any(|q| {
                                        engine_core::testing::exile_viewers(st, o.id).contains(q)
                                    })
                            }
                            _ => {
                                st.is_over()
                                    || seat == Seat::Player(controller)
                                    || controls.contains(&controller)
                            }
                        };
                    assert_eq!(o.underneath, can_see.then_some(obj.card));
                    assert_eq!(o.card, how.card());
                    assert!(o.printed.is_none());
                } else {
                    assert!(o.underneath.is_none());
                }
            }
        };
        objects(&v.battlefield, &mut named);
        objects(&v.phased_out, &mut named);
        objects(&v.exile, &mut named);
        objects(&v.command, &mut named);
        objects(&v.hand, &mut named);
        for p in &v.players {
            objects(&p.graveyard, &mut named);
            named.extend(p.emblems.iter().map(|e| e.id));
            let all = seat == Seat::Everyone;
            assert_eq!(
                p.hand.is_some(),
                all || controls.contains(&p.id)
                    || p.rules.contains(&card_model::PlayerRule::HandRevealed),
                "{seat:?}: a whole other hand requires control or a public rule"
            );
            assert_eq!(p.library.is_some(), all, "{seat:?}: and every library");
            if let Some(h) = &p.hand {
                if p.rules.contains(&card_model::PlayerRule::HandRevealed) {
                    assert!(
                        h.iter().all(|c| self.knows(c.id)),
                        "public hand must follow reveal events"
                    );
                }
                assert_eq!(
                    h.iter().map(|o| o.id).collect::<Vec<_>>(),
                    st.zones.hands[p.id.index()]
                );
            }
            assert_eq!(
                p.library_size,
                physical_library(st, p.id).count(),
                "{seat:?}: library size counts only cards"
            );
            if let Some(l) = &p.library {
                assert_eq!(
                    l.iter().map(|o| o.id).collect::<Vec<_>>(),
                    physical_library(st, p.id).copied().collect::<Vec<_>>()
                );
            }
            if let Some(top) = &p.library_top
                && seat != Seat::Everyone
                && seat != Seat::Player(p.id)
            {
                assert!(
                    p.rules.contains(&card_model::PlayerRule::TopCardRevealed)
                        || (controls.contains(&p.id)
                            && p.rules.contains(&card_model::PlayerRule::LookAtTopCard)),
                    "{seat:?} sees {:?}'s top card {}",
                    p.id,
                    top.name
                );
            }
        }
        for s in &v.stack {
            if let Some(obj) = st.objects.get(&s.id) {
                assert_eq!(s.face_down, obj.face_down);
                if let Some(how) = obj.face_down {
                    let can_see = seat == Seat::Everyone
                        || seat == Seat::Player(s.controller)
                        || controls.contains(&s.controller)
                        || st.is_over();
                    assert_eq!(s.underneath, can_see.then_some(obj.card));
                    assert_eq!(s.card, how.card());
                    assert!(s.ability.is_none() && s.optional.is_none());
                }
            }
            named.push(s.id);
            named.extend(s.ability_of);
            named.extend(s.about);
            if let Some(engine_core::events::DamageTarget::Object(id)) =
                s.ninjutsu_defender.or(s.sneak_defender)
            {
                named.push(id);
            }
            named.extend(s.targets.iter().filter_map(|t| match t {
                Target::Object(o) => Some(*o),
                Target::Player(_) => None,
            }));
        }
        for c in v.combat.iter().flat_map(|c| &c.attackers) {
            named.push(c.attacker);
            named.extend(c.blockers.iter().copied());
            named.extend(c.planeswalker);
        }
        named.extend(v.lasting.iter().filter_map(|l| l.about));
        for id in named {
            assert!(
                self.knows(id),
                "{seat:?}'s view names {id:?}, which it may not know"
            );
        }
        if let Seat::Player(p) = seat {
            for o in &v.hand {
                assert_eq!(st.object(o.id).owner, p, "only the viewer's own hand");
                assert_eq!(st.object(o.id).zone, Zone::Hand);
            }
        } else {
            assert!(v.hand.is_empty(), "{seat:?} has no hand");
        }
        // The decision goes to the player deciding (and to Everyone); who decides is public.
        let decider = st.pending.as_ref().map(|d| d.player);
        let gets = match seat {
            Seat::Player(p) => decider == Some(p),
            Seat::Spectator => false,
            Seat::Everyone => decider.is_some(),
        };
        assert_eq!(v.decision.is_some(), gets, "{seat:?}");
        if !gets {
            // CR 602.2a, 701.20a. Even a spectator must see exactly
            // the hand cards each activation or splice still reveals.
            let mut public = BTreeSet::new();
            // CR 103.6b. The reveal and trigger must both exist.
            if st.turn.turn_number == 0 {
                for d in &st.delayed {
                    if self
                        .objects
                        .get(&d.source)
                        .is_some_and(|x| x.0 == Zone::Hand)
                        && st.catalog.get(d.source_card).abilities.iter().any(|a| {
                            matches!(a,card_model::AbilityDef::RevealOpening{trigger}
                            if d.ability==card_model::AbilityId::granted(d.source_card,*trigger))
                        })
                    {
                        assert!(self.shown.contains(&d.source), "missing opening reveal");
                        public.insert(d.source);
                    }
                }
            }
            for so in &st.stack {
                // A copy inherits the payment, but the original
                // spell alone keeps the card revealed (CR 701.20a).
                if let Some(payment) = so.revealed_payment.as_deref()
                    && payment.casting == so.id
                    && st
                        .objects
                        .get(&payment.card)
                        .is_some_and(|o| o.zone == Zone::Hand)
                {
                    assert!(self.knows(payment.card), "unannounced additional cost");
                    public.insert(payment.card);
                }
                for &(card, id) in &so.spliced {
                    if let Some(id) = id
                        && let Some(o) = st.objects.get(&id)
                        && o.zone == Zone::Hand
                    {
                        assert!(self.knows(id));
                        assert_eq!(card, o.card);
                        public.insert(id);
                    }
                }
                if let engine_core::stack::StackKind::Ability {
                    source, ability, ..
                } = so.kind
                    && matches!(
                        st.catalog.ability(ability),
                        card_model::AbilityDef::Activated {
                            from: card_model::ActivationZone::Hand
                                | card_model::ActivationZone::HandOrCommand,
                            ..
                        } | card_model::AbilityDef::Triggered {
                            when: card_model::Trigger::Miracle,
                            ..
                        }
                    )
                    && (so.reveals_hand_source
                        || so.ninjutsu.is_some_and(|n| n.activation == so.id))
                    && st
                        .objects
                        .get(&source)
                        .is_some_and(|o| o.zone == Zone::Hand)
                {
                    assert!(self.knows(source));
                    public.insert(source);
                }
            }
            // Miracle stays public during APNAP ordering too. A
            // revealed card must have been announced to this seat by events.
            let mut waiting = |t: &engine_core::triggers::PendingTrigger| {
                if t.ability.granted
                    && matches!(
                        st.catalog.ability(t.ability),
                        card_model::AbilityDef::Triggered {
                            when: card_model::Trigger::Miracle,
                            ..
                        }
                    )
                    && st
                        .objects
                        .get(&t.source)
                        .is_some_and(|o| o.zone == Zone::Hand)
                {
                    assert!(self.knows(t.source));
                    public.insert(t.source);
                }
            };
            for t in &st.pending_triggers {
                waiting(t);
            }
            for frame in &st.frames {
                if let engine_core::frames::Frame::PutTriggers(next) = frame {
                    for t in next.holding.iter().chain(&next.asking).chain(&next.ready) {
                        waiting(t);
                    }
                }
            }
            public.extend(library.iter().copied());
            // The original actor may see the cards of their choice even
            // though they cannot submit it. Keep checking exact membership.
            if let Seat::Player(p) = seat
                && st.turn.deciding_for == Some(p)
            {
                use engine_core::OptionDesc::*;
                let d = st.pending.as_ref().unwrap();
                assert_eq!(st.turn.controller, Some(d.player));
                assert_eq!(st.turn.active, p);
                let cards = d.options.iter().filter_map(|o| match o {
                    Card { card }
                    | PlayLand { card }
                    | CastSpell { card }
                    | Foretell { card }
                    | Plot { card, .. }
                    | Suspend { card, .. }
                    | LimitedCast { card, .. }
                    | ZoneCast { card, .. }
                    | GraveyardPlay { card, .. }
                    | CastJumpStart { card, .. }
                    | CastRetrace { card, .. }
                    | CastWith { card, .. } => Some(*card),
                    _ => None,
                });
                let shown = match st.frames.last() {
                    Some(engine_core::frames::Frame::Resolve(f)) => f.shown(st),
                    _ => Vec::new(),
                };
                public.extend(cards.chain(shown).filter(|id| {
                    self.objects.get(id).is_some_and(|&(zone, owner)| {
                        zone == Zone::Library || zone == Zone::Hand && owner != p
                    })
                }));
                if let Some(owner) = search_owner {
                    public.extend(&st.zones.hands[owner.index()]);
                }
            }
            if let Some((_, owner)) = search
                && (seat == Seat::Player(owner) || search_owner == Some(owner))
            {
                // Compute the entitled portion independently of the view.
                let limited = engine_core::players::in_force(st).iter().any(|r| {
                    r.about(owner) && matches!(r.rule, card_model::PlayerRule::SearchTopFour)
                });
                let cards = physical_library(st, owner);
                public.extend(
                    cards
                        .rev()
                        .take(if limited { 4 } else { usize::MAX })
                        .copied(),
                );
            }
            assert_eq!(
                v.revealed.len(),
                public.len(),
                "{seat:?} at {:?}, expected {public:?}, got {:?}, stack {:?}",
                st.pending.as_ref().map(|d| d.kind),
                v.revealed
                    .iter()
                    .map(|o| (o.id, st.object(o.id).zone, &st.card_def(o.id).name))
                    .collect::<Vec<_>>(),
                st.stack
                    .iter()
                    .map(|so| (so.id, &so.kind, so.reveals_hand_source))
                    .collect::<Vec<_>>()
            );
            for o in &v.revealed {
                assert!(public.remove(&o.id), "{seat:?} sees an unrevealed card");
                assert_eq!(o.card, st.object(o.id).card);
            }
            assert!(
                v.declaration.is_empty(),
                "{seat:?} sees no one's plan of attack"
            );
        }
        // The preview names only objects every seat may know (creatures on the battlefield,
        // players, planeswalkers).
        for a in &v.declaration {
            assert!(self.knows(a.creature));
        }
        assert_eq!(v.viewer().is_some(), matches!(seat, Seat::Player(_)));
        assert_eq!(
            v.waiting,
            st.pending.as_ref().map(|d| {
                let mut kind = d.kind;
                if !gets && let engine_core::ChoiceKind::GrantSearch { card, .. } = &mut kind {
                    *card = HIDDEN;
                }
                (d.player, kind)
            })
        );
        assert_eq!(v.decision_count, st.decision_count);
        assert_eq!(v.result, st.result);
    }
}
