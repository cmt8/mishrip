//! Card database: loads RON card scripts and deck lists, validates them, and compiles a
//! [`CardCatalog`] for the engine (spec §7). A malformed or semantically wrong script fails
//! **at load time** with its file path, never at game time.
//!
//! Two kinds of card file: self-contained scripts ([`CardScript`]: invented "Test …" cards,
//! token definitions, basic lands) and real-card scripts ([`real::RealCardScript`]: behaviour
//! only; printed data comes from the Scryfall cache, [`scryfall`]).

pub mod forge;
pub mod images;
pub mod real;
mod rules;
pub mod scryfall;
mod validation;

pub use validation::{costs::mana_countable, validate};

use card_model::{
    AbilityDef, Body, CardCatalog, CardDef, CardDefId, CardScript, Effect, ReplaceWith,
};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fmt;

/// A card or deck file: its repo-relative path (for error messages) and contents.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strictness {
    /// Unverified cards are rejected (the default for play; CLAUDE.md invariant 8).
    Strict,
    /// Unverified cards load (authoring and coverage tooling only).
    AllowUnverified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    pub path: String,
    pub msg: String,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.msg)
    }
}

impl std::error::Error for LoadError {}

fn err(path: &str, msg: impl Into<String>) -> LoadError {
    LoadError {
        path: path.into(),
        msg: msg.into(),
    }
}

/// Parse one card script without validating it.
pub fn parse_script(src: Source<'_>) -> Result<CardScript, LoadError> {
    ron::from_str(src.text).map_err(|e| err(src.path, e.to_string()))
}

