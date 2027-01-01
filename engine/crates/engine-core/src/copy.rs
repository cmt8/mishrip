//! Copies (CR 707 (2026-11-06)). Text: docs/rules-notes/707-copies.md.
//!
//! An object's **copiable values** (CR 707.2) are the printed values of one card (or token
//! definition, or face) plus the exceptions of the copy effects that made them (CR 707.9).
//! An object that is a copy carries them in [`GameObject::copy`]: layer 1a (CR 613.2a) is
//! "start from these instead of the printed card" — [`base`] is where the layer walk and
//! [`crate::layers::chars`] begin. The values are fixed when the copy effect begins: a
//! later change to the original doesn't change the copy (CR 707.2b), and a copy of the
//! copy copies them, exceptions included (CR 707.3, 707.9a–b). Everything that is not a
//! copiable value — counters, status, Auras, other effects, being a commander — is not
//! copied, because it isn't part of them.
//!
//! An ability of a copy is named by where its text is written (`AbilityId`): the copied
//! card's abilities are that card's ids; one an exception adds ("except it has this
//! ability") is an entry of the `granted` list of the card the copy effect is written on.

use crate::ids::{ObjectId, PlayerId};
use crate::layers::Characteristics;
use crate::objects::GameObject;
use crate::state::GameState;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AbilityId, BasicLandType, CardCatalog, CardDef, CardDefId, ContinuousEffect,
    CopyExcept, Supertype,
};
use serde::{Deserialize, Serialize};

/// The source of a token's own "enters …" replacement effects (a token that's a copy has
/// the copied text's, CR 707.5) while it is entering: it isn't an object yet (D-073).
pub const ENTERING_TOKEN: ObjectId = ObjectId(u32::MAX);

/// One exception of a copy effect (CR 707.9), with the card the copy effect is written on
/// (an ability it adds is named by that card).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exception {
    pub card: CardDefId,
    pub what: CopyExcept,
}

/// CR 707.2: copiable values — the printed values of `card`, as modified by the exceptions
/// of the copy effects that made them, in the order they were made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Copiable {
    pub card: CardDefId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<Exception>,
    /// CR 707.9a. Abilities carried forward by "except it has this
    /// ability", including repeated instances when copying itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<AbilityId>,
    /// The copy is double-faced (CR 707.8a: a token copy of a double-faced permanent has
    /// both faces): its values are those of the face its object has up — of the card
    /// `card` is a face of — each with the exceptions.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub faces: bool,
    /// CR 202.3b–c. This is the permanent's own face with an
    /// as-enters update, not a copy of another object's values.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub native: bool,
}

fn soulbond_entry(ability: &AbilityDef) -> bool {
    matches!(
        ability,
        AbilityDef::Triggered {
            intervening_if: Some(card_model::Condition::CanPair),
            ..
        }
    )
}

impl Copiable {
    /// CR 707.9a. The grants used by copy exceptions retain the
    /// card on which the corresponding copy effect was written.
    pub(crate) fn added_abilities(&self) -> impl Iterator<Item = AbilityId> + '_ {
        self.except.iter().flat_map(|exception| {
            let indices = match &exception.what {
                CopyExcept::HasAbilities(slots) => slots.as_slice(),
                _ => &[],
            };
            indices
                .iter()
                .map(move |&slot| AbilityId::granted(exception.card, slot))
        })
    }

    /// CR 707.9b, 731.2a. Apply removals to the abilities already
    /// carried over from lower components of a merged permanent.
    /// A later merge may add new instances.
    pub(crate) fn with_token_exceptions(
        mut self,
        catalog: &CardCatalog,
        card: CardDefId,
        except: &[CopyExcept],
    ) -> Self {
        if except.contains(&CopyExcept::RemoveSoulbond) {
            self.retained
                .retain(|&id| !soulbond_entry(catalog.ability(id)));
        }
        self.with(card, except)
    }

    /// These values with more exceptions, written on `card` (CR 707.9b: the final values
    /// become the copy's copiable values).
    pub fn with(mut self, card: CardDefId, except: &[CopyExcept]) -> Self {
        self.except.extend(except.iter().map(|what| Exception {
            card,
            what: what.clone(),
        }));
        self
    }
}

