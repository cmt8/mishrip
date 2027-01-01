//! D-1687. Immutable public text variants for CR 612.2 (2026-11-06).
//! See docs/rules-notes/d1687-type-words.md.
//!
//! A player may choose a creature type that does not occur anywhere.
//! Only an actual change to an ability needs a different definition.
//! Compile those definitions together with the per-game catalog, before
//! the shuffle. No zone contents or run-time choices enter the table.

use super::*;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::ToString;
mod visit;
use visit::{Visitor, Words};

/// The printed destination and the creature type chosen on resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TypeWord {
    pub from: CreatureType,
    pub to: CreatureType,
}

impl TypeWord {
    /// CR 612.2. The name and the rest of the type line stay unchanged.
    pub fn change_subtypes(self, types: &mut Vec<String>) {
        if let Some(pos) = types.iter().position(|s| s == self.from.name()) {
            if self.from != self.to && types.iter().any(|s| s == self.to.name()) {
                types.remove(pos);
            } else if self.from != self.to {
                types[pos] = self.to.name().into();
            }
        }
    }

    /// Written keyword abilities that refer to a creature type.
    pub fn change_keywords(self, keywords: &mut [Keyword]) {
        for k in keywords {
            if let Keyword::Protection(Quality::CreatureType(t))
            | Keyword::HexproofFrom(Quality::CreatureType(t)) = k
                && *t == self.from
            {
                *t = self.to;
            }
        }
    }
}

// Keep every printed ID stable even when catalog construction adds more
// cards. The uppermost IDs remain reserved for intrinsic rules.
pub(super) const FIRST: u32 = 1 << 31;
const PREFIX: &str = "\0type-word:";
const MAX_PER_FACE: usize = 256;
const MAX_DEFINITIONS: usize = 65_536;

// D-005, D-007. Serialize only public inputs. The intrinsic definitions
// and changed texts are reconstructed on load. Without any applicable
// effect preserve the previous two fields including their skip behavior.
impl Serialize for CardCatalog {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut fields = s.serialize_struct(
            "CardCatalog",
            1 + usize::from(!self.printing_names.is_empty())
                + usize::from(self.type_words.is_some()),
        )?;
        fields.serialize_field("defs", &self.defs)?;
        if self.printing_names.is_empty() {
            fields.skip_field("printing_names")?;
        } else {
            fields.serialize_field("printing_names", &self.printing_names)?;
        }
        if let Some(texts) = &self.type_words {
            fields.serialize_field("type_words", &texts.destinations)?;
        }
        fields.end()
    }
}

impl<'de> Deserialize<'de> for CardCatalog {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename = "CardCatalog")]
        struct Source {
            defs: Vec<CardDef>,
            #[serde(default)]
            printing_names: BTreeMap<String, CardDefId>,
            #[serde(default)]
            type_words: BTreeSet<CreatureType>,
        }
        let src = Source::deserialize(d)?;
        let mut catalog = CardCatalog {
            defs: src.defs,
            printing_names: src.printing_names,
            ..CardCatalog::default()
        };
        catalog.observe_combat_sources(0);
        if !catalog.type_word_destinations().is_subset(&src.type_words) {
            return Err(serde::de::Error::custom("missing text change destination"));
        }
        catalog
            .prepare_type_words(&src.type_words)
            .map_err(serde::de::Error::custom)?;
        Ok(catalog)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Texts {
    destinations: BTreeSet<CreatureType>,
    // D-2526. Deferred lists refer to original printed positions,
    // including when other parts of the card acquire a different ID.
    deferred: BTreeSet<AbilityId>,
    entries: Vec<(CardDefId, CardDef)>,
    transitions: BTreeMap<CardDefId, Vec<(TypeWord, CardDefId)>>,
}

impl Texts {
    pub(super) fn definition(&self, id: CardDefId) -> &CardDef {
        &self.entries[(id.0 - FIRST) as usize].1
    }

    pub(super) fn token(&self, key: &str) -> Option<CardDefId> {
        let i = key.strip_prefix(PREFIX)?.parse::<usize>().ok()?;
        let (_, definition) = self.entries.get(i)?;
        (definition.token && definition.key.as_deref() == Some(key))
            .then_some(CardDefId(FIRST + i as u32))
    }

    fn next(&self, card: CardDefId, word: TypeWord) -> CardDefId {
        self.transitions
            .get(&card)
            .and_then(|changes| changes.iter().find(|(w, _)| *w == word))
            .map_or(card, |&(_, changed)| changed)
    }
}