/// Load, validate and compile self-contained card scripts into a catalog (in source order).
pub fn load_catalog(
    sources: &[Source<'_>],
    strictness: Strictness,
) -> Result<CardCatalog, Vec<LoadError>> {
    load_full_catalog(sources, &[], &scryfall::ScryfallData::default(), strictness)
}

/// Like [`load_catalog`], then appends the real cards in `scripts` (in source order),
/// compiled against the printed data in `data`. Self-contained cards keep their ids.
pub fn load_full_catalog(
    sources: &[Source<'_>],
    scripts: &[Source<'_>],
    data: &scryfall::ScryfallData,
    strictness: Strictness,
) -> Result<CardCatalog, Vec<LoadError>> {
    let mut errors = Vec::new();
    let mut entries: Vec<(&str, CardScript)> = Vec::new();
    for src in sources {
        match parse_script(*src) {
            Ok(s) => entries.push((src.path, s)),
            Err(e) => errors.push(e),
        }
    }
    for src in scripts {
        match compile_real(*src, data) {
            Ok(s) => entries.push((src.path, s)),
            Err(mut e) => errors.append(&mut e),
        }
    }
    let mut catalog = CardCatalog::default();
    let mut paths: Vec<&str> = Vec::new();
    let mut names = BTreeSet::new();
    for (path, script) in entries {
        let problems = validate(&script, strictness);
        // Definitions are found by key if they have one (tokens that share a name).
        let called = script.card.key.clone().unwrap_or(script.card.name.clone());
        if !names.insert(called.clone()) {
            errors.push(err(path, format!("duplicate card name {called:?}")));
        }
        if script.card.key.is_some() && !script.card.token {
            errors.push(err(path, "only token definitions have a key"));
        }
        if problems.is_empty() {
            catalog.add(script.card);
            paths.push(path);
        } else {
            errors.extend(problems.into_iter().map(|m| err(path, m)));
        }
    }
    // Second pass: CreateToken must name a token definition in the catalog.
    for (def, path) in catalog.defs.iter().zip(&paths) {
        for name in token_names(def) {
            match catalog.find(&name) {
                Some(id) if catalog.get(id).token => {}
                Some(_) => errors.push(err(path, format!("{name:?} is not a token definition"))),
                None => errors.push(err(path, format!("unknown token {name:?}"))),
            }
        }
        if def.token && def.mana_cost.is_some() {
            errors.push(err(path, "tokens have no mana cost (CR 111.3)"));
        }
    }
    if errors.is_empty()
        && let Err(message) = catalog.prepare_rule_text()
    {
        errors.push(err("catalog", message));
    }
    if errors.is_empty() {
        Ok(catalog)
    } else {
        Err(errors)
    }
}

/// Parse a real-card script without compiling it.
pub fn parse_real(src: Source<'_>) -> Result<real::RealCardScript, LoadError> {
    ron::from_str(src.text).map_err(|e| err(src.path, e.to_string()))
}

/// Parse a real-card script and compile it against its printed data.
pub fn compile_real(
    src: Source<'_>,
    data: &scryfall::ScryfallData,
) -> Result<CardScript, Vec<LoadError>> {
    let script = parse_real(src).map_err(|e| vec![e])?;
    let Some(card) = data.get(&script.name) else {
        return Err(vec![err(
            src.path,
            format!("{:?}: {}", script.name, scryfall::FETCH_HINT),
        )]);
    };
    match real::compile(&script, card) {
        Ok(card) => Ok(CardScript {
            verified: script.verified,
            tests: script.tests,
            card,
        }),
        Err(problems) => Err(problems.into_iter().map(|m| err(src.path, m)).collect()),
    }
}

fn bodies(def: &CardDef) -> Vec<&Body> {
    def.abilities
        .iter()
        .filter_map(|a| match a {
            AbilityDef::Gift { promised: b, .. }
            | AbilityDef::KickedSpell(b)
            | AbilityDef::Spell(b)
            | AbilityDef::Activated { body: b, .. }
            | AbilityDef::Triggered { body: b, .. } => Some(b),
            _ => None,
        })
        .collect()
}

fn token_names(def: &CardDef) -> Vec<String> {
    fn walk(e: &Effect, out: &mut Vec<String>) {
        match e {
            Effect::Venture => {
                out.extend(card_model::Dungeon::TOKENS.into_iter().map(String::from))
            }
            Effect::TakeInitiative { .. } => {
                out.push(card_model::UndercityRoom::TREASURE.into());
                out.push(card_model::UndercityRoom::SKELETON.into());
            }
            Effect::Seq(v) | Effect::Together(v) => v.iter().for_each(|x| walk(x, out)),
            Effect::ReturnOneDealer(x)
            | Effect::PayTargetEnergy(x)
            | Effect::May(x)
            | Effect::SurveilForResult { then: x, .. }
            | Effect::RemoveForResult { then: x, .. }
            | Effect::RemoveAllButForResult { then: x, .. }
            | Effect::RemoveAmongForResult { then: x, .. }
            | Effect::RemoveChosenForResult { then: x, .. }
            | Effect::UnlessTapEntrant(x)
            | Effect::EachTarget(x)
            | Effect::Note(x)
            | Effect::GrantCreatedTokens { create: x, .. }
            | Effect::ChooseOpponent(card_model::OpponentAction::ShareTokens(x))
            | Effect::If { then: x, .. }
            | Effect::PlayerMay { effect: x, .. } => walk(x, out),
            Effect::RollDice(roll) => roll.instructions().for_each(|e| walk(e, out)),
            Effect::ChooseCoinCount {
                won: then,
                lost: otherwise,
                ..
            }
            | Effect::FlipCoin {
                won_or_heads: then,
                lost_or_tails: otherwise,
                ..
            }
            | Effect::EachMayDiscardToDraw {
                on_match: then,
                on_other: otherwise,
                ..
            }
            | Effect::IfElse {
                then, otherwise, ..
            } => {
                walk(then, out);
                walk(otherwise, out);
            }
            Effect::FlipUntilStop(options) | Effect::ChooseOne { options, .. } => {
                options.iter().for_each(|x| walk(x, out))
            }
            Effect::PayForEachCounter { unpaid, .. } => walk(unpaid, out),
            Effect::Pay { paid, unpaid, .. }
            | Effect::IfDone {
                first: paid,
                then: unpaid,
            } => {
                walk(paid, out);
                walk(unpaid, out);
            }
            Effect::Vote(card_model::VoteRule::Counted(rule)) => {
                out.extend(rule.tokens().iter().map(|name| name.to_string()));
            }
            Effect::OpponentsChoose(card_model::OpponentChoices::Public(options)) => {
                for (_, outcome) in options {
                    if let card_model::GroupReward::SharedToken(token)
                    | card_model::GroupReward::DrawAndToken(token) = outcome
                    {
                        out.push(token.clone());
                    }
                }
            }
            Effect::Parley(
                card_model::ParleyReward::Token { token, .. }
                | card_model::ParleyReward::Investigate { token },
            )
            | Effect::Incubate { token, .. }
            | Effect::Investigate { token, .. }
            | Effect::Amass { token, .. }
            | Effect::EmpowerJace { token, .. }
            | Effect::DelayedTrigger {
                window: card_model::DelayWindow::ReflexiveTokens { token, .. },
                ..
            }
            | Effect::OfferTokens { token, .. }
            | Effect::RepeatTokenMill { token, .. }
            | Effect::CreateToken { token, .. }
            | Effect::CreateGoadedTokens { token, .. }
            | Effect::CreateTappedToken { token, .. }
            | Effect::PayToCopyHost { token, .. }
            | Effect::DiscoverForTokens { token, .. }
            | Effect::ExchangeLifeTotals(card_model::LifeExchange::TokenForDifference { token })
            | Effect::TokenWithDepartedCounters { token }
            | Effect::TokenThenMill { token, .. }
            | Effect::TokenForExileCost { token, .. }
            | Effect::BeholdForToken { token, .. }
            | Effect::ExileTopForToken { token, .. }
            | Effect::TokenUnlessSacrifice { token }
            | Effect::PlayNow {
                from:
                    card_model::PlaySource::ExiledOrToken { token }
                    | card_model::PlaySource::HandSharedTypeOrToken { token },
                ..
            }
            | Effect::LinkedOwnerTokens { token }
            | Effect::ExileForPowerTokens { token }
            | Effect::TokensForMoved { token, .. }
            | Effect::DistributeBenefits { token }
            | Effect::CreateBlockingToken { token }
            | Effect::TokenFights { token }
            | Effect::CreateAuraToken { token, .. }
            | Effect::LifeRoundsForTokens { token }
            | Effect::PayEnergyForToken { token }
            | Effect::CreateSizedToken { token, .. }
            | Effect::CreateAttackersPerOpponent { token, .. }
            | Effect::CreateAttackingToken { token, .. } => out.push(token.clone()),
            Effect::Fabricate(_) => out.push(card_model::SERVO_TOKEN.to_string()),
            Effect::Recruit => out.push(card_model::RECRUIT_TOKEN.to_string()),
            Effect::Endure { .. } => out.push(card_model::ENDURE_TOKEN.to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(token) = def.gift().and_then(|(g, _)| g.token()) {
        out.push(token.to_string());
    }
    for b in bodies(def) {
        for m in b.modes() {
            walk(&m.effect, &mut out);
        }
    }
    // "… plus a Food token", "… that many Angels instead" (D-073).
    for a in def.abilities.iter().chain(&def.granted) {
        if let AbilityDef::Replacement {
            with: ReplaceWith::ExileAndCreateToken(token),
            ..
        } = a
        {
            out.push(token.clone());
        }
        if let AbilityDef::Replacement {
            with:
                ReplaceWith::AddTokens { tokens, .. }
                | ReplaceWith::ReplaceTokens(tokens)
                | ReplaceWith::ChooseTokensInstead(tokens),
            ..
        } = a
        {
            out.extend(tokens.iter().cloned());
        }
        if let AbilityDef::Replacement {
            with:
                ReplaceWith::PreventThen {
                    effect:
                        card_model::AfterPrevention::Tokens(token)
                        | card_model::AfterPrevention::RemoveAndCreate { token, .. },
                    ..
                },
            ..
        } = a
        {
            out.push(token.clone());
        }
    }
    out
}

/// A deck list file: `DeckFile(name: "...", cards: [(12, "Forest"), ...])`.
#[derive(Clone, Debug, Deserialize)]
pub struct DeckFile {
    pub name: String,
    /// CR 903.3: the commander (Commander decks only), not counted in `cards`.
    #[serde(default)]
    pub commander: Option<String>,
    /// CR 702.124. A second commander is also outside the library.
    #[serde(default)]
    pub partner: Option<String>,
    /// CR 103.2b. Outside the starting deck, including in Commander.
    #[serde(default)]
    pub companion: Option<String>,
    pub cards: Vec<(u32, String)>,
}

/// Parse a deck list without resolving its card names.
pub fn parse_deck_file(src: Source<'_>) -> Result<DeckFile, LoadError> {
    ron::from_str(src.text).map_err(|e| err(src.path, e.to_string()))
}

/// A deck resolved against a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deck {
    pub name: String,
    pub commander: Option<CardDefId>,
    pub partner: Option<CardDefId>,
    pub companion: Option<CardDefId>,
    pub cards: Vec<CardDefId>,
}

/// Parse a deck list (with an optional commander) and resolve names against `catalog`.
pub fn load_deck_file(src: Source<'_>, catalog: &CardCatalog) -> Result<Deck, LoadError> {
    let deck: DeckFile = ron::from_str(src.text).map_err(|e| err(src.path, e.to_string()))?;
    let find = |name: &str| {
        catalog
            .find(name)
            .ok_or_else(|| err(src.path, format!("unknown card {name:?}")))
    };
    let mut cards = Vec::new();
    for (n, name) in &deck.cards {
        let id = find(name)?;
        cards.extend(std::iter::repeat_n(id, *n as usize));
    }
    let commander = deck.commander.as_deref().map(find).transpose()?;
    Ok(Deck {
        name: deck.name,
        partner: deck.partner.as_deref().map(find).transpose()?,
        companion: deck.companion.as_deref().map(find).transpose()?,
        commander,
        cards,
    })
}

pub use card_model::color_identity;

impl Deck {
    pub fn starting_deck(&self) -> card_model::deck::StartingDeck<'_> {
        card_model::deck::StartingDeck {
            library: &self.cards,
            commander: self.commander,
            partner: self.partner,
            companion: self.companion,
        }
    }
}

/// CR 903.5: Commander deck construction rules (and 903.3 for the commander).
pub fn validate_commander_deck(catalog: &CardCatalog, deck: &Deck) -> Vec<String> {
    deck.starting_deck().problems(catalog, true)
}

/// CR 100.2a, 100.4a: constructed deck and optional companion.
pub fn validate_constructed_deck(catalog: &CardCatalog, deck: &Deck) -> Vec<String> {
    deck.starting_deck().problems(catalog, false)
}

/// Parse a deck list and resolve its card names against `catalog`, in list order.
pub fn load_deck(src: Source<'_>, catalog: &CardCatalog) -> Result<Vec<CardDefId>, LoadError> {
    let deck: DeckFile = ron::from_str(src.text).map_err(|e| err(src.path, e.to_string()))?;
    let mut out = Vec::new();
    for (n, name) in &deck.cards {
        let id = catalog
            .find(name)
            .ok_or_else(|| err(src.path, format!("unknown card {name:?}")))?;
        out.extend(std::iter::repeat_n(id, *n as usize));
    }
    Ok(out)
}

/// `(card name, test names)` for every parseable script; used by the CI check that every
/// verified card's tests exist.
pub fn declared_tests(sources: &[Source<'_>]) -> Vec<(String, Vec<String>)> {
    sources
        .iter()
        .filter_map(|s| parse_script(*s).ok())
        .map(|s| (s.card.name, s.tests))
        .collect()
}

/// Printed definition lookup helper for tooling.
pub fn def<'a>(catalog: &'a CardCatalog, name: &str) -> Option<&'a CardDef> {
    catalog.find(name).map(|id| catalog.get(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(text: &str) -> Source<'_> {
        Source {
            path: "test.ron",
            text,
        }
    }

    const SHOCK: &str = r#"CardScript(
        verified: true,
        tests: ["t"],
        card: (
            name: "Test Shock",
            mana_cost: Some("{R}"),
            card_types: [Instant],
            abilities: [Spell(Effect((
                targets: [AnyTarget],
                effect: DealDamage(to: Target(0), amount: Fixed(2)),
            )))],
        ),
    )"#;

    #[test]
    fn loads_a_valid_script() {
        let cat = load_catalog(&[src(SHOCK)], Strictness::Strict).unwrap();
        assert_eq!(cat.defs[0].name, "Test Shock");
    }

    #[test]
    fn casts_targeting_something_need_a_target_filter() {
        let text = r#"CardScript(
            verified: true, tests: ["t"],
            card: (
                name: "Test Observer", mana_cost: Some("{G}"), card_types: [Artifact],
                abilities: [Triggered(
                    when: CastTargeting(by: You, targets: [This, Player(You), Permanent((types: [Creature]))]),
                    body: Effect((effect: Draw(who: You, amount: Fixed(1)))),
                )],
            )
        )"#;
        load_catalog(&[src(text)], Strictness::Strict).unwrap();
        let bad = text.replace("[This, Player(You), Permanent((types: [Creature]))]", "[]");
        let errors = load_catalog(&[src(&bad)], Strictness::Strict).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("missing cast target filter")),
            "{errors:?}"
        );
    }

    #[test]
    fn rejects_bad_target_slot_and_x_without_cost() {
        let bad = SHOCK
            .replace("to: Target(0)", "to: Target(1)")
            .replace("Fixed(2)", "X");
        let errs = load_catalog(&[src(&bad)], Strictness::Strict).unwrap_err();
        let all: String = errs.iter().map(|e| e.msg.clone() + "\n").collect();
        assert!(all.contains("Target(1)"), "{all}");
        assert!(all.contains("Amount::X"), "{all}");
    }

    #[test]
    fn rejects_unverified_in_strict_mode_and_typos_at_parse_time() {
        let unverified = SHOCK.replace("verified: true", "verified: false");
        assert!(load_catalog(&[src(&unverified)], Strictness::Strict).is_err());
        assert!(load_catalog(&[src(&unverified)], Strictness::AllowUnverified).is_ok());
        let typo = SHOCK.replace("DealDamage", "DealDamagee");
        let e = load_catalog(&[src(&typo)], Strictness::AllowUnverified).unwrap_err();
        assert!(e[0].msg.contains("DealDamagee"), "{}", e[0].msg);
    }
}
