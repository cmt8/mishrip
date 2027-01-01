//! Every card that compiles from Forge's scripts, checked against Scryfall's printed data,
//! and the per-game catalogs built from them.
//!
//! A game's `CardCatalog` is part of its state (saved and hashed with it), so it holds only
//! the cards in that game's decks and the tokens those cards can make — never the whole
//! library.

use super::translate::{Blockers, Compiled, Known, compile};
use crate::real::parse_type_line;
use crate::scryfall::{ScryfallCard, ScryfallData};
use card_model::{CardCatalog, CardDef};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Library {
    /// CR 123.2. Outside-the-deck name slots keyed by sheet name.
    /// Reading these never marks a sheet as a compiled card.
    pub name_sticker_sheets: BTreeMap<String, card_model::NameStickerSheet>,
    /// Compiled cards by name.
    pub cards: BTreeMap<String, Compiled>,
    /// Interchangeable names mapped to their primary script names.
    /// Keep one entry per script in the coverage and gameplay pools.
    pub printing_names: BTreeMap<String, String>,
    /// Compiled token definitions by token script name (their catalog key).
    pub tokens: BTreeMap<String, Compiled>,
    /// Cards that don't compile, with what blocks each.
    pub blocked: BTreeMap<String, Blockers>,
    /// Token scripts that don't compile.
    pub blocked_tokens: BTreeMap<String, Blockers>,
    /// Scripts that couldn't even be read.
    pub unreadable: usize,
    pub known: Known,
}

/// Where the compiled card disagrees with Scryfall's printed data for the same name. An
/// independent check: Forge's script and Scryfall's record were written by different people.
/// A card with several faces is checked face by face.
pub fn printed_mismatch(def: &CardDef, card: &ScryfallCard) -> Vec<String> {
    compare_printing(def, card, None)
}

/// If Scryfall filed the card under the interchangeable printing,
/// compare the corresponding names on each face as well.
fn compare_printing(
    def: &CardDef,
    card: &ScryfallCard,
    printing: Option<(&str, &[super::Face])>,
) -> Vec<String> {
    let layout = match def.layout {
        card_model::Layout::Prototype => {
            let mut mismatches = face_mismatch(def, card);
            if card.layout != "prototype"
                || !card.card_faces.is_empty()
                || !card_model::describe::prototype_line(def).is_some_and(|line| {
                    card.oracle_text.as_deref().is_some_and(|text| {
                        text.lines()
                            .any(|l| l.split(" (").next() == Some(line.as_str()))
                    })
                })
            {
                mismatches.push("printed:prototype inset".into());
            }
            return mismatches;
        }
        card_model::Layout::Normal => None,
        card_model::Layout::Modal => Some("modal_dfc"),
        card_model::Layout::Transform => Some("transform"),
        // Scryfall files omen cards under its adventure layout.
        card_model::Layout::Adventure | card_model::Layout::Omen => Some("adventure"),
        card_model::Layout::Split => Some("split"),
        card_model::Layout::Prepare => Some("prepare"),
        // Each physical front has a separate Scryfall record (CR 713.5).
        card_model::Layout::Meld if card.layout == "meld" && card.card_faces.is_empty() => {
            return face_mismatch(def, card);
        }
        card_model::Layout::Meld => return vec!["printed:meld layout".to_string()],
    };
    if layout.is_none() && card.card_faces.is_empty() {
        return face_mismatch(def, card);
    }
    // A split card's own definition is its two halves combined; Scryfall has the halves.
    let faces: Vec<&CardDef> = if def.layout == card_model::Layout::Split {
        def.faces.iter().collect()
    } else {
        def.all_faces().collect()
    };
    if layout != Some(card.layout.as_str()) || card.card_faces.len() != faces.len() {
        return vec!["printed:faces".to_string()];
    }
    let mut out: Vec<String> = Vec::new();
    let expected = printing.map_or(def.name.as_str(), |(name, _)| name);
    if def.layout == card_model::Layout::Split && expected != card.name {
        out.push("printed:face name".to_string());
    }
    for (i, face) in faces.into_iter().enumerate() {
        let printed = card.face(i).expect("as many faces");
        let expected = printing
            .and_then(|(_, faces)| faces.get(i)?.universes_within_name.as_deref())
            .unwrap_or(&face.name);
        if printed.name != expected {
            out.push("printed:face name".to_string());
        }
        out.extend(face_mismatch(face, &printed));
    }
    out.sort();
    out.dedup();
    out
}