impl Mode {
    /// D-1689. Only a single creature and a simple control change
    /// preceding the word choice. This shape is checked on import.
    pub fn type_word_destination(&self) -> Option<CreatureType> {
        if self.targets != [TargetFilter::Creature] || !self.groups.is_empty() {
            return None;
        }
        let Effect::Seq(seq) = &self.effect else {
            return None;
        };
        let [
            Effect::Apply {
                what: ObjRef::Target(0),
                effects,
                until_end_of_turn: false,
            },
            Effect::ChangeTypeWord { to },
        ] = seq.as_slice()
        else {
            return None;
        };
        (effects == &[ContinuousEffect::GainControl]).then_some(*to)
    }
}

impl CardCatalog {
    fn type_word_destinations(&self) -> BTreeSet<CreatureType> {
        self.defs
            .iter()
            .flat_map(|def| def.abilities.iter().chain(&def.granted))
            .filter_map(|a| match a {
                AbilityDef::Spell(body)
                | AbilityDef::KickedSpell(body)
                | AbilityDef::AlternativeCost(AltCost {
                    kind: AltKind::Cleave(body),
                    ..
                }) => Some(body),
                _ => None,
            })
            .flat_map(Body::modes)
            .filter_map(Mode::type_word_destination)
            .collect()
    }

    /// After importing all spells and referenced tokens, and before
    /// sharing this immutable catalog with a game.
    pub fn prepare_rule_text(&mut self) -> Result<(), String> {
        self.prepare_type_words(&self.type_word_destinations())
    }

    /// CR 607.5. A text change does not create new printed abilities
    /// for the purposes of links or activation limits.
    pub fn printed_text(&self, id: CardDefId) -> CardDefId {
        if id.0 >= FIRST
            && id.0 < CardDefId::FACE_DOWN_HORROR.0
            && let Some((original, _)) = self
                .type_words
                .as_ref()
                .and_then(|t| t.entries.get((id.0 - FIRST) as usize))
        {
            return *original;
        }
        id
    }

    pub fn printed_ability(&self, mut id: AbilityId) -> AbilityId {
        id.card = self.printed_text(id.card);
        id
    }

    /// The ability in its changed wording, including quoted grants and
    /// tokens it refers to. Its source and printed position stay fixed.
    pub fn change_type_word(&self, ability: &mut AbilityId, word: TypeWord) {
        if let Some(texts) = &self.type_words {
            let next = texts.next(ability.card, word);
            if next != ability.card {
                let before = self.get(ability.card);
                let after = self.get(next);
                if before.ability(*ability) != after.ability(*ability)
                    || before.granted != after.granted
                {
                    ability.card = next;
                }
            }
        }
    }

    /// CR 612.2. Some large subtype lists need the ordered words
    /// of the object, in addition to the ordinary catalog entry.
    pub fn has_deferred_filters(&self) -> bool {
        self.type_words
            .as_ref()
            .is_some_and(|t| !t.deferred.is_empty())
    }

    pub fn deferred_filter(&self, id: AbilityId) -> bool {
        self.type_words
            .as_ref()
            .is_some_and(|t| t.deferred.contains(&self.printed_ability(id)))
    }

    /// CR 612.2–3. Project the edited static filter on demand.
    /// The same result is used by the layer walk and public views.
    /// The printed ability ID and all catalog entries stay immutable.
    pub fn edited_static(&self, id: AbilityId, words: &[TypeWord]) -> Option<AbilityDef> {
        if words.is_empty() || !self.deferred_filter(id) {
            return None;
        }
        let mut ability = self.ability(id).clone();
        let AbilityDef::Static {
            affected: Affected::All(s),
            ..
        } = &mut ability
        else {
            unreachable!("deferred filters are static selections");
        };
        for &word in words {
            word.change_subtypes(&mut s.subtypes);
        }
        (self.ability(id) != &ability).then_some(ability)
    }

