//! Choices of a creature type or a color (CR 614.12a, 607.2d (2026-11-06)). Text:
//! docs/rules-notes/614.12a-607.2d-chosen-type-color.md.
//!
//! A permanent's choice ("as this enters, choose a creature type") is stored on the object
//! (`GameObject::chosen`), a choice made while a spell or ability resolves in its resolve
//! frame. A selector that says "of the chosen type" (`Selector::chosen`) is *bound* before
//! it is matched: the reference is replaced by the chosen value itself, so every reader
//! (layers, triggers, replacement effects, costs, resolution) compares the same way.

use crate::decision::OptionDesc;
use crate::ids::{ObjectId, PlayerId};
use crate::state::GameState;
use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::string::ToString;
use alloc::vec::Vec;
use card_model::{CardType, ChoiceOf, Chosen, Color, CreatureType, OfChosen, Selector};

/// CR 607.2d. A source can supply a choice to selectors,
/// protection and continuous color changes.
pub(crate) fn color(chosen: &[Chosen]) -> Option<Color> {
    chosen.iter().find_map(|c| match c {
        Chosen::Color(c) => Some(*c),
        Chosen::CreatureType(_)
        | Chosen::CardType(_)
        | Chosen::Player(_)
        | Chosen::TwoPlayers(_)
        | Chosen::CardName { .. }
        | Chosen::Number(_)
        | Chosen::BasicLand(_)
        | Chosen::KeywordPair(_)
        | Chosen::Word(_)
        | Chosen::NontraditionalType(_) => None,
    })
}

/// `sel` with its reference to a choice replaced by the value chosen (one of `chosen`). With
/// nothing of that kind chosen (CR 607.5a: undefined) the reference stays, and then "of the
/// chosen …" matches nothing and "not of the chosen type" everything (`layers::matches_parts`).
pub fn bind<'a>(sel: &'a Selector, chosen: &[Chosen]) -> Cow<'a, Selector> {
    let Some(of) = sel.chosen else {
        return Cow::Borrowed(sel);
    };
    let ty = chosen.iter().find_map(|c| match c {
        Chosen::CreatureType(t) => Some(*t),
        Chosen::Color(_)
        | Chosen::NontraditionalType(_)
        | Chosen::CardType(_)
        | Chosen::Player(_)
        | Chosen::TwoPlayers(_)
        | Chosen::CardName { .. }
        | Chosen::Number(_)
        | Chosen::BasicLand(_)
        | Chosen::KeywordPair(_)
        | Chosen::Word(_) => None,
    });
    let color = color(chosen);
    let mut s = sel.clone();
    match (of, ty, color) {
        (OfChosen::Type, Some(t), _) => s.subtypes = alloc::vec![t.name().to_string()],
        (OfChosen::NotType, Some(t), _) => s.not_subtypes.push(t.name().to_string()),
        (OfChosen::Color, _, Some(c)) => s.colors = alloc::vec![c],
        (OfChosen::Type | OfChosen::NotType, None, _) => {
            let Some(&Chosen::CardType(kind)) =
                chosen.iter().find(|v| matches!(v, Chosen::CardType(_)))
            else {
                return Cow::Borrowed(sel);
            };
            // CR 205.2b. Keep any existing type requirement too.
            if of == OfChosen::Type {
                s.all_types.push(kind);
            } else {
                s.not_types.push(kind);
            }
        }
        _ => return Cow::Borrowed(sel),
    }
    s.chosen = None;
    Cow::Owned(s)
}

/// What was chosen for `source` as it entered — the object's own choice while it exists;
/// once it has left, its last known choice as an ability on the stack remembers it.
pub fn of_source(st: &GameState, source: ObjectId) -> &[Chosen] {
    if let Some(o) = st.objects.get(&source) {
        return &o.chosen;
    }
    st.stack
        .iter()
        .rev()
        .find(
            |s| matches!(s.kind, crate::stack::StackKind::Ability { source: x, .. } if x == source),
        )
        .map_or(&[], |s| s.chosen.as_slice())
}

/// D-1015. Supply a linked card type to either a player
/// protection rule or a permanent's protection keyword.
pub(crate) fn card_type_quality(chosen: &[Chosen]) -> Option<card_model::Quality> {
    chosen.iter().find_map(|c| match c {
        Chosen::CardType(t) => Some(card_model::Quality::CardType(*t)),
        Chosen::NontraditionalType(t) => Some(card_model::Quality::NontraditionalType(*t)),
        _ => None,
    })
}

/// CR 607.5a. Bind protection to the chosen color or card
/// type. If there is no linked choice, grant no protection.
pub fn bind_keywords(
    keywords: &[card_model::Keyword],
    chosen: &[Chosen],
) -> Vec<card_model::Keyword> {
    use card_model::{Keyword, Quality};
    let color = color(chosen);
    keywords
        .iter()
        .filter_map(|k| match k {
            Keyword::Protection(Quality::ChosenCardType) => {
                card_type_quality(chosen).map(Keyword::Protection)
            }
            Keyword::Protection(Quality::ChosenColor) => {
                color.map(|c| Keyword::Protection(Quality::Color(c)))
            }
            k => Some(*k),
        })
        .collect()
}

