//! Deck construction and companion eligibility. See D-221, D-464 and D-1220.
use crate::{
    AbilityDef, CardCatalog, CardDef, CardDefId, CardType, CommanderRule, KeepByType, Keyword,
    Layout, color_identity,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec,
    vec::Vec,
};
use serde::{Deserialize, Serialize};

/// CR 702.139b. Only a requirement of an outside card is binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CompanionRequirement {
    PermanentsAtMostTwo,
    ActivatedPermanents,
    UniqueManaSymbols,
    EvenManaValues,
    TwentyExtraCards,
    ListedCreatureTypes,
    NonlandsAtLeastThree,
    OddNonlands,
    DistinctNonlandNames,
    SharedNonlandType,
}

impl CompanionRequirement {
    pub fn description(self) -> &'static str {
        match self {
            Self::PermanentsAtMostTwo => {
                "Every permanent card in your starting deck must have mana value 2 or less."
            }
            Self::ActivatedPermanents => {
                "Every permanent card in your starting deck must have an activated ability."
            }
            Self::UniqueManaSymbols => {
                "No mana symbol may appear twice in the mana cost of any one card in your starting deck."
            }
            Self::EvenManaValues => "Every card in your starting deck must have even mana value.",
            Self::ListedCreatureTypes => {
                "Each creature card in your starting deck must have a Cat, Elemental, Nightmare, Dinosaur, or Beast subtype."
            }
            Self::NonlandsAtLeastThree => {
                "Every nonland card in your starting deck must have mana value 3 or greater."
            }
            Self::OddNonlands => {
                "Every nonland card in your starting deck must have odd mana value."
            }
            Self::DistinctNonlandNames => {
                "No two nonland cards in your starting deck may share a name."
            }
            Self::SharedNonlandType => {
                "One card type must be shared by all nonland cards in your starting deck."
            }
            Self::TwentyExtraCards => {
                "Your starting deck must exceed the minimum deck size by at least twenty cards."
            }
        }
    }

    fn allows(self, d: &CardDef) -> bool {
        let permanent = || KeepByType::PERMANENT_TYPES.iter().any(|&t| d.has_type(t));
        let value = || d.mana_cost.as_ref().map_or(0, |c| c.mana_value());
        match self {
            Self::PermanentsAtMostTwo => !permanent() || value() <= 2,
            Self::EvenManaValues => value().is_multiple_of(2),
            Self::TwentyExtraCards | Self::DistinctNonlandNames | Self::SharedNonlandType => true,
            Self::OddNonlands => d.has_type(CardType::Land) || !value().is_multiple_of(2),
            Self::NonlandsAtLeastThree => d.has_type(CardType::Land) || value() >= 3,
            Self::ListedCreatureTypes => {
                let allowed = |name: &str| {
                    matches!(
                        name,
                        "Cat" | "Elemental" | "Nightmare" | "Dinosaur" | "Beast"
                    )
                };
                !starting_type(d,CardType::Creature)
                    || d.keywords.contains(&Keyword::Changeling)
                    || d.creature_types.iter().any(|s|allowed(s))
                    || d.abilities.iter().any(|a| matches!(a,AbilityDef::CreatureOutsideBattlefield{subtype,..} if allowed(subtype.name())))
            }
            Self::UniqueManaSymbols => {
                // CR 709.4b. Even two equal numeric symbols count
                // separately across halves.
                let mut seen = Vec::new();
                ordinary_parts(d)
                    .flat_map(|f| f.mana_cost.iter().flat_map(|c| &c.symbols))
                    .all(|s| {
                        if seen.contains(s) {
                            false
                        } else {
                            seen.push(*s);
                            true
                        }
                    })
            }
            Self::ActivatedPermanents => {
                !permanent()
                    || ordinary_parts(d).any(|part| {
                        !part.land_types.is_empty()
                            || part.abilities.iter().any(|a| {
                                matches!(
                                    a,
                                    AbilityDef::Mana { .. }
                                        | AbilityDef::Activated { .. }
                                        | AbilityDef::ExileHandForMana(_)
                                )
                            })
                    })
            }
        }
    }
}

fn starting_type(d: &CardDef, ty: CardType) -> bool {
    d.has_type(ty)
        || (ty == CardType::Creature
            && d.abilities
                .iter()
                .any(|a| matches!(a, AbilityDef::CreatureOutsideBattlefield { .. })))
}

fn ordinary_parts(d: &CardDef) -> impl Iterator<Item = &CardDef> {
    // CR 709.4, 712.8. The combined split definition supplies
    // types and mana value, the two halves supply rules and symbols.
    if d.layout == Layout::Split {
        d.faces.as_slice()
    } else {
        core::slice::from_ref(d)
    }
    .iter()
}

/// A deck before any commander moves to the command zone (CR 103.2b).
/// The cards in `library` exclude all three individually registered slots.
#[derive(Clone, Copy, Debug)]
pub struct StartingDeck<'a> {
    pub library: &'a [CardDefId],
    pub commander: Option<CardDefId>,
    pub partner: Option<CardDefId>,
    pub companion: Option<CardDefId>,
}