    /// Compile the closure for just the replacement words this game
    /// can produce. The type line of an existing object is handled in
    /// layer 3. Only a token *instruction* needs a changed token template.
    /// Invalid or pathological data must fail at load time, never midgame.
    pub fn prepare_type_words(
        &mut self,
        destinations: &BTreeSet<CreatureType>,
    ) -> Result<(), String> {
        self.type_words = None;
        if destinations.is_empty() {
            return Ok(());
        }
        let mut texts = Texts {
            destinations: destinations.clone(),
            ..Texts::default()
        };
        let mut templates = BTreeMap::new();
        let mut pending = Vec::new();
        for (i, def) in self.defs.iter().enumerate() {
            let id = CardDefId(i as u32);
            if def.key.as_deref().unwrap_or(&def.name).starts_with(PREFIX) {
                return Err("the template key is reserved for generated text".into());
            }
            if def.token && def.face_of.is_none() {
                templates.insert(def.key.as_ref().unwrap_or(&def.name).clone(), id);
            }
            let mut words = References::default();
            // CR 612.2. Long lists can generate more variants than
            // the rest of the catalog combined. Only the selector's
            // type words are deferred. Keep all other traversal.
            if !def.token {
                for (index, a) in def.abilities.iter().enumerate() {
                    if defer_types(a, destinations) {
                        let index =
                            u16::try_from(index).map_err(|_| "too many printed abilities")?;
                        texts.deferred.insert(AbilityId::printed(id, index));
                    }
                }
            }
            visit_definition(&mut def.clone(), &mut words, id, &texts.deferred);
            if !words.types.is_empty() || !words.tokens.is_empty() {
                pending.push((id, words));
            }
        }
        // Visit nested token definitions before the instructions that
        // make those tokens. An unresolved cycle would need recursion.
        let mut waiting: BTreeSet<_> = pending
            .iter()
            .filter(|(id, _)| self.get(*id).token)
            .map(|&(id, _)| id)
            .collect();
        while !pending.is_empty() {
            let n = pending.len();
            let mut rest = Vec::new();
            for (id, mut words) in pending {
                if words
                    .tokens
                    .iter()
                    .any(|key| templates.get(key).is_some_and(|t| waiting.contains(t)))
                {
                    rest.push((id, words));
                    continue;
                }
                for key in &words.tokens {
                    let Some(&template) = templates.get(key) else {
                        return Err(format!("unknown creature token template {key:?}"));
                    };
                    if let Some(alternatives) = texts.transitions.get(&template) {
                        words.types.extend(alternatives.iter().map(|(w, _)| w.from));
                    }
                }
                texts.expand(id, self.get(id), &words.types, destinations, &templates)?;
                waiting.remove(&id);
            }
            if rest.len() == n {
                return Err("cyclic token text".into());
            }
            pending = rest;
        }
        self.type_words = Some(Box::new(texts));
        Ok(())
    }
}

impl Texts {
    fn expand(
        &mut self,
        base: CardDefId,
        printed: &CardDef,
        words: &BTreeSet<CreatureType>,
        destinations: &BTreeSet<CreatureType>,
        templates: &BTreeMap<String, CardDefId>,
    ) -> Result<(), String> {
        if words.is_empty() {
            return Ok(());
        }
        // Breadth first, interning equivalent results (including two
        // independent changes made in the opposite order). A change
        // can itself introduce the input word of a subsequent one.
        let mut versions = alloc::vec![base];
        let mut current = 0;
        while current < versions.len() {
            let input = versions[current];
            current += 1;
            for &from in words.union(destinations) {
                for &to in destinations {
                    if from == to {
                        continue;
                    }
                    let word = TypeWord { from, to };
                    let mut changed = if input == base {
                        printed.clone()
                    } else {
                        self.definition(input).clone()
                    };
                    // A generated key identifies the result, not a
                    // difference in the printed template.
                    changed.key.clone_from(&printed.key);
                    let mut replace = Replace {
                        word,
                        texts: self,
                        templates,
                    };
                    if changed.token && !is_named(&changed) {
                        replace.implicit_name(&mut changed);
                    }
                    visit_definition(&mut changed, &mut replace, base, &self.deferred);
                    if changed.token {
                        let mut seen = BTreeSet::new();
                        changed
                            .creature_types
                            .retain(|kind| seen.insert(kind.clone()));
                    }
                    let existing = versions.iter().copied().find(|&id| {
                        if id == base {
                            return printed == &changed;
                        }
                        let d = self.definition(id);
                        if changed.token {
                            changed.key.clone_from(&d.key);
                        }
                        d == &changed
                    });
                    let result = if let Some(id) = existing {
                        id
                    } else {
                        let i = self.entries.len();
                        if i >= MAX_DEFINITIONS || versions.len() >= MAX_PER_FACE {
                            return Err(format!(
                                "{} needs too many creature-type text variants",
                                printed.name
                            ));
                        }
                        if changed.token {
                            changed.key = Some(format!("{PREFIX}{i}"));
                        }
                        let id = CardDefId(FIRST + i as u32);
                        self.entries.push((base, changed));
                        versions.push(id);
                        id
                    };
                    if input != result {
                        self.transitions
                            .entry(input)
                            .or_default()
                            .push((word, result));
                    }
                }
            }
        }
        Ok(())
    }
}