/// CR 613.2a, 731.2a. A copy effect hides all earlier components.
/// Later merges add abilities outside that copied block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Span {
    above: usize,
    below: usize,
    /// CR 607.5. The effect that granted a self-linked trigger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grant: Option<ObjectId>,
}

impl Span {
    fn extend(&mut self, above: bool) {
        if above {
            self.above += 1
        } else {
            self.below += 1
        }
    }
}

/// An immediate copy instruction. The existing cleanup map
/// handles copies with a shared end-of-turn deadline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyEnd {
    Ordinary { until_end_of_turn: bool },
    NextTurn(PlayerId),
}

/// CR 613.2a. A prior copy and its span can resume after
/// newer copies expire, unless their own deadline passed first.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct TurnCopy {
    controller: PlayerId,
    prior: Option<alloc::boxed::Box<Copiable>>,
    span: Span,
    #[serde(default)]
    deadline: CopyDeadline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CopyDeadline {
    #[default]
    NextTurn,
    TurnedDown,
    Cleanup,
}

crate::hash::serialize_with_extensions!(TurnCopy{
    fields:[controller,prior,span],
    added:[deadline=> *deadline!=CopyDeadline::NextTurn],
});

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct CopyHistory {
    active: Span,
    /// A temporary copy expiring will restore the preceding effect.
    prior: Span,
    /// A copied mutating spell can have its own copy exceptions.
    spells: Vec<(crate::ids::CardInstanceId, Copiable)>,
    /// CR 607.1c, 607.2c. A linked creation is a fact of the
    /// object, even if its copiable values change afterward.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) created_with: Option<(ObjectId, AbilityId)>,
    #[serde(default)]
    through_turns: Vec<TurnCopy>,
}

crate::hash::serialize_with_extensions!(CopyHistory {
    fields:[active, prior, spells, created_with => created_with.is_some()],
    added:[through_turns => !through_turns.is_empty()],
});

fn carries_link(a: &AbilityDef) -> bool {
    *a == AbilityDef::token_exile_return()
        || matches!(
            a,
            AbilityDef::Triggered {
                body: card_model::Body::Effect(card_model::Mode {
                    effect: card_model::Effect::CopyPermanent {
                        what: card_model::CopyWhat::ReplacePriorTokens,
                        ..
                    },
                    ..
                }),
                ..
            }
        )
}

pub(crate) fn grants_link(catalog: &CardCatalog, values: &Copiable) -> bool {
    catalog.get(values.card).abilities.iter().any(carries_link)
        || values
            .added_abilities()
            .any(|a| carries_link(catalog.ability(a)))
        || values
            .retained
            .iter()
            .any(|&a| carries_link(catalog.ability(a)))
}

impl CopyHistory {
    pub(crate) fn remember_until_turn(
        &mut self,
        controller: PlayerId,
        prior: Option<alloc::boxed::Box<Copiable>>,
    ) {
        self.remember_copy(controller, prior, CopyDeadline::NextTurn);
    }

    pub(crate) fn remember_copy(
        &mut self,
        controller: PlayerId,
        prior: Option<alloc::boxed::Box<Copiable>>,
        deadline: CopyDeadline,
    ) {
        // Consecutive effects with the same deadline expire together.
        if self.through_turns.last().is_none_or(|c| {
            c.deadline != deadline
                || (deadline == CopyDeadline::NextTurn && c.controller != controller)
        }) {
            self.through_turns.push(TurnCopy {
                controller,
                prior,
                span: self.active,
                deadline,
            });
        }
    }

    pub(crate) fn tracks_cleanup(&self) -> bool {
        self.through_turns
            .iter()
            .any(|c| c.deadline != CopyDeadline::NextTurn)
    }