/// Do these keywords need [`bind_keywords`]?
pub fn keywords_refer_to_chosen(keywords: &[card_model::Keyword]) -> bool {
    use card_model::{Keyword, Quality};
    keywords.iter().any(|k| {
        matches!(
            k,
            Keyword::Protection(Quality::ChosenColor | Quality::ChosenCardType)
        )
    })
}

/// [`bind`] with the choice of the ability's source `source`.
pub fn bind_for<'a>(st: &GameState, sel: &'a Selector, source: ObjectId) -> Cow<'a, Selector> {
    if sel.chosen.is_none() {
        return Cow::Borrowed(sel);
    }
    bind(sel, of_source(st, source))
}

/// The options for `player` choosing `what`, in a stable order (CLAUDE.md invariant 5).
/// A creature type: every one of CR 205.3m may be chosen; those among `player`'s own cards
/// (in every zone — their own deck is known to them) come first, the most common first,
/// then the rest alphabetically. A color: the five, in WUBRG order (CR 105.4).
pub fn options(st: &GameState, player: PlayerId, what: ChoiceOf) -> Vec<OptionDesc> {
    match what {
        ChoiceOf::Color | ChoiceOf::ColorExcept(_) => Color::ALL
            .iter()
            .filter(|&&c| what != ChoiceOf::ColorExcept(c))
            .map(|&color| OptionDesc::Color { color })
            .collect(),
        ChoiceOf::CardName { nonland } => st
            .catalog
            .card_name_ids(nonland)
            .into_keys()
            .map(|name| OptionDesc::CardName { name: name.into() })
            .collect(),
        ChoiceOf::Player | ChoiceOf::TwoPlayers => st
            .apnap_order()
            .into_iter()
            .map(|player| OptionDesc::Player { player })
            .collect(),
        ChoiceOf::KeywordPair(menu) => {
            use card_model::KeywordPair::*;
            [FirstSecond(menu), SecondThird(menu), FirstThird(menu)]
                .into_iter()
                .map(OptionDesc::KeywordPair)
                .collect()
        }
        ChoiceOf::Words(words) => [false, true]
            .into_iter()
            .map(|second| OptionDesc::Word(card_model::WordChoice { words, second }))
            .collect(),
        // D-2504. Apply asks for a number directly for large ranges.
        ChoiceOf::Number { min, max } if max.saturating_sub(min) > u32::from(u8::MAX) => Vec::new(),
        ChoiceOf::Number { min, max } => (min..=max)
            .map(|value| OptionDesc::ChosenNumber { value })
            .collect(),
        ChoiceOf::BasicLand => {
            use card_model::BasicLandType::*;
            [Plains, Island, Swamp, Mountain, Forest]
                .into_iter()
                .map(|kind| OptionDesc::BasicLand { kind })
                .collect()
        }
        ChoiceOf::CardType(list) => card_model::Quality::CARD_TYPE_CHOICES
            .into_iter()
            .filter_map(|q| match q {
                card_model::Quality::CardType(kind) => {
                    list.contains(kind).then_some(OptionDesc::CardType { kind })
                }
                card_model::Quality::NontraditionalType(kind) => list
                    .includes_nontraditional()
                    .then_some(OptionDesc::NontraditionalType { kind }),
                _ => unreachable!("card types only"),
            })
            .collect(),
        ChoiceOf::CreatureType => {
            let mut count: BTreeMap<CreatureType, u32> = BTreeMap::new();
            for o in st.objects.values().filter(|o| o.owner == player) {
                let def = st.catalog.get(o.card);
                if !(def.has_type(CardType::Creature) || def.has_type(CardType::Kindred))
                    || def.has_keyword(card_model::Keyword::Changeling)
                {
                    continue;
                }
                for t in def
                    .creature_types
                    .iter()
                    .filter_map(|n| CreatureType::named(n))
                {
                    *count.entry(t).or_default() += 1;
                }
            }
            let mut present: Vec<(CreatureType, u32)> = count.into_iter().collect();
            present.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.name().cmp(b.0.name())));
            let mut out: Vec<OptionDesc> = present
                .iter()
                .map(|(name, _)| OptionDesc::CreatureType { name: *name })
                .collect();
            out.extend(
                CreatureType::all()
                    .filter(|t| !present.iter().any(|(p, _)| p == t))
                    .map(|name| OptionDesc::CreatureType { name }),
            );
            out
        }
    }
}

/// The value an answer to [`options`] chose.
pub fn answer(o: &OptionDesc) -> Chosen {
    match o {
        OptionDesc::CreatureType { name } => Chosen::CreatureType(*name),
        OptionDesc::Color { color } => Chosen::Color(*color),
        OptionDesc::ChosenNumber { value } => Chosen::Number(*value),
        OptionDesc::BasicLand { kind } => Chosen::BasicLand(*kind),
        OptionDesc::Player { player } => Chosen::Player(player.0),
        OptionDesc::Word(choice) => Chosen::Word(*choice),
        OptionDesc::KeywordPair(choice) => Chosen::KeywordPair(*choice),
        OptionDesc::CardType { kind } => Chosen::CardType(*kind),
        OptionDesc::NontraditionalType { kind } => Chosen::NontraditionalType(*kind),
        other => unreachable!("unexpected choice: {other:?}"),
    }
}