fn is_named(def: &CardDef) -> bool {
    def.key
        .as_deref()
        .is_some_and(|key| key.starts_with(NAMED_TOKEN_PREFIX))
}

/// A single replacement destination can already produce one
/// distinct subset for every choice of input words. Keep the old
/// order of generated IDs whenever the old catalog could fit.
/// Only defer selectors of later-layer bonuses. Earlier effects
/// can already have locked their subjects before layer 3.
fn defer_types(a: &AbilityDef, destinations: &BTreeSet<CreatureType>) -> bool {
    let AbilityDef::Static {
        affected: Affected::All(s),
        effects,
        ..
    } = a
    else {
        return false;
    };
    let bits = MAX_PER_FACE.ilog2() as usize;
    if s.subtypes.len() <= bits
        || s.subtypes == OUTLAW_TYPES
        || !effects
            .iter()
            .all(|e| matches!(e, ContinuousEffect::ModifyPT(..)))
    {
        return false;
    }
    let types: BTreeSet<_> = s
        .subtypes
        .iter()
        .filter_map(|t| CreatureType::named(t))
        .collect();
    destinations
        .iter()
        .any(|to| types.len() - usize::from(types.contains(to)) > bits)
}

fn visit_definition(
    def: &mut CardDef,
    v: &mut dyn Visitor,
    base: CardDefId,
    deferred: &BTreeSet<AbilityId>,
) {
    if def.token && !is_named(def) {
        def.creature_types.words(v);
        def.keywords.words(v);
    }
    for (index, a) in def.abilities.iter_mut().enumerate() {
        if !deferred.is_empty()
            && let AbilityDef::Static {
                affected: Affected::All(s),
                ..
            } = a
            && deferred.contains(&AbilityId::printed(base, index as u16))
        {
            let types = core::mem::take(&mut s.subtypes);
            a.words(v);
            let AbilityDef::Static {
                affected: Affected::All(s),
                ..
            } = a
            else {
                unreachable!("visiting words preserves the ability kind");
            };
            s.subtypes = types;
        } else {
            a.words(v);
        }
    }
    def.granted.words(v);
}

#[derive(Default)]
struct References {
    types: BTreeSet<CreatureType>,
    tokens: BTreeSet<String>,
}

impl Visitor for References {
    fn creature_type(&mut self, kind: &mut CreatureType) {
        self.types.insert(*kind);
    }
    fn token(&mut self, key: &mut String) {
        if !key.starts_with(NAMED_TOKEN_PREFIX) {
            self.tokens.insert(key.clone());
        }
    }
    fn army(&mut self, key: &mut String, kind: &mut CreatureType) {
        self.creature_type(kind);
        self.token(key);
    }
}

struct Replace<'a> {
    word: TypeWord,
    texts: &'a Texts,
    templates: &'a BTreeMap<String, CardDefId>,
}

impl Replace<'_> {
    // CR 111.4, 612.2a. Only a generated name follows the
    // creature types. A specifically named token keeps its name.
    fn implicit_name(&self, def: &mut CardDef) {
        let suffix = if def.name.ends_with(" Token") {
            " Token"
        } else {
            ""
        };
        let mut words = split_subtypes(def.name.strip_suffix(suffix).unwrap_or(&def.name));
        if words.len()
            == def
                .creature_types
                .iter()
                .filter(|s| is_creature_type(s))
                .count()
            && words
                .iter()
                .all(|s| is_creature_type(s) && def.creature_types.contains(s))
        {
            self.word.change_subtypes(&mut words);
            def.name = format!("{}{suffix}", words.join(" "));
        }
    }
}