    /// An older end-of-turn effect could still be active if the
    /// creature turns down before cleanup. Preserve its own span.
    pub(crate) fn lift_cleanup(
        &mut self,
        controller: PlayerId,
        prior: Option<alloc::boxed::Box<Copiable>>,
    ) {
        self.through_turns.push(TurnCopy {
            controller,
            prior,
            span: core::mem::take(&mut self.prior),
            deadline: CopyDeadline::Cleanup,
        });
    }

    pub(crate) fn supersede_turn_copies(&mut self) {
        self.through_turns.clear();
    }

    pub(crate) fn expires(&self, ending: &[PlayerId]) -> bool {
        self.through_turns
            .iter()
            .any(|c| c.deadline == CopyDeadline::NextTurn && ending.contains(&c.controller))
    }

    /// CR 611.2a. If only a hidden layer expires, the next layer
    /// above it inherits its predecessor. Visit newest layers first.
    pub(crate) fn expire(
        &mut self,
        ending: &[PlayerId],
        current: &mut Option<alloc::boxed::Box<Copiable>>,
    ) -> bool {
        self.expire_at(CopyDeadline::NextTurn, ending, current)
    }

    pub(crate) fn expire_at(
        &mut self,
        deadline: CopyDeadline,
        ending: &[PlayerId],
        current: &mut Option<alloc::boxed::Box<Copiable>>,
    ) -> bool {
        let mut changed = false;
        for i in (0..self.through_turns.len()).rev() {
            let copy = &self.through_turns[i];
            if copy.deadline != deadline
                || (deadline == CopyDeadline::NextTurn && !ending.contains(&copy.controller))
            {
                continue;
            }
            let expired = self.through_turns.remove(i);
            if let Some(next) = self.through_turns.get_mut(i) {
                next.prior = expired.prior;
                next.span = expired.span;
            } else {
                *current = expired.prior;
                self.active = expired.span;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn start_copy(&mut self, save: bool, grant: Option<ObjectId>) {
        if save {
            self.prior = self.active;
        }
        self.active = Span {
            grant,
            ..Span::default()
        };
    }

    pub(crate) fn cleanup(&mut self) {
        self.active = core::mem::take(&mut self.prior);
    }
}

/// CR 702.140c, 731.2. Append a spell to one of the two outer ends,
/// retaining the permanent's identity and all noncomponent status.
pub(crate) fn merge(o: &mut GameObject, spell: GameObject, above: bool, restore_copy: bool) {
    let incoming = crate::objects::MergedPart::of(&spell);
    // CR 123.5b. Both sets of stickers apply to the merged object.
    if !spell.name_stickers.is_empty() {
        o.name_stickers.extend(spell.name_stickers);
        o.name_stickers.sort_by_key(|s| s.timestamp);
    }
    if o.copy.is_some() || spell.copy.is_some() || restore_copy {
        let history = o.copy_history.get_or_insert_default();
        if o.copy.is_some() {
            history.active.extend(above);
        }
        for hidden in &mut history.through_turns {
            if hidden.prior.is_some() {
                hidden.span.extend(above);
            }
        }
        if restore_copy {
            history.prior.extend(above);
        }
        if let Some(values) = spell.copy {
            history.spells.push((incoming.instance, *values));
        }
    }
    if above {
        o.merged.insert(0, crate::objects::MergedPart::of(o));
        o.card_instance = incoming.instance;
        o.card = incoming.card;
        o.is_token = incoming.is_token;
        o.face = incoming.face;
        o.face_down = incoming.face_down;
        o.meld = incoming.meld;
        o.token_pt = spell.token_pt;
    } else {
        o.merged.push(incoming);
    }
}

/// CR 702.140e, 731.2a. Flatten just the copiable characteristics.
/// Each surviving lower component contributes its own abilities,
/// including repeated abilities, but not its other characteristics.
fn merged_values(catalog: &CardCatalog, o: &GameObject, face: u8) -> Copiable {
    let mut top = crate::objects::MergedPart::of(o);
    top.face = face;
    let span = o
        .copy_history
        .as_deref()
        .map_or_else(Span::default, |m| m.active);
    let mut components = core::iter::once(top)
        .chain(o.merged.iter().copied())
        .enumerate()
        .filter_map(|(i, p)| {
            if let Some(copy) = &o.copy
                && (span.above..=o.merged.len() - span.below).contains(&i)
            {
                return (i == span.above).then(|| at_face(catalog, copy, p.face));
            }
            if let Some((_, values)) = o
                .copy_history
                .as_ref()
                .and_then(|m| m.spells.iter().find(|(id, _)| *id == p.instance))
            {
                return Some(at_face(catalog, values, p.face));
            }
            let mut v = Copiable {
                card: p
                    .face_down
                    .map_or_else(|| catalog.face(p.card, p.face), card_model::FaceDown::card),
                except: Vec::new(),
                retained: Vec::new(),
                native: false,
                faces: false,
            };
            if i == 0
                && let Some((power, toughness)) = o.token_pt
            {
                v = v.with(p.card, &[CopyExcept::SetPT { power, toughness }]);
            }
            Some(v)
        });
    let mut v = components.next().expect("at least the topmost component");
    for next in components {
        let lower = characteristics(catalog, &next, o.controller);
        if !lower.keywords.is_empty() {
            v.except.push(Exception {
                card: next.card,
                what: CopyExcept::AddKeywords(lower.keywords),
            });
        }
        v.retained.extend(lower.abilities);
    }
    v
}

/// The copiable values of `id` (CR 707.2, 707.3): those of the copy effect it is under, or
/// what is printed on the face that is up (CR 707.8: a double-faced permanent is copied as
/// the face it shows; the catalog has an entry for each face, D-071).
pub fn values(st: &GameState, id: ObjectId) -> Copiable {
    of_object(&st.catalog, st.object(id))
}

/// CR 707.8a. A token copy also records whether to copy both faces.
pub(crate) fn token_values(st: &GameState, id: ObjectId) -> Copiable {
    let mut v = values(st, id);
    v.faces = double_faced(&st.catalog, st.object(id));
    v
}

/// CR 111.12. Preserve a permanent's copiable values separately from
/// its final derived characteristics. A copy never inherits its pumps.
pub(crate) fn snapshot(st: &GameState, id: ObjectId) -> Characteristics {
    let mut c = crate::layers::chars(st, id);
    if st.object(id).zone == crate::zones::Zone::Battlefield {
        c.copiable = Some(alloc::boxed::Box::new(token_values(st, id)));
        c.remember_relationships(st, id);
    }
    c
}

/// [`values`] of an object at hand: those of the face it has up (CR 707.8).
pub fn of_object(catalog: &CardCatalog, o: &GameObject) -> Copiable {
    // CR 613.2b, 708.2. Copy the nameless creature. Neither the
    // hidden printing nor the status itself goes to the copy.
    if let Some(how) = o.face_down {
        return Copiable {
            card: how.card(),
            except: Vec::new(),
            retained: Vec::new(),
            native: false,
            faces: false,
        };
    }
    if !o.merged.is_empty() {
        return merged_values(catalog, o, o.face);
    }
    match &o.copy {
        Some(c) => at_face(catalog, c, o.face),
        None => {
            let values = Copiable {
                card: catalog.face(o.card, o.face),
                except: Vec::new(),
                retained: Vec::new(),
                native: false,
                faces: false,
            };
            match o.token_pt {
                Some((power, toughness)) => {
                    values.with(o.card, &[CopyExcept::SetPT { power, toughness }])
                }
                None => values,
            }
        }
    }
}

/// Copiable values as they are with face `face` up: for a double-faced copy (CR 707.8a),
/// that face's, with the exceptions.
pub fn at_face(catalog: &CardCatalog, v: &Copiable, face: u8) -> Copiable {
    Copiable {
        card: if v.faces {
            catalog.face(catalog.card_of(v.card), face)
        } else {
            v.card
        },
        except: v.except.clone(),
        retained: v.retained.clone(),
        native: false,
        faces: false,
    }
}

/// CR 707.8a, 712.7, 731.2i. A physical double-faced card can still
/// transform while copying something else. A token copy of one face
/// alone cannot, even if the copied card had another face.
pub(crate) fn double_faced_parts<'a>(
    catalog: &'a CardCatalog,
    o: &'a GameObject,
) -> impl Iterator<Item = (usize, crate::objects::MergedPart)> + 'a {
    let original = o.copy_history.as_ref().map_or(0, |m| m.active.above);
    o.components().enumerate().filter(move |(i, p)| {
        let def = catalog.get(p.card);
        def.layout.double_faced()
            && !def.faces.is_empty()
            && !(p.is_token && *i == original && o.copy.as_ref().is_some_and(|v| !v.faces))
    })
}

/// CR 701.27d–e, 712.12a. Only eligible faces turn. The permanent's
/// visible top needn't be one of them.
pub(crate) fn turning<'a>(
    catalog: &'a CardCatalog,
    o: &'a GameObject,
) -> impl Iterator<Item = (usize, crate::objects::MergedPart)> + 'a {
    double_faced_parts(catalog, o).filter(|(_, p)| {
        if o.face_down.is_some() || p.face_down.is_some() {
            return false;
        }
        let other = catalog.get(catalog.face(p.card, u8::from(p.face == 0)));
        !other.has_type(card_model::CardType::Instant)
            && !other.has_type(card_model::CardType::Sorcery)
    })
}

