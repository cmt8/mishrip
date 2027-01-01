//! Semantic checks shared by handwritten scripts and Forge.
//!
//! Start here for verification and cross-face layout rules. Each face
//! checks linked permissions before checking individual abilities. Bodies
//! validate modes and target groups, then delegate each instruction to
//! effects. The compiler reuses the same cost, target and link predicates.

mod body;
pub(crate) mod costs;
mod effects;
mod face;
pub(crate) mod links;
pub(crate) mod targets;

use self::face::validate_face;
use crate::Strictness;
use card_model::{
    AbilityDef, Body, CardDef, CardScript, CardType, Condition, Effect, Layout, ReplaceWith,
    Replaces,
};

/// Semantic checks for one script. Returns every problem found.
pub fn validate(script: &CardScript, strictness: Strictness) -> Vec<String> {
    let c = &script.card;
    let mut p = Vec::new();
    if strictness == Strictness::Strict && !script.verified {
        p.push("unverified card in strict mode (CLAUDE.md invariant 8)".into());
    }
    if script.verified && script.tests.is_empty() {
        p.push("verified cards must name at least one test (spec §10.2)".into());
    }
    p.extend(validate_face(c, None));
    let mut melds = 0;
    for ability in &c.abilities {
        let (condition, mode) = match ability {
            AbilityDef::Triggered {
                intervening_if,
                body: Body::Effect(mode),
                ..
            } => (intervening_if.as_ref(), mode),
            AbilityDef::Activated {
                body: Body::Effect(mode),
                ..
            } => (None, mode),
            _ => continue,
        };
        let (test, action) = match &mode.effect {
            Effect::If { test, then } if condition.is_none() => (Some(test), then.as_ref()),
            effect => (condition, effect),
        };
        let (primary, partner, result, valid) = match action {
            Effect::Meld {
                primary,
                partner,
                kind,
                result,
            } => (
                primary,
                partner,
                result,
                matches!(test,Some(Condition::MeldPartner{kind:k,name,graveyard_lands})
                if k==kind && name==partner && match graveyard_lands {
                    Some(1..) => *kind == CardType::Land && condition.is_some(),
                    None => *kind != CardType::Land,
                    _ => false,
                }),
            ),
            Effect::Seq(sequence) if let Some(Effect::MeldAttacking(pair)) = sequence.last() => (
                &pair.primary,
                &pair.partner,
                &pair.result,
                c.has_type(CardType::Creature)
                    && c.faces
                        .first()
                        .is_some_and(|f| f.has_type(CardType::Creature)),
            ),
            _ => continue,
        };
        melds += 1;
        if !valid
            || c.layout != Layout::Meld
            || primary != &c.name
            || c.meld_partner.as_ref() != Some(partner)
            || c.faces.first().is_none_or(|f| {
                f.name != *result
                    || f.mana_cost.is_some()
                    || f.token
                    || f.meld_partner.is_some()
                    || !f
                        .card_types
                        .iter()
                        .any(|t| matches!(t, CardType::Creature | CardType::Planeswalker))
            })
        {
            p.push("meld action must name its printed pair and combined result".into());
        }
    }
    if c.layout == Layout::Meld {
        if melds != c.faces.len() {
            p.push("only one meld action may supply a combined face".into());
        }
        if c.token
            || !c.card_types.iter().any(|t| {
                matches!(
                    t,
                    CardType::Land
                        | CardType::Creature
                        | CardType::Artifact
                        | CardType::Enchantment
                        | CardType::Battle
                        | CardType::Planeswalker
                )
            })
            || c.meld_partner
                .as_ref()
                .is_none_or(|name| name.trim().is_empty() || name == &c.name)
        {
            p.push("invalid printed meld pair".to_string());
        }
    } else if c.meld_partner.is_some() {
        p.push("meld partner on nonmeld card".to_string());
    }
    // A card with several faces: each face is checked as a card of its own (CR 712.6).
    match (c.layout, c.faces.len()) {
        (Layout::Normal, 0)
        | (Layout::Meld, 0 | 1)
        | (
            Layout::Modal
            | Layout::Transform
            | Layout::Adventure
            | Layout::Omen
            | Layout::Prepare
            | Layout::Prototype,
            1,
        )
        | (Layout::Split, 2) => {}
        (layout, n) => p.push(format!("a {layout:?} card with {n} other face(s)")),
    }
    // CR 719.5. All other printed characteristics and abilities
    // are identical. Color derives from the active mana cost.
    if c.layout == Layout::Prototype
        && let [inset] = c.faces.as_slice()
    {
        let mut normal = inset.clone();
        normal.mana_cost.clone_from(&c.mana_cost);
        normal.power = c.power;
        normal.toughness = c.toughness;
        normal.layout = c.layout;
        normal.faces.clone_from(&c.faces);
        if &normal != c
            || c.token
            || !c.has_type(CardType::Creature)
            || !c.has_type(CardType::Artifact)
            || c.colors.is_some()
            || c.power.is_none()
            || c.toughness.is_none()
            || c.mana_cost.is_none()
            || inset.mana_cost.as_ref().is_none_or(|cost| cost.has_x())
            || inset.power.is_none_or(|p| p < 0)
            || inset.toughness.is_none_or(|t| t <= 0)
        {
            p.push(
                "prototype requires the same artifact creature with an inset mana cost and size"
                    .into(),
            );
        }
    }
    // CR 702.145a–b. The marker and its entry ability are compiled
    // together. Never accept a partial pair or a face on its own.
    let bound = |f: &CardDef| {
        use card_model::Keyword;
        let n = |k| f.keywords.iter().filter(|&&a| a == k).count();
        let enters = f
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::Daybound
                    }
                )
            })
            .count();
        (n(Keyword::Daybound), n(Keyword::Nightbound), enters)
    };
    let permanent = |f: &CardDef| !f.has_type(CardType::Instant) && !f.has_type(CardType::Sorcery);
    if (bound(c) != (0, 0, 0) || c.faces.iter().any(|f| bound(f) != (0, 0, 0)))
        && !(c.layout == Layout::Transform
            && !c.token
            && permanent(c)
            && bound(c) == (1, 0, 1)
            && c.faces
                .first()
                .is_some_and(|f| permanent(f) && bound(f) == (0, 1, 0)))
    {
        p.push(
            "daybound and nightbound require opposite permanent faces of a transforming card"
                .into(),
        );
    }
    if c.face_of.is_some() {
        p.push("face_of is set by the catalog, never written".into());
    }
    // CR 709.4–5. A Room has two permanent halves with a shared type
    // line. Each keeps its own abilities including any granted indices.
    if c.is_room() {
        if !c.room_door()
            || !c.faces.iter().all(CardDef::room_door)
            || !c.abilities.is_empty()
            || !c.keywords.is_empty()
            || !c.granted.is_empty()
        {
            p.push("a Room needs two permanent halves with one shared type line".into());
        }
    } else if c.layout == Layout::Split {
        let halves = c.faces.iter().all(|f| {
            f.card_types
                .iter()
                .all(|t| matches!(t, CardType::Instant | CardType::Sorcery))
        });
        // CR 702.127a, 709.4c. The combined card has the ability
        // of the second half. It never belongs to the first spell.
        let valid = match c.faces.as_slice() {
            [_, _] if c.has_fuse() => {
                matches!(c.abilities.as_slice(),[AbilityDef::Spell(Body::Fused(pair))]
                if c.faces.iter().zip(pair.iter()).all(|(half,m)| half.granted.is_empty() && matches!(half.abilities.as_slice(),[AbilityDef::Spell(Body::Effect(single))] if single==m)))
            }
            [left, right] => {
                let count = |f: &CardDef| {
                    f.abilities
                        .iter()
                        .filter(|a| matches!(a, AbilityDef::Aftermath))
                        .count()
                };
                count(left) == 0
                    && count(right) <= 1
                    && count(right) == count(c)
                    && count(c) == c.abilities.len()
            }
            _ => false,
        };
        if !halves || !valid || !c.keywords.is_empty() || !c.granted.is_empty() {
            p.push("a split card is two instant or sorcery halves combined".into());
        }
    }
    // CR 723.2–3. The inset is never an alternative cast of the actual card.
    if c.layout == Layout::Prepare
        && (c.has_type(CardType::Instant)
            || c.has_type(CardType::Sorcery)
            || !c
                .faces
                .first()
                .is_some_and(|f| f.has_type(CardType::Instant) || f.has_type(CardType::Sorcery)))
    {
        p.push("a preparation card is a permanent with an instant or sorcery inset".into());
    }
    // CR 716.2, 721.2: the alternative characteristics are an instant or sorcery with
    // that spell type, and the card itself a permanent card.
    if c.layout.alternative_spell() {
        let kind = if c.layout == Layout::Adventure {
            "Adventure"
        } else {
            "Omen"
        };
        let ok = c.faces.first().is_some_and(|f| {
            (f.has_type(CardType::Instant) || f.has_type(CardType::Sorcery))
                && f.creature_types.iter().any(|t| t == kind)
        });
        if !ok || c.has_type(CardType::Instant) || c.has_type(CardType::Sorcery) {
            p.push(format!(
                "an {kind} card is a permanent card with an {kind} spell"
            ));
        }
    }
    for (i, f) in c.faces.iter().enumerate() {
        if !f.faces.is_empty() || f.layout != Layout::Normal || f.face_of.is_some() {
            p.push(format!(
                "face {}: a face has no faces or layout of its own",
                i + 1
            ));
        }
        if f.token != c.token {
            p.push(format!("face {}: a token face of a card", i + 1));
        }
        if f.abilities.iter().any(|a| {
            matches!(a, AbilityDef::Static { effects, .. }
            if effects.iter().any(|part| matches!(part, card_model::ContinuousEffect::SetCraftPower
                | card_model::ContinuousEffect::GainCraftKeywords(_))))
        }) && !c.abilities.iter().any(|a| {
            matches!(a, AbilityDef::Activated {cost, ..}
                if cost.craft_materials().is_some())
        }) {
            p.push("craft characteristics need a craft ability on the front face".into());
        }
        for m in validate_face(f, Some(c.layout)) {
            p.push(format!("face {} ({}): {m}", i + 1, f.name));
        }
    }
    p
}