/// CR 107.4, 202.1. Preserve the exact symbol multiset, even for
/// a cost with repeated, hybrid or Phyrexian symbols. Only their
/// display order may be taken from an independent printing.
fn align_symbols(def: &mut CardDef, printed: Option<&str>) {
    let (Some(cost), Some(text)) = (&mut def.mana_cost, printed) else {
        return;
    };
    let Ok(expected) = card_model::ManaCost::parse(text) else {
        return;
    };
    if *cost == expected || expected.to_text() != text {
        return;
    }
    let mut actual = cost.symbols.clone();
    let mut wanted = expected.symbols.clone();
    actual.sort_unstable();
    wanted.sort_unstable();
    if actual == wanted {
        *cost = expected;
    }
}

/// D-1728. Run the same strict check after ordering each face
/// independently. No other discrepancy can be repaired here.
fn check_import(
    def: &mut CardDef,
    card: &ScryfallCard,
    printing: Option<(&str, &[super::Face])>,
) -> Vec<String> {
    let first = compare_printing(def, card, printing);
    if !first.iter().any(|s| s == "printed:mana cost") {
        return first;
    }
    if card.card_faces.is_empty() {
        align_symbols(def, card.mana_cost.as_deref());
    } else {
        // compare_printing already verified the face count.
        let mut faces = card.card_faces.iter();
        let split = def.layout == card_model::Layout::Split;
        if !split {
            align_symbols(def, faces.next().and_then(|f| f.mana_cost.as_deref()));
        }
        for (face, printed) in def.faces.iter_mut().zip(faces) {
            align_symbols(face, printed.mana_cost.as_deref());
        }
        if split && let Some(combined) = &mut def.mana_cost {
            // CR 709.4b. The combined cost is derived, not a third face.
            combined.symbols = def
                .faces
                .iter()
                .filter_map(|f| f.mana_cost.as_ref())
                .flat_map(|cost| cost.symbols.iter().copied())
                .collect();
        }
    }
    compare_printing(def, card, printing)
}

fn face_mismatch(def: &CardDef, card: &ScryfallCard) -> Vec<String> {
    let mut out = Vec::new();
    let cost = def
        .mana_cost
        .as_ref()
        .map_or(String::new(), |m| m.to_text());
    if cost != card.mana_cost.clone().unwrap_or_default() {
        out.push("printed:mana cost".to_string());
    }
    match parse_type_line(&card.type_line) {
        Ok((supertypes, card_types, land_types, subtypes)) => {
            fn same_set<T: PartialEq>(left: &[T], right: &[T]) -> bool {
                left.iter().all(|x| right.contains(x)) && right.iter().all(|x| left.contains(x))
            }
            if !same_set(&def.supertypes, &supertypes)
                || !same_set(&def.card_types, &card_types)
                || !same_set(&def.land_types, &land_types)
                || !same_set(&def.creature_types, &subtypes)
            {
                out.push("printed:type line".to_string());
            }
        }
        Err(_) => out.push("printed:type line unreadable".to_string()),
    }
    // A printed "*" (or "1+*") is defined by a characteristic-defining ability: the card
    // must have one for that characteristic, and then its own number doesn't matter.
    let defined = def.defined_pt();
    let same = |ours: Option<i32>, printed: &Option<String>, defined: bool| match printed {
        Some(p) if p.contains('*') => defined && ours.is_some(),
        printed => !defined && ours.map(|n| n.to_string()) == *printed,
    };
    // CR 722.2b–c. Scryfall reports the box in the station symbol
    // even though this card has no P/T away from the battlefield.
    // Compare both printed numbers to the actual base-setting effect.
    let station_box = def
        .abilities
        .iter()
        .find_map(|a| a.station_threshold())
        .and_then(|last| {
            def.abilities.iter().find_map(|a| match a {
                card_model::AbilityDef::Static { effects, .. }
                    if a.charge_threshold() == Some(last) =>
                {
                    effects.iter().find_map(|e| match e {
                        card_model::ContinuousEffect::SetPT(p, t) => Some((*p, *t)),
                        _ => None,
                    })
                }
                _ => None,
            })
        });
    let (power, toughness) =
        station_box.map_or((def.power, def.toughness), |(p, t)| (Some(p), Some(t)));
    if !same(power, &card.power, defined.0) || !same(toughness, &card.toughness, defined.1) {
        out.push("printed:power/toughness".to_string());
    }
    out
}