/// Is `o` a double-faced permanent (CR 707.8a): a double-faced card that copies nothing,
/// or a double-faced token copy?
pub fn double_faced(catalog: &CardCatalog, o: &GameObject) -> bool {
    if o.face_down.is_some() || !o.merged.is_empty() {
        return false;
    }
    match &o.copy {
        None => {
            let d = catalog.get(o.card);
            d.layout.double_faced() && !d.faces.is_empty()
        }
        Some(c) => c.faces,
    }
}

/// CR 731.2a. A copy effect below a later merge contributes abilities,
/// but only a copy on top supplies the displayed card and face.
pub(crate) fn top_copy(o: &GameObject) -> Option<&Copiable> {
    if let Some(c) = &o.copy
        && o.copy_history.as_ref().is_none_or(|m| m.active.above == 0)
    {
        // A layer-1a update to the permanent's own face leaves its
        // physical display and mana-value rules intact.
        return (!c.native).then_some(c);
    }
    o.copy_history
        .as_ref()?
        .spells
        .iter()
        .find_map(|(id, v)| (*id == o.card_instance).then_some(v))
}

/// The card (face) whose printed text `id` has: for a copy, the card it copies.
pub fn text_card(st: &GameState, id: ObjectId) -> CardDefId {
    let o = st.object(id);
    if let Some(how) = o.face_down {
        return how.card();
    }
    top_copy(o).map_or_else(
        || st.face_card(id),
        |c| at_face(&st.catalog, c, o.face).card,
    )
}

