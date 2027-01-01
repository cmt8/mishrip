//! Protection (CR 702.16 (2026-11-06), D-108). Text: docs/rules-notes/d108-protection.md.
//!
//! A protection ability is a [`Quality`]; whether a *source* has it is one function,
//! [`has_quality`], given the source's description ([`Source`]) by the caller — the spell,
//! the source of an ability (by its last known information once it has left), the source
//! of damage, an Aura or Equipment, a would-be blocker. Each consequence of protection asks
//! it through the functions below and nowhere else:
//!
//! - targeting (702.16b): `targeting::is_legal`, so choosing and the 608.2b check agree;
//! - damage (702.16e): `replacement::applicable` offers `RepKey::Protection`, a prevention
//!   effect in the 614–616 pipeline;
//! - Auras and Equipment (702.16c–d): the state-based actions 704.5m/n and every place that
//!   attaches (701.3a–b);
//! - blocking (702.16f): `frames::combat::can_block`, which the declaration rules use.

use crate::ids::{ObjectId, PlayerId};
use crate::layers::{Characteristics, chars};
use crate::stack::Target;
use crate::state::GameState;
use crate::zones::Zone;
use alloc::vec::Vec;
use card_model::{Keyword, Quality};

/// A source as protection judges it: its characteristics (as they are, or were last) and
/// the player who counts as its controller for "protection from [a player]" (CR 702.16k) —
/// for targeting the controller of the spell or ability, otherwise the source's controller
/// (its owner off the battlefield and stack: [`Characteristics::controller`]). Either may
/// be unknown (a source that is gone with nothing remembered of it): then only the
/// qualities that don't need it are judged.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub chars: Option<&'a Characteristics>,
    pub controller: Option<PlayerId>,
}

impl<'a> Source<'a> {
    /// The source with the controller its characteristics say.
    pub fn of(chars: &'a Characteristics) -> Self {
        Source {
            chars: Some(chars),
            controller: Some(chars.controller),
        }
    }
}

/// CR 702.16a: does `source` have quality `q`, for a protection ability of something
/// `protected` controls (or of player `protected`)?
pub fn has_quality(st: &GameState, q: Quality, source: Source<'_>, protected: PlayerId) -> bool {
    let c = source.chars;
    let about = |f: &dyn Fn(&Characteristics) -> bool| c.is_some_and(f);
    match q {
        Quality::Color(color) => about(&|c| c.colors.contains(&color)),
        // CR 105.2a–c.
        Quality::Colorless => about(&|c| c.colors.is_empty()),
        Quality::Multicolored => about(&|c| c.colors.len() >= 2),
        Quality::Monocolored => about(&|c| c.colors.len() == 1),
        // CR 702.16a: a card type, subtype or supertype applies to permanents with it and to
        // sources not on the battlefield of it — the characteristics the source has where it is.
        Quality::CardType(t) => about(&|c| c.is(t)),
        // CR 205.2a. A distinct legal protection quality. The
        // supported objects have none of these card types.
        Quality::NontraditionalType(_) => false,
        Quality::Supertype(s) => about(&|c| c.supertypes.contains(&s)),
        // CR 702.73a: a source with changeling is every creature type.
        Quality::CreatureType(t) => {
            about(&|c| c.all_creature_types || c.subtypes.iter().any(|s| s.as_str() == t.name()))
        }
        // CR 702.16j.
        Quality::Everything => true,
        Quality::Spell => c.is_some_and(|c| c.is_spell),
        Quality::ManaValueAtMost(n) => about(&|c| c.mana_value() <= n),
        Quality::ManaValueAtLeast(n) => about(&|c| c.mana_value() >= n),
        Quality::RingBearer => about(&|c| c.is_ring_bearer),
        Quality::PermanentCastThisTurn => {
            c.is_some_and(|c| c.permanent_cast_turn == Some(st.turn.turn_number))
        }
        // CR 702.16i, 702.16k: each opponent — every other player (no teams).
        Quality::Opponents => source.controller.is_some_and(|p| p != protected),
        Quality::Player(seat) => source.controller.is_some_and(|p| Some(p.0) == seat),
        // Bound before it gets here (the layer walk, a resolving effect); unbound means
        // nothing was chosen (CR 607.5a).
        Quality::ChosenColor | Quality::ChosenCardType => false,
    }
}