impl StartingDeck<'_> {
    fn cards(&self) -> impl Iterator<Item = CardDefId> + '_ {
        self.library
            .iter()
            .copied()
            .chain(self.commander)
            .chain(self.partner)
    }

    /// Check construction and any registered companion. Format ban
    /// lists and a general sideboard are outside this representation.
    pub fn problems(&self, catalog: &CardCatalog, commander_format: bool) -> Vec<String> {
        if !self.all_known(catalog) {
            return vec!["a deck contains an unknown card".into()];
        }
        let mut p = Vec::new();
        let mut identity = Vec::new();
        let n = self.cards().count();
        if commander_format {
            let Some(cmd) = self.commander else {
                return vec!["a Commander deck needs a commander (CR 903.3)".into()];
            };
            let c = catalog.get(cmd);
            identity = color_identity(c);
            if let Some(partner) = self.partner {
                let other = catalog.get(partner);
                if !c.can_partner(other) {
                    p.push(format!(
                        "{} and {} can't be co-commanders (CR 702.124)",
                        c.name, other.name
                    ));
                }
                identity.extend(color_identity(other));
            } else if !c.can_command() {
                p.push(format!("{} can't be a sole commander (CR 903.3)", c.name));
            }
            if n != 100 {
                p.push(format!(
                    "{n} cards including commanders must be exactly 100 (CR 903.5a)"
                ));
            }
        } else {
            if self.commander.is_some() || self.partner.is_some() {
                p.push("a constructed deck cannot designate commanders".into());
            }
            if self.library.len() < 60 {
                p.push("a constructed deck needs at least 60 cards (CR 100.2a)".into());
            }
        }

        let mut counts = BTreeMap::new();
        for (id, outside) in self
            .cards()
            .map(|id| (id, false))
            .chain(self.companion.map(|id| (id, true)))
        {
            let d = catalog.get(id);
            if d.token {
                p.push(format!("{} is a token definition", d.name));
            }
            if d.face_of.is_some() {
                p.push(format!("{} is a face of another card, not a card", d.name));
            }
            let count = counts.entry(d.name.as_str()).or_insert(0usize);
            *count += 1;
            if outside && commander_format {
                if *count > 1 {
                    p.push(format!(
                        "{} shares a name with a starting card (CR 903.11a)",
                        d.name
                    ));
                }
            } else if let Some(limit) = d.deck_copy_limit(if commander_format { 1 } else { 4 })
                && *count > limit as usize
            {
                p.push(if limit == 1 {
                    format!("more than one {} (CR 903.5b)", d.name)
                } else if !commander_format && limit == 4 {
                    format!(
                        "more than four {} including the companion (CR 100.4a)",
                        d.name
                    )
                } else {
                    format!("more than {limit} copies of {} (CR 113.6n, 903.5b)", d.name)
                });
            }
            if !commander_format {
                continue;
            }
            if let Some(bad) = color_identity(d)
                .into_iter()
                .find(|x| !identity.contains(x))
            {
                let rule = if outside { "903.11a" } else { "903.5c" };
                p.push(format!(
                    "{} has {bad:?} outside the commander's color identity (CR {rule})",
                    d.name
                ));
            }
            if !outside
                && let Some(t) = d
                    .land_types
                    .iter()
                    .find(|t| !identity.contains(&t.produces()))
            {
                p.push(format!(
                    "{} has the basic land type {t:?} (CR 903.5d)",
                    d.name
                ));
            }
        }
        p.extend(self.companion_problems(catalog, commander_format));
        p
    }

    fn all_known(&self, catalog: &CardCatalog) -> bool {
        self.cards()
            .chain(self.companion)
            .all(|id| (id.0 as usize) < catalog.defs.len())
    }

    /// CR 103.2b, 702.139, 728. The companion must still qualify
    /// after a restart. Do not reapply format deck construction limits
    /// to a deck with cards excluded by the restarting effect.
    pub fn can_reveal_companion(&self, catalog: &CardCatalog, commander_format: bool) -> bool {
        self.companion.is_some()
            && self.all_known(catalog)
            && self
                .companion_problems(catalog, commander_format)
                .is_empty()
    }

    fn companion_problems(&self, catalog: &CardCatalog, commander_format: bool) -> Vec<String> {
        let mut p = Vec::new();
        let n = self.cards().count();
        if let Some(id) = self.companion {
            let card = catalog.get(id);
            let mut requirements = card.abilities.iter().filter_map(|a| match a {
                AbilityDef::Commander(CommanderRule::Companion(r)) => Some(*r),
                _ => None,
            });
            let (Some(rule), None) = (requirements.next(), requirements.next()) else {
                p.push(format!(
                    "{} requires one companion ability (CR 702.139)",
                    card.name
                ));
                return p;
            };
            // CR 201.2, 205.2. Split names are checked individually.
            // There must be a single type common to the whole group.
            let nonlands = || {
                self.cards()
                    .map(|id| catalog.get(id))
                    .filter(|d| !d.has_type(CardType::Land))
            };
            let valid_group = match rule {
                CompanionRequirement::DistinctNonlandNames => {
                    let mut seen = BTreeSet::new();
                    nonlands()
                        .flat_map(ordinary_parts)
                        .all(|d| !d.name.is_empty() && seen.insert(d.name.as_str()))
                }
                CompanionRequirement::SharedNonlandType => CardType::SPELL_TYPES
                    .iter()
                    .any(|&ty| nonlands().all(|d| starting_type(d, ty))),
                _ => true,
            };
            if !valid_group {
                p.push(format!("{}: {}", card.name, rule.description()));
            }
            if rule == CompanionRequirement::TwentyExtraCards
                && n < if commander_format { 120 } else { 80 }
            {
                p.push(format!("{}: {}", card.name, rule.description()));
            }
            if let Some(other) = self
                .cards()
                .map(|id| catalog.get(id))
                .find(|d| !rule.allows(d))
            {
                p.push(format!(
                    "{} cannot be a companion with {}. {}",
                    card.name,
                    other.name,
                    rule.description()
                ));
            }
        }
        p
    }
}