/// [`text_card`]'s definition.
pub fn text_def(st: &GameState, id: ObjectId) -> &CardDef {
    st.catalog.get(text_card(st, id))
}

/// The characteristics `id` starts the layer walk with (CR 613.1, 613.2a): its copiable
/// values, before any other effect — for an object that is no copy, its face `face`.
/// (A copy of the back face of a transforming card has no mana cost: mana value 0,
/// CR 202.3b.)
pub fn base(st: &GameState, id: ObjectId, face: u8, controller: PlayerId) -> Characteristics {
    let o = st.object(id);
    // CR 613.2b, 708.10. Even an object under a copy effect
    // starts the next layer with the face-down values.
    if let Some(how) = o.face_down {
        let mut c = Characteristics::printed(how.card(), st.catalog.get(how.card()), controller);
        c.is_commander = st.is_commander(id);
        c.is_face_down = true;
        c.declarations = crate::layers::Declarations::of(st, id);
        c.damage_history = o.damage_history.clone();
        return c;
    }
    // CR 114.3: an emblem has no characteristics other than its abilities — no name, no
    // types, no mana cost, no color.
    if let Some(abilities) = &o.emblem {
        let mut c = Characteristics::printed(o.card, &card_model::CardDef::default(), o.owner);
        if o.card == card_model::CardDefId::RING {
            c.name = st.catalog.get(o.card).name.clone();
        }
        c.abilities = abilities
            .iter()
            .map(|&index| card_model::AbilityId::granted(o.card, index))
            .collect();
        return c;
    }
    let values = if !o.merged.is_empty() {
        Some(merged_values(&st.catalog, o, face))
    } else {
        o.copy.as_ref().map(|c| at_face(&st.catalog, c, face))
    };
    let mut base = match values {
        None => Characteristics::of_face(st, id, face, controller),
        Some(c) => {
            let mut base = copied(&st.catalog, &c, controller, o.doors);
            if face != 0 && top_copy(o).is_none() {
                // CR 202.3b–c. The physical top can show a back face.
                base.mana_value_from =
                    Characteristics::of_face(st, id, face, controller).mana_value_from;
            }
            // CR 903.3, 707.2: this card keeps its own designation, whichever
            // permanent or spell it copies.
            base.is_commander = st.is_commander(id);
            base.declarations = crate::layers::Declarations::of(st, id);
            base.damage_history = o.damage_history.clone();
            base
        }
    };
    // CR 607.5. Reacquiring the same text starts a new link.
    // Like a grant, the stack object that gave it to this permanent
    // distinguishes this copy effect, including on pending triggers.
    if let Some(grant) = o.copy_history.as_ref().and_then(|h| h.active.grant) {
        for a in &mut base.abilities {
            if carries_link(st.catalog.ability(*a)) {
                a.gained_from = Some(grant.0);
            }
        }
    }
    // CR 202.3e, 707.10. Read this stack object's X, including
    // a copied spell. A new permanent starts over in its own zone.
    if o.zone == crate::zones::Zone::Stack && base.mana_cost.as_ref().is_some_and(|m| m.has_x()) {
        base.stack_x = st.stack_object(id).map(|s| s.x).filter(|x| *x != 0);
    }
    base
}