/// What the definition checks every hand-written card passes (`crate::validate`) say about
/// a compiled one, as blockers: an instant without a spell ability, an effect that refers
/// to a target slot of the wrong kind… The compiler shouldn't produce these; if it does,
/// the card must not load.
fn invalid(def: &CardDef) -> Blockers {
    let script = card_model::CardScript {
        verified: true,
        tests: vec!["forge_features".to_string()],
        card: def.clone(),
    };
    crate::validate(&script, crate::Strictness::Strict)
        .into_iter()
        .map(|p| format!("invalid:{p}"))
        .collect()
}

/// CR 111.3. All five colors in the token template are a value set by
/// the creating effect. Only the matching color reminder is redundant.
/// Printed cards keep their separate text and ability checks.
fn parse_token(text: &str) -> Result<super::Script, String> {
    let mut script = super::parse(text)?;
    if let [face] = script.faces.as_mut_slice()
        && face.colors.as_deref() == Some("all")
    {
        if face.text.as_deref() == Some("CARDNAME is all colors.")
            || (face.text.as_deref() == Some("This creature is all colors.")
                && face.types.iter().any(|t| t == "Creature"))
        {
            face.text = None;
        }
        face.colors = Some("white,blue,black,red,green".into());
    }
    Ok(script)
}

