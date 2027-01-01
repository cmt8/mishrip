//! Continuous effects from resolved spells/abilities (CR 611.2) and prevention shields
//! (CR 615.7). Static abilities' effects are NOT stored: they are derived from the
//! permanents that currently have those abilities on every layer walk (CR 604.2, 611.3a).

use crate::ids::{ObjectId, PlayerId, Timestamp};
use crate::stack::Target;
use alloc::vec::Vec;
use card_model::ContinuousEffect;
use serde::{Deserialize, Serialize};

/// CR 612.2–5. Without an exchange the underlying text can change
/// whenever the copiable values do. An exchange fixes the received
/// rules text. Neither operation applies to layer-6 ability grants.
#[derive(Clone, Default, Debug, PartialEq, Eq, Deserialize)]
pub struct RulesText {
    pub abilities: Vec<card_model::AbilityId>,
    pub keywords: Vec<card_model::Keyword>,
    /// Type-line changes survive exchanging the rules text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<card_model::TypeWord>,
    /// When true, use the live copiable values instead of a snapshot.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) live: bool,
    /// CR 612.5. For an exchanged text box, the edits to its
    /// deferred lists can differ from those to the type line.
    #[serde(default)]
    pub(crate) received_words: Vec<card_model::TypeWord>,
}

crate::hash::serialize_with_extensions!(RulesText {
    fields: [abilities, keywords, words => !words.is_empty(), live => *live],
    added: [received_words => !received_words.is_empty()],
});

impl RulesText {
    fn ability_words(&self) -> &[card_model::TypeWord] {
        if self.live {
            &self.words
        } else {
            &self.received_words
        }
    }

    pub(crate) fn edited_statics(
        &self,
        catalog: &card_model::CardCatalog,
        abilities: &[card_model::AbilityId],
    ) -> Vec<(card_model::AbilityId, card_model::AbilityDef)> {
        if !catalog.has_deferred_filters() || self.ability_words().is_empty() {
            return Vec::new();
        }
        abilities
            .iter()
            .copied()
            .filter_map(|id| {
                catalog
                    .edited_static(id, self.ability_words())
                    .map(|a| (id, a))
            })
            .collect()
    }

    pub(crate) fn change(&mut self, catalog: &card_model::CardCatalog, word: card_model::TypeWord) {
        self.words.push(word);
        if !self.live {
            // Change the received text now. A later exchange supersedes
            // this edit to the rules text, but not the type line.
            if self.abilities.iter().any(|&id| catalog.deferred_filter(id)) {
                self.received_words.push(word);
            }
            word.change_keywords(&mut self.keywords);
            for ability in &mut self.abilities {
                catalog.change_type_word(ability, word);
            }
        }
    }

    pub(crate) fn changed_abilities(
        &self,
        catalog: &card_model::CardCatalog,
        base: &[card_model::AbilityId],
    ) -> Vec<card_model::AbilityId> {
        if !self.live {
            return self.abilities.clone();
        }
        let mut result = base.to_vec();
        for &word in &self.words {
            for ability in &mut result {
                catalog.change_type_word(ability, word);
            }
        }
        result
    }

    pub(crate) fn snapshot(&self, catalog: &card_model::CardCatalog, base: Self) -> Self {
        let abilities = self.changed_abilities(catalog, &base.abilities);
        let mut keywords = if self.live {
            base.keywords
        } else {
            self.keywords.clone()
        };
        if self.live {
            for &word in &self.words {
                word.change_keywords(&mut keywords);
            }
        }
        let received_words = if abilities.iter().any(|&id| catalog.deferred_filter(id)) {
            self.ability_words().to_vec()
        } else {
            Vec::new()
        };
        Self {
            abilities,
            keywords,
            received_words,
            ..Self::default()
        }
    }
}

impl From<crate::layers::Characteristics> for RulesText {
    fn from(c: crate::layers::Characteristics) -> Self {
        Self {
            abilities: c.abilities,
            keywords: c.keywords,
            ..Self::default()
        }
    }
}

/// CR 611.2a. Each grant uses its trigger's controller, even if
/// control of the spell or its source changed before entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryKeyword {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub card: card_model::CardDefId,
    pub keyword: card_model::Keyword,
}