/// CR 702.128a, 702.129a, 707.9b,d (2026-11-06). The copy
/// exceptions are part of the values a subsequent copy receives.
pub(crate) fn zombie_exceptions(eternalize: bool) -> Vec<CopyExcept> {
    let color = if eternalize {
        card_model::Color::Black
    } else {
        card_model::Color::White
    };
    let mut except = alloc::vec![
        CopyExcept::NoManaCost,
        CopyExcept::SetColors(alloc::vec![color]),
        CopyExcept::AddTypes {
            card_types: Vec::new(),
            subtypes: alloc::vec!["Zombie".into()]
        },
    ];
    if eternalize {
        except.push(CopyExcept::SetPT {
            power: 4,
            toughness: 4,
        });
    }
    except
}

/// The characteristics given by copiable values (CR 707.2, 707.9).
pub fn characteristics(
    catalog: &CardCatalog,
    v: &Copiable,
    controller: PlayerId,
) -> Characteristics {
    // CR 709.5d. An incoming copy has no unlocked designations.
    copied(catalog, v, controller, Default::default())
}

fn copied(
    catalog: &CardCatalog,
    v: &Copiable,
    controller: PlayerId,
    doors: crate::rooms::Doors,
) -> Characteristics {
    let def = catalog.get(v.card);
    let mut c = if def.is_room() {
        crate::rooms::characteristics(catalog, v.card, doors, controller)
    } else {
        Characteristics::printed(v.card, def, controller)
    };
    for e in &v.except {
        match &e.what {
            CopyExcept::NoManaCost => {
                c.mana_cost = None;
                c.mana_value_from = None;
            }
            // CR 306.5b. The modified number applies when the
            // intrinsic entry replacement adds counters, not to the
            // current counters of a permanent becoming a copy.
            CopyExcept::StartingLoyalty(_) => {}
            CopyExcept::RemoveSoulbond => c
                .abilities
                .retain(|&id| !soulbond_entry(catalog.ability(id))),
            CopyExcept::SetName(name) => c.name.clone_from(name),
            CopyExcept::Legendary => {
                if !c.supertypes.contains(&Supertype::Legendary) {
                    c.supertypes.push(Supertype::Legendary);
                }
            }
            CopyExcept::Snow => {
                if !c.supertypes.contains(&Supertype::Snow) {
                    c.supertypes.push(Supertype::Snow);
                }
            }
            CopyExcept::NotLegendary => c.supertypes.retain(|s| *s != Supertype::Legendary),
            CopyExcept::AddKeywords(ks) => {
                for k in ks {
                    if !c.keywords.contains(k) {
                        c.keywords.push(*k);
                    }
                }
            }
            CopyExcept::AddTypes {
                card_types,
                subtypes,
            } => {
                for t in card_types {
                    if !c.card_types.contains(t) {
                        c.card_types.push(*t);
                    }
                }
                for s in subtypes {
                    match BasicLandType::named(s) {
                        Some(t) if !c.land_types.contains(&t) => c.land_types.push(t),
                        Some(_) => {}
                        None if !c.subtypes.contains(s) => c.subtypes.push(s.clone()),
                        None => {}
                    }
                }
            }
            // CR 613.2a. Setting these as a permanent enters
            // preserves any printed characteristic-defining ability.
            CopyExcept::EntryCreature(v) => {
                c.power = Some(v.power);
                c.toughness = Some(v.toughness);
                if !c.card_types.contains(&card_model::CardType::Creature) {
                    c.card_types.push(card_model::CardType::Creature);
                }
                if !c.subtypes.iter().any(|s| s == v.subtype.name()) {
                    c.subtypes.push(v.subtype.name().into());
                }
            }
            // CR 707.9d: a characteristic-defining ability of the original that defines
            // power and toughness isn't copied.
            CopyExcept::SetPT { power, toughness } => {
                c.power = Some(*power);
                c.toughness = Some(*toughness);
                c.abilities
                    .retain(|a| catalog.ability(*a).defined_pt() == (false, false));
            }
            // CR 707.9d: nor its color indicator (colors are set outright here).
            CopyExcept::AddColors(cs) => {
                c.colors.extend(cs.iter().copied());
                c.colors.sort();
                c.colors.dedup();
            }
            CopyExcept::SetColors(cs) => {
                // CR 707.9d. A fixed color replaces a color definition.
                c.keywords.retain(|k| *k != card_model::Keyword::Devoid);
                c.colors = cs.clone();
                c.colors.sort();
            }
            // CR 707.9d. An exception specifying creature types
            // replaces the copied subtype CDAs, including changeling.
            CopyExcept::SetCreatureTypes(ts) => {
                // CR 205.1a. Only the creature subtypes change.
                c.subtypes
                    .retain(|name| !card_model::is_creature_type(name));
                c.subtypes.extend_from_slice(ts);
                c.all_creature_types = false;
                c.keywords.retain(|k| *k != card_model::Keyword::Changeling);
                c.abilities.retain(|a| {
                    !matches!(catalog.ability(*a), AbilityDef::AdditionalCreatureTypes(_))
                });
            }
            // CR 205.1a, 707.9b,d. Preserve supertypes. Remove
            // abilities supplied by types the copy doesn't have.
            // The layer walk applies CR 208.3 after type effects.
            CopyExcept::ArtifactOnly
            | CopyExcept::VehicleOnly
            | CopyExcept::FoodOnly
            | CopyExcept::CreatureOnly(_) => {
                use card_model::{CardType, CounterKind, ReplaceWith, Replaces};
                let mut saga = c.has_subtype("Saga");
                let mut planeswalker = c.is(CardType::Planeswalker);
                let mut battle = c.is(CardType::Battle);
                c.card_types.clear();
                if let CopyExcept::CreatureOnly(kind) = e.what {
                    c.card_types.push(CardType::Creature);
                    c.subtypes = alloc::vec![kind.name().into()];
                    c.land_types.clear();
                    c.all_creature_types = false;
                } else {
                    c.card_types.push(CardType::Artifact);
                    crate::layers::retain_correlated(&mut c);
                    if e.what == CopyExcept::VehicleOnly {
                        c.subtypes = alloc::vec!["Vehicle".into()];
                    } else if e.what == CopyExcept::FoodOnly {
                        c.subtypes = alloc::vec!["Food".into()];
                    }
                }
                c.keywords.retain(|k| *k != card_model::Keyword::Changeling);
                c.abilities.retain(|a| match catalog.ability(*a) {
                    AbilityDef::AdditionalCreatureTypes(_) | AbilityDef::AllNonbasicLandTypes => {
                        false
                    }
                    // The compiler places the intrinsic replacement
                    // before any printed one (CR 306.5b, 310.4b, 715.3a).
                    AbilityDef::Triggered {
                        when: card_model::Trigger::SiegeDefeated,
                        ..
                    } => false,
                    ability
                        if planeswalker
                            && !a.granted
                            && a.card == v.card
                            && catalog.get(v.card).intrinsic_loyalty(ability) =>
                    {
                        planeswalker = false;
                        false
                    }
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::EntersWithCounters { kind, n },
                    } if !a.granted && a.card == v.card => match *kind {
                        CounterKind::DEFENSE
                            if battle && catalog.get(v.card).defense == Some(*n) =>
                        {
                            battle = false;
                            false
                        }
                        CounterKind::LORE if saga && *n == 1 => {
                            saga = false;
                            false
                        }
                        _ => true,
                    },
                    _ => true,
                });
            }
            CopyExcept::VanishingIfNew { indices, .. } => {
                if !c.abilities.iter().any(|&a| {
                    matches!(
                        catalog.ability(a),
                        AbilityDef::Triggered {
                            when: card_model::Trigger::Vanishing,
                            ..
                        }
                    )
                }) {
                    c.abilities
                        .extend(indices.iter().map(|&i| AbilityId::granted(e.card, i)));
                }
            }
            CopyExcept::HasAbilities(indices) => c.abilities.extend(
                indices
                    .iter()
                    .map(|&index| AbilityId::granted(e.card, index)),
            ),
        }
    }
    c.abilities.extend_from_slice(&v.retained);
    // CR 604.3a, 702.73a, 707.9a,d. A copy may acquire changeling
    // or a later exception may replace what defines its creature types.
    if c.has(card_model::Keyword::Changeling) {
        c.all_creature_types =
            c.is(card_model::CardType::Creature) || c.is(card_model::CardType::Kindred);
    }
    c
}