impl Library {
    /// Compile every script. With `scryfall`, a card whose printed characteristics disagree
    /// with Scryfall's is blocked rather than loaded.
    pub fn build(
        card_scripts: &[(String, String)],
        token_scripts: &[(String, String)],
        scryfall: Option<&ScryfallData>,
    ) -> Library {
        let known = Known::from_scripts(
            card_scripts
                .iter()
                .chain(token_scripts)
                .map(|(_, t)| t.as_str()),
        );
        let mut lib = Library {
            known,
            ..Library::default()
        };
        // CR 111.3. Only a bare */* or */N without an ability defining
        // its size can serve as a template. A normal token with a CDA
        // continues to use that ability. Record all keys first so
        // a token creating another token is independent of file order.
        for (stem, text) in token_scripts {
            let Ok(script) = parse_token(text) else {
                continue;
            };
            let [face] = script.faces.as_slice() else {
                continue;
            };
            if face.types.iter().any(|t| t == "Aura") {
                lib.known.aura_tokens.insert(stem.clone());
            }
            if face.types.iter().any(|t| t == "Creature")
                && let Some((p, t)) = &face.pt
                && p == "*"
                && matches!(compile(&script, &lib.known), Err(b) if b == Blockers::from(["pt:variable".into()]))
            {
                if t == "*" {
                    lib.known.sized_tokens.insert(stem.clone());
                } else if let Ok(n) = t.parse::<u32>()
                    && i32::try_from(n).is_ok()
                {
                    lib.known.fixed_toughness_tokens.insert(stem.clone(), n);
                }
            }
        }
        for (stem, text) in token_scripts {
            match parse_token(text).map_err(|e| Blockers::from([format!("unreadable: {e}")])) {
                Ok(mut script) => {
                    if lib.known.sized_tokens.contains(stem) {
                        // Replaced by the actual size during creation.
                        script.faces[0].pt = Some(("0".into(), "0".into()));
                    } else if let Some(t) = lib.known.fixed_toughness_tokens.get(stem) {
                        script.faces[0].pt = Some(("0".into(), t.to_string()));
                    }
                    match compile(&script, &lib.known) {
                        Ok(mut c) => {
                            c.def.token = true;
                            for f in &mut c.def.faces {
                                f.token = true;
                            }
                            c.def.key = Some(stem.clone());
                            let problems = invalid(&c.def);
                            if problems.is_empty() {
                                lib.tokens.insert(stem.clone(), c);
                            } else {
                                lib.blocked_tokens.insert(stem.clone(), problems);
                            }
                        }
                        Err(b) => {
                            lib.blocked_tokens.insert(stem.clone(), b);
                        }
                    }
                }
                Err(b) => {
                    lib.blocked_tokens.insert(stem.clone(), b);
                }
            }
        }
        // D-2161. Match only verified templates. Resolve their
        // references after compiling all tokens, independent of order.
        for key in lib.tokens.keys() {
            let text = card_model::describe::single_token(key, &|name| {
                lib.tokens.get(name).map(|c| &c.def)
            });
            if text.matches('"').count() == 2 && text.ends_with('"') {
                lib.known.quoted_tokens.insert(key.clone(), text);
            }
        }
        // Forge CardRules.Reader allows the entire inset to be a
        // reference to a named spell. Find only the definitions needed,
        // independent of file order. Refuse missing or ambiguous names.
        let mut insets: BTreeMap<&str, Option<super::Face>> = card_scripts
            .iter()
            .flat_map(|(_, text)| text.lines())
            .filter_map(|line| line.trim().strip_prefix("CopyFaceFrom:"))
            .map(|name| (name.trim(), None))
            .collect();
        if !insets.is_empty() {
            let mut seen = BTreeSet::new();
            for (_, text) in card_scripts {
                let Some(name) = text
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("Name:"))
                    .map(str::trim)
                else {
                    continue;
                };
                let Some(entry) = insets.get_mut(name) else {
                    continue;
                };
                if !seen.insert(name) {
                    *entry = None;
                    continue;
                }
                if let Ok(mut script) = super::parse(text)
                    && script.alternate_mode.is_none()
                    && script.faces.len() == 1
                    && script.faces[0].name == name
                {
                    *entry = script.faces.pop();
                }
            }
        }
        let mut ambiguous = BTreeSet::new();
        for (_, text) in card_scripts {
            let Ok(mut script) = super::parse(text) else {
                lib.unreadable += 1;
                continue;
            };
            if let Some(sheet) = super::stickers::names(&script) {
                lib.name_sticker_sheets
                    .insert(script.faces[0].name.clone(), sheet);
            }
            // Replace only a bare placeholder. Any local rules,
            // overrides, or references to a multi-face card stay blocked.
            if script.alternate_mode.as_deref() == Some("Prepare")
                && let [_, face] = script.faces.as_mut_slice()
                && let [line] = face.unknown.as_slice()
                && let Some(name) = line.strip_prefix("CopyFaceFrom:")
                && *face
                    == (super::Face {
                        unknown: vec![line.clone()],
                        ..Default::default()
                    })
                && let Some(Some(inset)) = insets.get(name.trim())
            {
                *face = inset.clone();
            }
            // A split card is called by both names (CR 709.4a), as Scryfall does.
            let name = if script.alternate_mode.as_deref() == Some("Split") {
                let names: Vec<&str> = script.faces.iter().map(|f| f.name.as_str()).collect();
                names.join(" // ")
            } else {
                script.faces[0].name.clone()
            };
            if lib.cards.contains_key(&name) || lib.blocked.contains_key(&name) {
                ambiguous.insert(name.clone());
            }
            let printing = if script.alternate_mode.as_deref() == Some("Split") {
                script
                    .faces
                    .iter()
                    .map(|f| f.universes_within_name.as_deref())
                    .collect::<Option<Vec<_>>>()
                    .map(|names| names.join(" // "))
            } else {
                script.faces[0].universes_within_name.clone()
            }
            .or_else(|| {
                // D-1460. A single ASCII colon may stand in for a modifier
                // letter colon. Require an exact, unambiguous printed record.
                let data = scryfall?;
                if script.faces.len() != 1
                    || name.matches(':').count() != 1
                    || name.contains('꞉')
                    || data.get(&name).is_some()
                {
                    return None;
                }
                let printed = name.replace(':', "꞉");
                let card = data.cards.get(&printed)?;
                (card.name == printed && card.card_faces.is_empty()).then_some(printed)
            });
            if let Some(alias) = printing.as_ref() {
                // An ambiguous printing is never a second route to
                // whichever definition happened to load first.
                lib.printing_names
                    .entry(alias.clone())
                    .and_modify(|old| {
                        if *old != name {
                            old.clear();
                        }
                    })
                    .or_insert_with(|| name.clone());
            }
            let oracle = scryfall
                .and_then(|d| d.get(&name))
                .and_then(super::reviewed::wording);
            let result = super::translate::compile_import(
                &script,
                &lib.known,
                oracle.as_deref().map(|o| (text.as_str(), o)),
            )
            .and_then(|mut c| {
                let mut blockers = Blockers::new();
                if let Some(card) = scryfall.and_then(|d| d.get(&name)) {
                    blockers.extend(check_import(&mut c.def, card, None));
                    if c.def.layout == card_model::Layout::Meld
                        && let Some(combined) = c.def.faces.first()
                        && let Some(result) = scryfall.and_then(|d| d.get(&combined.name))
                    {
                        blockers.extend(face_mismatch(combined, result));
                    }
                } else if let Some(alias) = printing.as_deref()
                    && let Some(card) = scryfall.and_then(|d| d.get(alias))
                {
                    blockers.extend(check_import(&mut c.def, card, Some((alias, &script.faces))));
                }
                blockers.extend(invalid(&c.def));
                if blockers.is_empty() {
                    Ok(c)
                } else {
                    Err(blockers)
                }
            });
            match result {
                Ok(c) => {
                    lib.cards.insert(name, c);
                }
                Err(b) => {
                    lib.blocked.insert(name, b);
                }
            }
        }
        // A card is only usable if every token it can make is.
        loop {
            // CR 111.11. Treat the printed card as a dependency, including
            // the tokens it makes. A missing transitive dependency can
            // invalidate the card itself in an earlier pass.
            let missing = |key: &str| {
                let Some(name) = key.strip_prefix(card_model::NAMED_TOKEN_PREFIX) else {
                    return !lib.tokens.contains_key(key);
                };
                ambiguous.contains(name)
                    || lib
                        .printing_names
                        .get(name)
                        .is_some_and(|primary| primary != name)
                    || lib.tokens.contains_key(key)
                    || lib.cards.contains_key(key)
                    || scryfall.is_some_and(|data| data.get(name).is_none())
                    || lib.cards.get(name).is_none_or(|c| {
                        let d = &c.def;
                        !d.layout.is_normal()
                            || d.creature_types.iter().any(|s| s == "Aura")
                            || !d
                                .card_types
                                .iter()
                                .any(|t| card_model::KeepByType::PERMANENT_TYPES.contains(t))
                    })
            };
            let broken: Vec<(String, String)> = lib
                .cards
                .iter()
                .flat_map(|(n, c)| c.tokens.iter().map(move |t| (n.clone(), t.clone())))
                .filter(|(_, t)| missing(t))
                .collect();
            let broken_tokens: Vec<(String, String)> = lib
                .tokens
                .iter()
                .flat_map(|(n, c)| c.tokens.iter().map(move |t| (n.clone(), t.clone())))
                .filter(|(_, t)| missing(t))
                .collect();
            if broken.is_empty() && broken_tokens.is_empty() {
                break;
            }
            for (name, token) in broken {
                lib.cards.remove(&name);
                lib.blocked
                    .entry(name)
                    .or_default()
                    .insert(format!("token:{token}"));
            }
            for (name, token) in broken_tokens {
                lib.tokens.remove(&name);
                lib.blocked_tokens
                    .entry(name)
                    .or_default()
                    .insert(format!("token:{token}"));
            }
        }
        lib.printing_names.retain(|alias, name| {
            !name.is_empty()
                && !lib.cards.contains_key(alias)
                && !lib.blocked.contains_key(alias)
                && !lib.tokens.contains_key(alias)
                && !lib.blocked_tokens.contains_key(alias)
        });
        lib
    }

    /// CR 201.3. The script of either printing, including the reason
    /// for a blocked script. Unknown names are passed through unchanged.
    pub fn script_name<'a>(&'a self, name: &'a str) -> &'a str {
        self.printing_names.get(name).map_or(name, String::as_str)
    }

    pub fn compiles(&self, name: &str) -> bool {
        self.cards.contains_key(self.script_name(name))
    }

    /// Read the scripts from the cache directories and compile them.
    pub fn load(
        cards_dir: &Path,
        tokens_dir: &Path,
        scryfall: Option<&ScryfallData>,
    ) -> Result<Library, String> {
        let cards = super::read_scripts(cards_dir).map_err(|e| e.to_string())?;
        if cards.is_empty() {
            return Err(super::FETCH_HINT.to_string());
        }
        let tokens = super::read_scripts(tokens_dir).map_err(|e| e.to_string())?;
        Ok(Library::build(&cards, &tokens, scryfall))
    }

    /// The catalog for a game: `base` (the self-contained cards — basic lands, test cards)
    /// plus the named cards and every token they can make. Names already in `base` come
    /// from there. `Err` lists the names that aren't available, each with its blockers.
    pub fn catalog_for<'a>(
        &self,
        base: &CardCatalog,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<CardCatalog, Vec<String>> {
        let mut catalog = base.clone();
        let mut missing = Vec::new();
        let mut tokens: BTreeSet<&str> = BTreeSet::new();
        let wanted: BTreeSet<&str> = names
            .into_iter()
            .filter(|name| base.find(name).is_none())
            .map(|name| self.script_name(name))
            .collect();
        for name in wanted {
            if catalog.find(name).is_some() {
                continue;
            }
            match self.cards.get(name) {
                Some(c) => {
                    tokens.extend(c.tokens.iter().map(String::as_str));
                    catalog.add(c.def.clone());
                }
                None => missing.push(match self.blocked.get(name) {
                    Some(b) => format!(
                        "{name}: {}",
                        b.iter().cloned().collect::<Vec<_>>().join(", ")
                    ),
                    None => format!("{name}: Forge has no script"),
                }),
            }
        }
        // Tokens, and the tokens of tokens.
        let mut queue: Vec<&str> = tokens.into_iter().collect();
        let mut added: BTreeSet<&str> = BTreeSet::new();
        while let Some(t) = queue.pop() {
            if !added.insert(t) || catalog.find(t).is_some() {
                continue;
            }
            // CR 111.11. The key separates an effect-created token
            // from a same-named card included in a deck.
            let name = t.strip_prefix(card_model::NAMED_TOKEN_PREFIX);
            let c = name.map_or_else(|| &self.tokens[t], |n| &self.cards[n]);
            queue.extend(c.tokens.iter().map(String::as_str));
            let mut def = c.def.clone();
            if name.is_some() {
                def.token = true;
                def.key = Some(t.to_owned());
            }
            catalog.add(def);
        }
        if missing.is_empty() {
            for (alias, name) in &self.printing_names {
                if let Some(card) = catalog.find(name) {
                    catalog.add_printing_name(alias.clone(), card);
                }
            }
            catalog.prepare_rule_text().map_err(|m| vec![m])?;
            Ok(catalog)
        } else {
            Err(missing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scripts(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    // Invented cards and tokens in Forge's format.
    const MAKER: &str = "Name:Test Hatchery\nManaCost:2 G\nTypes:Enchantment\nT:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigToken\nSVar:TrigToken:DB$ Token | TokenScript$ g_1_1_test_sprite | TokenOwner$ You";
    const BEAR: &str = "Name:Test Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2";
    const ODD: &str = "Name:Test Oddity\nManaCost:1 U\nTypes:Sorcery\nA:SP$ Subgame | Who$ Knows";
    const NEEDS_MISSING: &str = "Name:Test Orphanage\nManaCost:1 W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_9_9_missing";
    const SPRITE: &str = "Name:Sprite Token\nManaCost:no cost\nColors:green\nTypes:Creature Sprite\nPT:1/1\nK:Flying";

    // Keep a full nested compilation on the stack available to a
    // typical Linux debug CLI. Three independent trigger bodies stay
    // live while the last one reads its target and fight instruction.
    #[test]
    fn a_death_trigger_can_grant_a_cast_trigger_that_grants_an_entry_trigger() {
        const CUB: &str = "Name:Test Valley Cub\nManaCost:1 G\nTypes:Creature Fox\nPT:1/1\n\
            T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Grant | TriggerDescription$ Text.\n\
            SVar:Grant:DB$ Effect | StaticAbilities$ Fast | Triggers$ Watch\n\
            SVar:Fast:Mode$ CastWithFlash | ValidCard$ Fox | ValidSA$ Spell | Caster$ You | Description$ Text.\n\
            SVar:Watch:Mode$ SpellCast | ValidCard$ Fox | ValidActivatingPlayer$ You | Execute$ Teach | TriggerZones$ Command | TriggerDescription$ Text.\n\
            SVar:Teach:DB$ Animate | Defined$ TriggeredCardLKICopy | Duration$ Permanent | Triggers$ Meet\n\
            SVar:Meet:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | Execute$ Fight | OptionalDecider$ You | TriggerDescription$ Text.\n\
            SVar:Fight:DB$ Fight | Defined$ TriggeredCardLKICopy | ValidTgts$ Creature.Other\nOracle:Text.";
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let lib = Library::build(&scripts(&[("cub", CUB)]), &[], None);
                assert!(lib.compiles("Test Valley Cub"), "{:?}", lib.blocked);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn a_game_catalog_holds_only_its_cards_and_their_tokens() {
        let lib = Library::build(
            &scripts(&[("a", MAKER), ("b", BEAR), ("c", ODD), ("d", NEEDS_MISSING)]),
            &scripts(&[("g_1_1_test_sprite", SPRITE)]),
            None,
        );
        assert_eq!(lib.cards.len(), 2);
        assert!(lib.blocked["Test Oddity"].contains("api:Subgame"));
        // A card whose token doesn't exist is not usable.
        assert!(lib.blocked["Test Orphanage"].contains("token:w_9_9_missing"));
        let base = CardCatalog::default();
        let catalog = lib.catalog_for(&base, ["Test Hatchery"]).unwrap();
        // The enchantment and its token; not the Bear.
        assert_eq!(catalog.defs.len(), 2);
        let token = catalog.get(catalog.find("g_1_1_test_sprite").unwrap());
        assert!(token.token);
        assert_eq!(token.name, "Sprite Token");
        assert_eq!(token.colors, Some(vec![card_model::Color::Green]));
        assert!(catalog.find("Test Bear").is_none());
        // Asking for something that doesn't compile says why.
        let err = lib
            .catalog_for(&base, ["Test Bear", "Test Oddity", "Nonesuch"])
            .unwrap_err();
        assert_eq!(err.len(), 2);
        assert!(
            err.iter()
                .any(|e| e.starts_with("Test Oddity: api:Subgame"))
        );
        assert!(err.iter().any(|e| e == "Nonesuch: Forge has no script"));
    }

    #[test]
    fn crafted_power_defines_both_printed_stars() {
        let script = "Name:Test Mold\nManaCost:1\nTypes:Artifact\n\
            K:Craft:U XMin1 ExileCtrlOrGrave<X/Creature.Other>\nSVar:X:Count$xPaid\n\
            AlternateMode:DoubleFaced\nOracle:Craft with one or more creatures {U}\n\nALTERNATE\n\n\
            Name:Test Vessel\nManaCost:no cost\nColors:blue\nTypes:Creature Drake\nPT:*/*\n\
            S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\n\
            SVar:X:ExiledWith$CardPower\n\
            Oracle:Both stats use the total power of the exiled cards used to craft it.";
        let known = Known::from_scripts([script].into_iter());
        let def = compile(&super::super::parse(script).unwrap(), &known)
            .unwrap()
            .def;
        assert_eq!(def.defined_pt(), (false, false));
        let back = &def.faces[0];
        assert_eq!(back.defined_pt(), (true, true));
        for (power, toughness, ok) in [
            ("*", "*", true),
            ("*", "0", false),
            ("0", "*", false),
            ("0", "0", false),
        ] {
            let printed = serde_json::from_value(serde_json::json!({
                "name":"Test Vessel","mana_cost":"","type_line":"Creature — Drake",
                "power":power,"toughness":toughness
            }))
            .unwrap();
            let issues = face_mismatch(back, &printed);
            if ok {
                assert!(issues.is_empty(), "{issues:?}");
            } else {
                assert_eq!(issues, ["printed:power/toughness"]);
            }
        }
    }

    #[test]
    fn printed_station_box_is_checked_against_scryfall() {
        let ship = "Name:Test Comet\nManaCost:2\nTypes:Artifact Spacecraft\nPT:4/3\nK:Station:6\n\
            S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE6_CHARGE | AddType$ Creature | AddKeyword$ Flying | Description$ Text.\nOracle:Station.";
        let known = Known::from_scripts([ship].into_iter());
        let def = compile(&super::super::parse(ship).unwrap(), &known)
            .unwrap()
            .def;
        assert_eq!((def.power, def.toughness), (None, None));
        for (power, toughness, ok) in [
            ("4", "3", true),
            ("4", "2", false),
            ("3", "3", false),
            ("*", "3", false),
        ] {
            let card = serde_json::from_value(serde_json::json!({
                "name": "Test Comet", "mana_cost": "{2}", "type_line": "Artifact — Spacecraft",
                "power": power, "toughness": toughness,
            }))
            .unwrap();
            let issues = printed_mismatch(&def, &card);
            if ok {
                assert!(issues.is_empty(), "{issues:?}");
            } else {
                assert_eq!(issues, ["printed:power/toughness"]);
            }
        }
    }

    #[test]
    fn letter_colon_uses_the_printed_record_and_keeps_one_identity() {
        let mut data = ScryfallData::default();
        let printed = "Test꞉Bear";
        let ascii = "Test:Bear";
        let card = |name: &str, power: &str| -> ScryfallCard {
            serde_json::from_value(serde_json::json!({
                "name": name, "mana_cost": "{1}{G}", "type_line": "Creature — Bear",
                "power": power, "toughness": "2",
            }))
            .unwrap()
        };
        let bear = BEAR.replace("Test Bear", ascii);
        let src = scripts(&[("b", &bear)]);
        assert!(!Library::build(&src, &[], None).compiles(printed));
        data.cards.insert(printed.into(), card(printed, "2"));
        let lib = Library::build(&src, &[], Some(&data));
        assert_eq!(lib.script_name(printed), ascii);
        let c = lib
            .catalog_for(&CardCatalog::default(), [ascii, printed])
            .unwrap();
        assert_eq!(c.defs.len(), 1);
        assert_eq!(c.find(printed).unwrap(), c.find(ascii).unwrap());
        assert!(!lib.compiles("Test: Bear"));
        assert!(!lib.compiles("Test：Bear"));

        data.cards.insert(printed.into(), card(printed, "3"));
        let lib = Library::build(&src, &[], Some(&data));
        assert!(!lib.compiles(printed));
        assert!(lib.blocked[lib.script_name(printed)].contains("printed:power/toughness"));

        // An exact spelling takes precedence, even if it fails verification.
        data.cards.insert(ascii.into(), card(ascii, "2"));
        let lib = Library::build(&src, &[], Some(&data));
        assert!(lib.compiles(ascii));
        assert!(!lib.compiles(printed));
        data.cards.insert(ascii.into(), card(ascii, "3"));
        data.cards.insert(printed.into(), card(printed, "2"));
        let lib = Library::build(&src, &[], Some(&data));
        assert!(!lib.compiles(ascii));
        assert!(!lib.compiles(printed));
    }

    #[test]
    fn printed_data_is_checked_against_scryfall() {
        let card = |cost: &str, types: &str, pt: Option<(&str, &str)>| -> ScryfallCard {
            serde_json::from_value(serde_json::json!({
                "name": "Test Bear", "mana_cost": cost, "type_line": types,
                "power": pt.map(|p| p.0), "toughness": pt.map(|p| p.1),
            }))
            .unwrap()
        };
        let known = Known::from_scripts([BEAR].into_iter());
        let def = compile(&super::super::parse(BEAR).unwrap(), &known)
            .unwrap()
            .def;
        assert!(
            printed_mismatch(&def, &card("{1}{G}", "Creature — Bear", Some(("2", "2")))).is_empty()
        );
        assert_eq!(
            printed_mismatch(&def, &card("{2}{G}", "Creature — Bear", Some(("2", "2")))),
            ["printed:mana cost"]
        );
        assert_eq!(
            printed_mismatch(
                &def,
                &card("{1}{G}", "Legendary Creature — Bear", Some(("2", "2")))
            ),
            ["printed:type line"]
        );
        assert_eq!(
            printed_mismatch(&def, &card("{1}{G}", "Creature — Bear", Some(("2", "3")))),
            ["printed:power/toughness"]
        );
        // In a library, such a card is blocked.
        let mut data = ScryfallData::default();
        data.cards.insert(
            "Test Bear".into(),
            card("{1}{G}", "Creature — Bear", Some(("3", "3"))),
        );
        let lib = Library::build(&scripts(&[("b", BEAR)]), &[], Some(&data));
        assert!(lib.cards.is_empty());
        assert!(lib.blocked["Test Bear"].contains("printed:power/toughness"));

        // D-200. The only Scryfall record may be the other printing.
        let alias = BEAR.replace(
            "Name:Test Bear",
            "Name:Test Cub\nVariant:UniversesWithin:FlavorName:Test Bear",
        );
        let lib = Library::build(&scripts(&[("b", &alias)]), &[], Some(&data));
        assert!(!lib.compiles("Test Bear"));
        assert!(lib.blocked["Test Cub"].contains("printed:power/toughness"));
    }
}