/// CR 611.2e. The resolution's effect for a permanent about to
/// enter. Only a successful entry supplies its new object ID.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EnteringEffect {
    /// CR 613.2a. Apply in replacement order before any later layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copiable: Vec<crate::copy::Exception>,
    /// CR 614.12. Last until each trigger controller's next turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temporary: Vec<EntryKeyword>,
    /// D-1272. Also available to the prospective layer walk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_change: Option<alloc::boxed::Box<RulesText>>,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub card: card_model::CardDefId,
    pub effects: Vec<ContinuousEffect>,
    /// CR 114.2, 614.12. The controller receiving each emblem and
    /// the replacement that defines it, awaiting the new source ID.
    #[serde(default)]
    pub emblems: Vec<(PlayerId, card_model::AbilityId)>,
    /// CR 607.2d–e. Preserve the player choice or noted life total
    /// and the entry ability until the new object has an identity.
    #[serde(default)]
    pub player_links: Vec<crate::objects::LinkedChoice>,
}

crate::hash::serialize_with_extensions!(EnteringEffect {
    fields: [
        copiable => !copiable.is_empty(),
        temporary => !temporary.is_empty(),
        text_change => text_change.is_some(),
        source, controller, card, effects,
    ],
    added: [
        emblems => !emblems.is_empty(),
        player_links => !player_links.is_empty(),
    ],
});

/// An event ending a continuous effect before the end of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expiry {
    /// CR 702.62a. Follow the one spell to the permanent it becomes.
    /// Loss of control terminates this effect permanently.
    Control,
    /// CR 500.4, 511.3. The controller's next turn or the end
    /// of this combat, even if the source leaves beforehand.
    Boundary(card_model::EffectBoundary),
    /// CR 400.7a. An ability granted to a spell follows it to
    /// the battlefield, regardless of controller. It may end at cleanup.
    #[serde(alias = "ManaHaste")]
    Spell,
    /// CR 702.151b. Expires when this attachment ends.
    Attachment,
    /// CR 702.103f–g. Ends on becoming unattached. Moving
    /// directly from one legal host to another keeps the Aura.
    Bestow,
    /// CR 702.99c. Both the card in exile and its bearer must remain.
    Encoded,
    /// CR 601.2i. Only the completed cast of this exact
    /// exile object ends the grant, after mana payment.
    CastFromExile(ObjectId),
}

impl Expiry {
    pub(crate) fn follows_spell(self) -> bool {
        matches!(self, Self::Control | Self::Spell)
    }
}

/// A continuous effect created by a resolving spell or ability.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContinuousInstance {
    pub id: u32,
    /// CR 613.7b: received when the effect is created.
    pub timestamp: Timestamp,
    pub source: ObjectId,
    pub controller: PlayerId,
    /// CR 611.2c: the affected set is locked in when the effect begins.
    pub affected: Vec<ObjectId>,
    pub effects: Vec<ContinuousEffect>,
    /// Other specified end conditions (CR 611.2a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiry: Option<Expiry>,
    /// Ends at cleanup (CR 514.2); otherwise lasts for the stated duration (611.2a).
    pub until_end_of_turn: bool,
    /// The card the effects are written on (`GrantAbilities` names abilities of it).
    pub card: card_model::CardDefId,
    /// CR 601.2a, 707.10. Only grants that refer to their caster
    /// keep it. The source usually leaves the stack immediately.
    #[serde(default)]
    pub(crate) granting_caster: Option<PlayerId>,
}

crate::hash::serialize_with_extensions!(ContinuousInstance {
    fields: [
        id, timestamp, source, controller, affected, effects,
        expiry => expiry.is_some(), until_end_of_turn, card,
    ],
    added: [
        granting_caster => granting_caster.is_some(),
    ],
});

/// CR 615.7: "prevent the next N damage that would be dealt to [target] this turn".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shield {
    pub id: u32,
    pub timestamp: Timestamp,
    pub target: Target,
    pub remaining: u32,
    /// CR 701.19a: a regeneration shield on the permanent `target` (used up once), not a
    /// prevention shield. Serialized only when set.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub regenerate: bool,
    /// A one-event shield. One use regardless of the amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection: Option<alloc::boxed::Box<Reflection>>,
}