/// What comes with a token copy just created (`id`): the keywords it gains — not copiable
/// (CR 707.2): an effect of the instruction, for as long as it is on the battlefield.
pub(crate) fn token_extras(st: &mut GameState, c: &crate::replacement::TokenCopy, id: ObjectId) {
    use crate::actions::{GameAction, execute};
    // Myriad enters attacking. Encore creates a requirement
    // for the declaration of attackers later this turn instead.
    if !c.attacking
        && let Some(batch) = &c.per_opponent
    {
        execute(
            st,
            GameAction::RequireAttack {
                object: id,
                opponents: batch.opponents.clone(),
            },
        );
    }
    if !c.gains.is_empty() {
        execute(
            st,
            GameAction::AddContinuous {
                source: c.source,
                controller: c.controller,
                affected: alloc::vec![id],
                effects: alloc::vec![ContinuousEffect::AddKeywords(c.gains.clone())],
                until_end_of_turn: false,
                card: c.card,
            },
        );
    }
}

/// Is `id` a card (CR 108.2)? Not a token (CR 111.6) nor a copy of a spell (CR 707.10).
pub fn is_card(o: &GameObject) -> bool {
    !o.is_token && !o.spell_copy
}

/// CR 406.3. Excludes even a face-down card its owner can look at.
pub(crate) fn is_face_up_card(o: &GameObject) -> bool {
    o.face_down.is_none() && is_card(o)
}