/// Is something with these protection abilities, controlled by `protected` (or the player
/// `protected`), protected from `source`? CR 702.16g–i: each is a separate ability; 702.16m:
/// several from the same quality are one.
pub fn from_any(
    st: &GameState,
    qualities: &[Quality],
    source: Source<'_>,
    protected: PlayerId,
) -> bool {
    qualities
        .iter()
        .any(|&q| has_quality(st, q, source, protected))
}

/// The protection abilities of the permanent `id` (its final characteristics), and its
/// controller. Nothing for an object that isn't a permanent: a card in a graveyard with
/// protection can be targeted (CR 702.16b: "a permanent or player").
pub fn of_permanent(st: &GameState, id: ObjectId) -> Option<(Vec<Quality>, PlayerId)> {
    let o = st.objects.get(&id)?;
    if o.zone != Zone::Battlefield {
        return None;
    }
    let c = chars(st, id);
    let qualities = qualities(&c.keywords);
    (!qualities.is_empty()).then_some((qualities, c.controller))
}

/// The qualities of the protection keywords among `keywords`.
pub fn qualities(keywords: &[Keyword]) -> Vec<Quality> {
    keywords
        .iter()
        .filter_map(|k| match k {
            Keyword::Protection(q) => Some(*q),
            _ => None,
        })
        .collect()
}

/// Is the permanent or player `t` protected from `source`?
pub fn protects(st: &GameState, t: Target, source: Source<'_>) -> bool {
    match t {
        Target::Player(p) => from_any(st, &crate::players::protections(st, p), source, p),
        Target::Object(id) => of_permanent(st, id)
            .is_some_and(|(qs, controller)| from_any(st, &qs, source, controller)),
    }
}

/// CR 702.16c–d, 701.3a: may an Aura or Equipment with characteristics `attachment` be (or
/// stay) attached to the permanent `host`, as far as the host's protection goes?
pub fn may_attach(st: &GameState, attachment: &Characteristics, host: ObjectId) -> bool {
    !protects(st, Target::Object(host), Source::of(attachment))
}

/// CR 702.16n–p. A new attachment doesn't qualify for an
/// exception, even if another attached object of this color does.
pub(crate) fn may_be_attached(
    st: &GameState,
    id: Option<ObjectId>,
    attachment: &Characteristics,
    host: ObjectId,
) -> bool {
    let Some(id) = id.filter(|&id| {
        st.objects
            .get(&id)
            .is_some_and(|o| o.attached_to == Some(host))
    }) else {
        return may_attach(st, attachment, host);
    };
    let c = chars(st, host);
    !qualities(&c.keywords).into_iter().any(|q| {
        !c.aura_exceptions.contains(&(q, id))
            && has_quality(st, q, Source::of(attachment), c.controller)
    })
}

/// CR 702.16p. Called between instructions, including after a
/// complete simultaneous attachment or entry. Never refresh the
/// captured set merely because a permanent changes controllers.
pub(crate) fn sync_attachments(st: &mut GameState) {
    use crate::actions::{GameAction, execute};
    use card_model::{AbilityDef, ContinuousEffect};
    let grants = |ability: &AbilityDef| {
        matches!(ability,AbilityDef::Static{effects,..}
        if effects.contains(&ContinuousEffect::ProtectionKeepingAttachments))
    };
    if !*st.has_attachment_protection.get_or_init(|| {
        st.catalog
            .defs
            .iter()
            .any(|d| d.abilities.iter().any(grants))
    }) {
        return;
    }
    let view = crate::layers::view(st);
    for (&source, c) in view.iter() {
        let Some(host) = st.object(source).attached_to else {
            continue;
        };
        let active = c.abilities.iter().any(|&id| grants(st.catalog.ability(id)));
        if st.protected_attachments.contains_key(&source) == active {
            continue;
        }
        let attachments = active.then(|| {
            view.iter()
                .filter_map(|(&id, other)| {
                    (st.object(id).attached_to == Some(host)
                        && other.controller == c.controller
                        && crate::attach::kind(other) != crate::attach::Kind::Neither)
                        .then_some(id)
                })
                .collect()
        });
        execute(
            st,
            GameAction::KeepAttachments {
                source,
                attachments,
            },
        );
    }
}