/// CR 609.7a, 615.5. Keep the spell's characteristics for the
/// separate damage event. The private snapshot stays out of views.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reflection {
    pub chosen: ObjectId,
    pub spell: ObjectId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) characteristics: Option<crate::layers::Characteristics>,
}

/// What a resolved spell or ability leaves behind that isn't a change of characteristics
/// (CR 611.2): abilities that work for a while without being on any object — "target
/// creature can't be blocked this turn", "prevent all combat damage that would be dealt
/// this turn". In them "this" is `source`, "you" is `controller`, and `Remembered` is
/// `about`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lasting {
    /// CR 611.2d. A count or limit fixed on resolution. Preserve
    /// the serialized field used by existing entry replacements.
    #[serde(
        default,
        rename = "entry_count",
        skip_serializing_if = "Option::is_none"
    )]
    pub fixed_count: Option<u32>,
    pub id: u32,
    pub timestamp: Timestamp,
    /// The source of the spell or ability that made it.
    pub source: ObjectId,
    pub controller: PlayerId,
    /// CR 608.2h. Only for a spell that will deal new damage after
    /// prevention. This private snapshot never appears in a view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) damage_source: Option<alloc::boxed::Box<crate::layers::Characteristics>>,
    pub abilities: Vec<card_model::AbilityId>,
    /// The object the effect is about ("target creature …"). A new object (CR 400.7)
    /// isn't it: the effect is over when this one is gone.
    pub about: Option<ObjectId>,
    /// Ends at cleanup (CR 514.2).
    pub until_end_of_turn: bool,
    /// Ends when `source` leaves the battlefield.
    pub while_source: bool,
    /// The cards the effect is about, fixed as it began (D-103: "you may play those
    /// cards"). Each that changes zones is a new object (CR 400.7) and no longer one of
    /// them. Serialized only when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectId>,
    /// "Until the end of your next turn" (CR 611.2a): the turn it began in; it ends at the
    /// cleanup of a later turn of its controller's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_next_turn_after: Option<u32>,
    /// "Until your next turn" (D-109; CR 500.4, 800.4m): it ends as its controller's next
    /// turn begins, or would have begun if they have left the game. Serialized only when set.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_your_turn_begins: bool,
    /// CR 500.4, 611.2a. Ends as the controller's next end step begins.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_your_next_end_step: bool,
    /// D-216. Expires as the end of combat step ends.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_end_of_combat: bool,
    /// D-662. Ends on loss of control, phasing or departure of the source.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub while_controlled: bool,
    /// CR 611.2b. Expires when the last counter of this kind
    /// leaves the object in `about`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub while_counter: Option<card_model::CounterKind>,
    /// D-770. A single affected player, independent of the
    /// controller whose turn determines when the effect ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected_player: Option<PlayerId>,
    /// D-870. Last known name of a public battlefield object (CR 608.2h).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_name: Option<alloc::string::String>,
    /// D-1323. The last copiable values of a departed public model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_lki: Option<alloc::boxed::Box<crate::copy::Copiable>>,
}

impl Lasting {
    // D-2220. The proposed spell determines whether the price is available.
    // The spell as cast determines whether this effect has been consumed.
    pub(crate) fn next_creature_price(
        &self,
        st: &crate::state::GameState,
        player: PlayerId,
        spell: &crate::layers::Characteristics,
    ) -> Option<card_model::AbilityId> {
        if self.controller != player || !spell.is(card_model::CardType::Creature) {
            return None;
        }
        let [ability] = self.abilities.as_slice() else {
            return None;
        };
        let card_model::AbilityDef::AlternativeCost(card_model::AltCost {
            kind: card_model::AltKind::WithoutManaCost(card_model::FreeCast::NextCreature(colors)),
            ..
        }) = st.catalog.ability(*ability)
        else {
            return None;
        };
        (self.live(st) && colors.iter().any(|color| spell.colors.contains(color)))
            .then_some(*ability)
    }