impl Visitor for Replace<'_> {
    fn creature_type(&mut self, kind: &mut CreatureType) {
        if *kind == self.word.from {
            *kind = self.word.to;
        }
    }
    fn token(&mut self, key: &mut String) {
        if key.starts_with(NAMED_TOKEN_PREFIX) {
            return;
        }
        let Some(input) = self
            .texts
            .token(key)
            .or_else(|| self.templates.get(key).copied())
        else {
            return;
        };
        let result = self.texts.next(input, self.word);
        if result != input {
            // Changing a word back to its original type restores the
            // original token key, even for a key that is also a name.
            *key = if result.0 >= FIRST {
                self.texts
                    .definition(result)
                    .key
                    .clone()
                    .expect("generated token key")
            } else {
                self.templates
                    .iter()
                    .find(|&(_, id)| *id == result)
                    .expect("original token")
                    .0
                    .to_string()
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn kind(name: &str) -> CreatureType {
        CreatureType::named(name).unwrap()
    }
    fn word(name: &str) -> TypeWord {
        TypeWord {
            from: kind(name),
            to: kind("Vampire"),
        }
    }
    fn named_selector() -> AbilityDef {
        AbilityDef::CostReduction {
            spells: Selector {
                subtypes: vec!["Elf".into()],
                not_subtypes: vec!["Cat".into()],
                names: vec!["Elf".into()],
                not_name: Some("Cat".into()),
                keywords: vec![Keyword::Protection(Quality::CreatureType(kind("Elf")))],
                ..Selector::default()
            },
            amount: 1,
            anyone: false,
        }
    }
    fn passive(name: &str) -> CardDef {
        CardDef {
            name: name.into(),
            abilities: vec![named_selector()],
            granted: vec![named_selector()],
            ..CardDef::default()
        }
    }
    fn maker(key: &str) -> AbilityDef {
        AbilityDef::Spell(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CreateToken {
                count: Amount::Fixed(1),
                token: key.into(),
                who: PlayerRef::You,
            },
        }))
    }
    fn created(cat: &CardCatalog, ability: AbilityId) -> CardDefId {
        let AbilityDef::Spell(Body::Effect(Mode {
            effect: Effect::CreateToken { token, .. },
            ..
        })) = cat.ability(ability)
        else {
            panic!()
        };
        cat.find(token).unwrap()
    }

    #[test]
    fn text_words_and_negative_references_but_not_names() {
        let mut cat = CardCatalog::default();
        let first = cat.add(passive("Test Elf"));
        let second = cat.add(passive("Test Cat"));
        let plain = cat.clone();
        cat.prepare_type_words(&BTreeSet::new()).unwrap();
        assert_eq!(cat, plain);
        cat.prepare_type_words(&[kind("Vampire")].into()).unwrap();
        assert_eq!(cat.defs, plain.defs);
        assert_eq!(cat.card_name_choices(), plain.card_name_choices());
        assert_eq!(cat.find("Test Cat"), Some(second));
        for mut id in [AbilityId::printed(first, 0), AbilityId::granted(first, 0)] {
            let initial = id;
            cat.change_type_word(&mut id, word("Fox"));
            assert_eq!(id, initial);
            cat.change_type_word(&mut id, word("Elf"));
            assert_ne!(id, initial);
            assert_eq!(cat.printed_text(id.card), first);
            assert_eq!(cat.get(id.card).name, "Test Elf");
            let AbilityDef::CostReduction { spells, .. } = cat.ability(id) else {
                panic!()
            };
            assert_eq!(spells.subtypes, ["Vampire"]);
            assert_eq!(spells.not_subtypes, ["Cat"]);
            assert_eq!(spells.names, ["Elf"]);
            assert_eq!(spells.not_name.as_deref(), Some("Cat"));
            assert_eq!(
                spells.keywords,
                [Keyword::Protection(Quality::CreatureType(kind("Vampire")))]
            );
            cat.change_type_word(&mut id, word("Cat"));
            let AbilityDef::CostReduction { spells, .. } = cat.ability(id) else {
                panic!()
            };
            assert_eq!(spells.not_subtypes, ["Vampire"]);
            let mut other = initial;
            for name in ["Cat", "Elf", "Cat", "Vampire"] {
                cat.change_type_word(&mut other, word(name));
            }
            assert_eq!(id, other);
        }
        let saved = serde_json::to_vec(&cat).unwrap();
        assert_eq!(cat, serde_json::from_slice(&saved).unwrap());
        cat.prepare_type_words(&[kind("Vampire")].into()).unwrap();
        assert_eq!(saved, serde_json::to_vec(&cat).unwrap());
    }

    #[test]
    fn generated_token_names_follow_the_types_but_explicit_names_do_not() {
        let mut cat = CardCatalog::default();
        let source = cat.add(CardDef {
            name: "Test Orchard".into(),
            abilities: vec![maker("seed"), maker("friend"), maker("card/Test Elf")],
            ..CardDef::default()
        });
        for (key, name) in [
            ("seed", "Elf Token"),
            ("friend", "Test Elf"),
            ("card/Test Elf", "Test Elf"),
        ] {
            cat.add(CardDef {
                name: name.into(),
                key: Some(key.into()),
                token: true,
                creature_types: vec!["Elf".into()],
                ..CardDef::default()
            });
        }
        cat.prepare_type_words(&[kind("Vampire")].into()).unwrap();
        for (index, name, subtype) in [
            (0, "Vampire Token", "Vampire"),
            (1, "Test Elf", "Vampire"),
            (2, "Test Elf", "Elf"),
        ] {
            let mut ability = AbilityId::printed(source, index);
            cat.change_type_word(&mut ability, word("Elf"));
            let template = cat.get(created(&cat, ability));
            assert_eq!(template.creature_types, [subtype]);
            assert_eq!(template.name, name);
        }
        assert_eq!(cat.get(cat.find("seed").unwrap()).name, "Elf Token");
        assert_eq!(cat.find("Vampire Token"), None);
    }

    #[test]
    fn only_oversized_bonus_lists_need_the_objects_words() {
        for count in [8, 9, 18] {
            let types: Vec<_> = CreatureType::all()
                .filter(|t| *t != kind("Vampire"))
                .take(count)
                .map(|t| t.name().to_string())
                .collect();
            let mut cat = CardCatalog::default();
            let card = cat.add(CardDef {
                name: "Test Filter".into(),
                abilities: vec![AbilityDef::Static {
                    affected: Affected::All(Selector {
                        subtypes: types.clone(),
                        ..Selector::default()
                    }),
                    effects: vec![ContinuousEffect::ModifyPT(1, 1)],
                    only_if: None,
                }],
                ..CardDef::default()
            });
            cat.prepare_type_words(&[kind("Vampire")].into()).unwrap();
            let original = AbilityId::printed(card, 0);
            let mut id = original;
            let change = word(&types[0]);
            cat.change_type_word(&mut id, change);
            let entries = cat.type_words.as_ref().unwrap().entries.len();
            if count == 8 {
                assert_eq!(entries, MAX_PER_FACE - 1);
                assert_ne!(id, original);
                assert_eq!(cat.printed_ability(id), original);
                assert!(!cat.has_deferred_filters());
                assert!(cat.edited_static(id, &[change]).is_none());
            } else {
                assert_eq!(entries, 0);
                assert_eq!(id, original);
                assert!(cat.deferred_filter(id));
                assert!(cat.edited_static(id, &[]).is_none());
                let new = cat.edited_static(id, &[change]).unwrap();
                assert_ne!(cat.ability(original), &new);
                assert_eq!(cat.type_words.as_ref().unwrap().entries.len(), 0);
            }
        }
    }

    #[test]
    fn excessive_per_face_expansion_rejected_at_construction() {
        let mut cat = CardCatalog::default();
        let many = CreatureType::all().take(9).collect();
        cat.add(CardDef {
            name: "Test Many".into(),
            abilities: vec![AbilityDef::AdditionalCreatureTypes(many)],
            ..CardDef::default()
        });
        let error = cat
            .prepare_type_words(&[kind("Vampire")].into())
            .unwrap_err();
        assert!(error.contains("too many"));
        assert!(cat.type_words.is_none());
    }

    #[test]
    fn non_type_words_malformed_references_and_cycles() {
        let mut cat = CardCatalog::default();
        let source = cat.add(CardDef {
            name: "Test Crew".into(),
            abilities: vec![AbilityDef::CostReduction {
                spells: Selector {
                    subtypes: OUTLAW_TYPES.map(String::from).into(),
                    ..Selector::default()
                },
                amount: 1,
                anyone: false,
            }],
            ..CardDef::default()
        });
        let set = [kind("Vampire")].into();
        cat.prepare_type_words(&set).unwrap();
        let mut id = AbilityId::printed(source, 0);
        cat.change_type_word(&mut id, word("Rogue"));
        assert_eq!(id.card, source);
        cat.add(CardDef {
            token: true,
            name: "Test Circle".into(),
            key: Some("a".into()),
            abilities: vec![maker("b")],
            ..CardDef::default()
        });
        assert!(cat.prepare_type_words(&set).is_err());
        cat.add(CardDef {
            token: true,
            name: "Test Loop".into(),
            key: Some("b".into()),
            abilities: vec![maker("a")],
            ..CardDef::default()
        });
        assert!(cat.prepare_type_words(&set).is_err());
    }
}