/// CR 702.16f: may `blocker` block the attacking creature `attacker`, as far as the
/// attacker's protection goes? (A blocker's own protection never stops it from blocking.)
pub fn may_block(st: &GameState, blocker: ObjectId, attacker: ObjectId) -> bool {
    let b = chars(st, blocker);
    !protects(st, Target::Object(attacker), Source::of(&b))
}

/// What protection judges a spell or ability that would target by (CR 702.16b): the spell
/// itself, or the source of the ability — by its last known information once it has left
/// (CR 608.2b, 113.7a). `this` is the spell or ability on the stack (or the card about to
/// be cast), `source` the object an ability is on (for an ability not yet on the stack).
pub fn targeting_source(
    st: &GameState,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
) -> Option<Characteristics> {
    if let Some(so) = this.and_then(|t| st.stack_object(t)) {
        return match &so.kind {
            crate::stack::StackKind::Spell => Some(chars(st, so.id)),
            crate::stack::StackKind::Ability { source, .. } => {
                if st.still_there(*source) {
                    Some(chars(st, *source))
                } else {
                    so.source_lki.clone()
                }
            }
        };
    }
    if let Some(t) = this
        && st.objects.contains_key(&t)
    {
        // A proposed spell still in its casting zone (CR 601.3e).
        let mut c = chars(st, t);
        if source.is_none() {
            c.is_spell = true;
        }
        return Some(c);
    }
    source.filter(|s| st.still_there(*s)).map(|s| chars(st, s))
}

/// CR 702.16b: can't `t` be targeted by the spell or ability `this` (of `source`) that
/// `controller` controls, because of protection? A source nothing is known about is
/// protected from only by qualities every source has (everything, an opponent's).
pub fn stops_targeting(
    st: &GameState,
    t: Target,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
) -> bool {
    stops_targeting_at_x(st, t, controller, this, source, None)
}

/// CR 601.2b–c. Use a tentative X for the proposed spell while
/// costing possible announcements. An ability's X never counts here.
pub(crate) fn stops_targeting_at_x(
    st: &GameState,
    t: Target,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
    spell_x: Option<u32>,
) -> bool {
    let protected = match t {
        Target::Player(p) => !crate::players::protections(st, p).is_empty(),
        Target::Object(id) => of_permanent(st, id).is_some(),
    };
    if !protected {
        return false;
    }
    let mut c = targeting_source(st, this, source);
    if let Some(x) = spell_x
        && let Some(spell) = c.as_mut()
        && spell.is_spell
        && source.is_none()
        && this
            .and_then(|id| st.stack_object(id))
            .is_some_and(|so| matches!(so.kind, crate::stack::StackKind::Spell))
    {
        spell.stack_x = Some(x);
    }
    // CR 702.16k: "can't be targeted by spells or abilities the specified player controls".
    protects(
        st,
        t,
        Source {
            chars: c.as_ref(),
            controller: Some(controller),
        },
    )
}

/// CR 702.16e: would damage from `source` (`lki`: as it last existed, if it has left) to
/// `target` be prevented by the target's protection?
pub fn prevents_damage(
    st: &GameState,
    source: ObjectId,
    lki: Option<&Characteristics>,
    target: Target,
) -> bool {
    let live = st.still_there(source).then(|| chars(st, source));
    let c = live.as_ref().or(lki);
    protects(
        st,
        target,
        Source {
            chars: c,
            controller: c.map(|c| c.controller),
        },
    )
}