    /// Is it still in force?
    pub fn live(&self, st: &crate::state::GameState) -> bool {
        self.about.is_none_or(|o| st.objects.contains_key(&o))
            // (Once every card it is about has moved on, it is about nothing.)
            && (self.objects.is_empty() || self.objects.iter().any(|o| st.objects.contains_key(o)))
            && (!self.while_source
                || st
                    .objects
                    .get(&self.source)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield))
    }
}

/// CR 603.7: a delayed triggered ability, waiting for its event. It triggers once and is
/// then gone (603.7b) — or, with a stated duration, every time until it ends; `controller` controls it (603.7d) and `source` is its source (603.7e)
/// — which may have left its zone meanwhile (`source_lki` is it as the ability was made).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Delayed {
    pub id: u32,
    pub ability: card_model::AbilityId,
    pub source: ObjectId,
    pub source_card: card_model::CardDefId,
    pub source_lki: Option<crate::layers::Characteristics>,
    pub controller: PlayerId,
    /// "That player", "that much": fixed as it was made.
    pub facts: crate::triggers::EventFacts,
    /// It can trigger from the beginning of this turn on ("at the beginning of the next
    /// turn's upkeep" can't trigger this turn).
    pub from_turn: u32,
    /// It ends at the cleanup step of this turn (CR 514.2), if it hasn't triggered.
    pub until_turn: Option<u32>,
    /// CR 603.7b. End at the start of this controller's next turn.
    #[serde(default)]
    pub until_your_turn: bool,
    /// CR 603.7b, 514.2. The first subsequent cleanup of this player ends the watch.
    #[serde(default)]
    pub through_next_turn_of: Option<PlayerId>,
    /// CR 511.3. The end of this combat precedes another combat this turn.
    #[serde(default)]
    pub until_end_of_combat: bool,
    /// The objects it is about (CR 603.7c): in it they are "those cards", affected only
    /// while each is still the same object.
    #[serde(default)]
    pub objects: Vec<ObjectId>,
    /// CR 603.7b: it has a stated duration and triggers every time its event happens
    /// until its duration ends (with none, for the rest of the game), instead of once
    /// (D-106). Every trigger detector sees it as a source.
    #[serde(default)]
    pub every_time: bool,
    /// CR 608.2h. A departed subject can differ from the ability source
    /// and may have no object left by the time the delayed ability fires.
    #[serde(default)]
    pub(crate) subject_lki: Option<alloc::boxed::Box<crate::layers::Characteristics>>,
}

crate::hash::serialize_with_extensions!(Delayed {
    fields: [
        id, ability, source, source_card, source_lki, controller, facts, from_turn, until_turn,
        until_your_turn => *until_your_turn,
        through_next_turn_of => through_next_turn_of.is_some(),
        until_end_of_combat => *until_end_of_combat,
        objects => !objects.is_empty(),
        every_time => *every_time,
    ],
    added: [subject_lki => subject_lki.is_some()],
});

/// Who an ability is being read for: an object that has it, or a lasting effect that
/// carries it.
#[derive(Clone, Copy, Debug)]
pub struct Bearer<'a> {
    /// "This": the object with the ability, or the source of the lasting effect.
    pub source: ObjectId,
    /// "You".
    pub controller: PlayerId,
    /// What a lasting effect is about (`Remembered`); nothing for an object's own ability.
    pub about: &'a [ObjectId],
}

/// CR 114: the emblems in the command zone, in the order they were made (CR 114.4: their
/// abilities work from there).
pub fn emblems(st: &crate::state::GameState) -> Vec<ObjectId> {
    st.zones
        .command
        .iter()
        .copied()
        .filter(|id| st.object(*id).emblem.is_some())
        .collect()
}

/// The lasting effects in force, with each ability they carry.
pub fn lasting_abilities(
    st: &crate::state::GameState,
) -> impl Iterator<Item = (&Lasting, usize, &card_model::AbilityDef)> {
    st.lasting.iter().filter(|e| e.live(st)).flat_map(move |e| {
        e.abilities
            .iter()
            .enumerate()
            .map(move |(i, a)| (e, i, st.catalog.ability(*a)))
    })
}
