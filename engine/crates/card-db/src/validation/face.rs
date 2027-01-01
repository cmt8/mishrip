//! Face-wide invariants, permission links and the context of each printed or granted ability.

use super::costs::{check_cost, exile_source_and_others};
use super::links::{
    attacking_linked_copies, chapter_exile, counter_linked_entry, entry_emblem_links,
    exile_controlled_creature, exiled_distinct_lands, exiled_graveyard_group,
    exiled_graveyard_target, exiled_land_target, exiled_permanents, linked_card_stats,
    linked_chapter_cast, linked_exile_at_x, linked_graveyard_choice, linked_sacrifice_return,
    linked_spell_price, mixed_entry, opponents_exile_creatures, optional_graveyard_exile,
    paired_mode_payment, random_graveyard_exile, return_linked_to_owners, returns_linked_creatures,
    shared_exile_event, temporary_attack_exile, temporary_player_exile,
};
use crate::bodies;
use crate::rules::Rules;
use card_model as cm;
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardDef, CardType, Condition, Cost, Effect, Layout,
    Mode, ObjRef, PlayerRef, ReplaceWith, Replaces, TargetFilter, TargetRef, Trigger, Who,
};

mod ability;

/// CR 603.12. Either create a token on resolution or pay once
/// and create that token only if the controller paid.
fn reflexive_exile_token(effect: &Effect) -> bool {
    let make = |e: &Effect| {
        matches!(
            e,
            Effect::CreateToken {
                count: Amount::Fixed(1),
                who: PlayerRef::You,
                ..
            }
        )
    };
    let Effect::Pay {
        who: PlayerRef::You,
        cost,
        paid,
        unpaid,
    } = effect
    else {
        return make(effect);
    };
    cost.only_mana()
        && cost
            .mana
            .as_ref()
            .is_some_and(|mana| matches!(mana.symbols.as_slice(), [cm::ManaSymbol::Generic(1..)]))
        && make(paid)
        && matches!(unpaid.as_ref(), Effect::Seq(parts) if parts.is_empty())
}

/// D-2820. A recurring land entry must retain the previously
/// linked cards and be followed by its own printed departure return.
fn landfall_exile(a: &AbilityDef) -> bool {
    let AbilityDef::Triggered {
        when: Trigger::Enters(cm::ObjFilter::Matching(land)),
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::May(optional),
            }),
        intervening_if: None,
        once_each_turn: false,
    } = a
    else {
        return false;
    };
    *land
        == cm::Selector {
            types: vec![CardType::Land],
            controller: Who::You,
            ..Default::default()
        }
        && groups.is_empty()
        && matches!(targets.as_slice(), [TargetFilter::Permanent(filters)] if filters.as_slice()==[cm::Selector{
            not_types:vec![CardType::Land], other:true,..Default::default()
        }])
        && matches!(optional.as_ref(), Effect::Imprint(inner) if matches!(inner.as_ref(),Effect::Exile{what:ObjRef::Target(0)}))
}

/// D-2811. The type check belongs to one printed pair, with the
/// event player fixed at the land play or cast.
fn linked_type_damage_pair(card: &CardDef) -> bool {
    let entry = card.abilities.iter().any(|a| {
        let AbilityDef::Triggered {
            when: Trigger::Enters(cm::ObjFilter::This),
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false,
        } = a
        else {
            return false;
        };
        matches!(&mode.effect, Effect::Imprint(inner) if linked_graveyard_choice(mode,inner))
    });
    entry
        && card.abilities.iter().any(|a| {
            let AbilityDef::Triggered {
                when,
                intervening_if: Some(Condition::SharesCardTypeWithLinkedExile),
                once_each_turn: false,
                body:
                    Body::Effect(Mode {
                        targets,
                        groups,
                        effect:
                            Effect::DealDamage {
                                amount: Amount::Fixed(1..),
                                by: cm::DamageBy::This,
                                to: TargetRef::Players(PlayerRef::TriggeringPlayer),
                            },
                    }),
            } = a
            else {
                return false;
            };
            targets.is_empty() && groups.is_empty() && *when == Trigger::plays_land_or_casts_spell()
        })
}

fn looks_at_top(a: &AbilityDef) -> bool {
    matches!(
        a,
        AbilityDef::PlayerRule {
            who: card_model::Who::You,
            rule: card_model::PlayerRule::LookAtTopCard,
            only_if: None
        }
    )
}

/// Conditions that depend on the printed face or layout.
#[derive(Clone, Copy)]
struct FaceFacts<'a> {
    c: &'a CardDef,
    back: Option<Layout>,
    creature: bool,
    land: bool,
    instant_or_sorcery: bool,
    transformed: bool,
    entry_words: Option<&'a [cm::ChoiceWord; 2]>,
    graveyard_sneak: Option<usize>,
}

/// Payment choices checked once, then shared by the spell and its abilities.
#[derive(Clone, Copy)]
struct CastingCosts<'a> {
    additional: &'a [Cost],
    choices: Option<&'a [Cost]>,
    fixed: Option<&'a Cost>,
    optional: Option<&'a Cost>,
    card_has_x: bool,
    kicker_x: bool,
}

/// Indices into this face's quoted abilities. Keep repeated references so
/// a check can distinguish one grant from several uses of the same grant.
struct Grants {
    by_type: Vec<usize>,
    copy_abilities: Vec<usize>,
    delayed: Vec<usize>,
    delayed_amount: Vec<usize>,
    emblem: Vec<usize>,
    every_time: Vec<usize>,
    exile_choices: Vec<usize>,
    lasting: Vec<usize>,
    linked_enchants: Vec<usize>,
    linked_prices: Vec<usize>,
    reflexive: Vec<usize>,
    reflexive_counter: Vec<usize>,
    resolution_links: Vec<usize>,
    resolving_prices: Vec<usize>,
    temporary_casts: Vec<usize>,
    temporary_flashback: Vec<usize>,
    vanishing_entries: Vec<usize>,
}

struct FaceContext<'a> {
    facts: FaceFacts<'a>,
    costs: CastingCosts<'a>,
    grants: Grants,
}

/// Validate one face. A back face inherits its layout from the front.
pub(super) fn validate_face(c: &CardDef, back: Option<Layout>) -> Vec<String> {
    let mut p: Vec<String> = Vec::new();
    if c.name.trim().is_empty() {
        p.push("empty name".into());
    }
    // D-1747. Bind the menu on both halves of this linked ability.
    let mut pair_menu = None;
    let mut pair_grant = None;
    for a in &c.abilities {
        match a {
            AbilityDef::Replacement {
                replaces,
                with: ReplaceWith::Choose(card_model::ChoiceOf::KeywordPair(menu)),
            } => {
                if !matches!(replaces, card_model::Replaces::ThisEnters)
                    || !card_model::KeywordPair::valid_menu(*menu)
                    || pair_menu.replace(menu).is_some()
                {
                    p.push("need one entry choice from three distinct keyword abilities".into());
                }
            }
            AbilityDef::Static {
                only_if,
                affected,
                effects,
            } => {
                for e in effects {
                    if let card_model::ContinuousEffect::ChosenKeywordPair(menu) = e
                        && (only_if.is_some()
                            || !matches!(affected, card_model::Affected::All(_))
                            || effects.len() != 1
                            || pair_grant.replace(menu).is_some())
                    {
                        p.push("expected a single linked keyword grant".into());
                    }
                }
            }
            _ => {}
        }
    }
    if pair_menu != pair_grant {
        p.push("keyword grant and choice must have the same menu".into());
    }
    // CR 607.2f. Each granted ability uses its own entry choice.
    let mut entry_words = None;
    for a in &c.abilities {
        if let AbilityDef::Replacement {
            replaces: card_model::Replaces::ThisEnters,
            with: ReplaceWith::Choose(card_model::ChoiceOf::Words(words)),
        } = a
            && (words[0] == words[1] || entry_words.replace(words).is_some())
        {
            p.push("entry words need a single pair of distinct labels".into());
        }
    }
    for a in &c.abilities {
        if let AbilityDef::Static {
            only_if: Some(card_model::Condition::ChosenWord(word)),
            affected,
            effects,
        } = a
            && (!(entry_words.is_some_and(|pair| pair.contains(word)))
                || !matches!(affected, card_model::Affected::This)
                || !matches!(effects.as_slice(),[card_model::ContinuousEffect::GrantAbilities(v)] if v.len()==1))
        {
            p.push("entry word must refer to a printed label and one self-grant".into());
        }
    }
    let creature = c.has_type(CardType::Creature);
    // CR 301.7a: a Vehicle has a printed power and toughness, which it has only while it is
    // a creature (CR 208.3; `layers::chars` drops them otherwise).
    let vehicle = c.creature_types.iter().any(|t| t == "Vehicle");
    let pt = c.power.is_some() && c.toughness.is_some();
    if (creature != pt && !(vehicle && pt)) || c.power.is_some() != c.toughness.is_some() {
        p.push("power/toughness must be given exactly for creatures".into());
    }
    let land = c.has_type(CardType::Land);
    if land && c.mana_cost.is_some() {
        p.push("lands have no mana cost (they are played, not cast)".into());
    }
    // CR 712.2, 702.146a: the back face has no mana cost, even when
    // cast transformed. CR 118.6, 702.62a. A suspend card may
    // have no mana cost. Only an alternative cost can cast it.
    let transformed = back == Some(Layout::Transform);
    let suspend = c
        .abilities
        .iter()
        .any(|a| matches!(a, AbilityDef::Suspend { .. }));
    if !land
        && !c.token
        && c.mana_cost.is_none()
        && !transformed
        && back != Some(Layout::Meld)
        && !suspend
    {
        p.push("non-land, non-token cards need a mana cost".into());
    }
    if transformed && c.mana_cost.is_some() {
        p.push("the back face of a transforming card has no mana cost".into());
    }
    if !c.land_types.is_empty() && !land {
        p.push("basic land types on a non-land".into());
    }
    let instant_or_sorcery = c.has_type(CardType::Instant) || c.has_type(CardType::Sorcery);
    if c.has_keyword(card_model::Keyword::Devoid) && !c.colors.as_ref().is_some_and(Vec::is_empty) {
        p.push("devoid requires an explicit empty color list".into());
    }
    if instant_or_sorcery && c.has_keyword(card_model::Keyword::Storied) {
        p.push("storied needs a permanent".into());
    }
    let spells = c
        .abilities
        .iter()
        .filter(|a| matches!(a, AbilityDef::Spell(_)))
        .count();
    // A split card as a whole (CR 709.4) has no text of its own: its halves' spell
    // abilities are theirs.
    if instant_or_sorcery && spells != 1 && c.layout != Layout::Split {
        p.push("an instant or sorcery needs exactly one Spell ability".into());
    }
    if !instant_or_sorcery && spells != 0 {
        p.push("only instants and sorceries have a Spell ability".into());
    }
    let turn_up = c
        .abilities
        .iter()
        .filter(|a| matches!(a, AbilityDef::TurnUp { .. } | AbilityDef::MorphSacrifice(_)))
        .count();
    if turn_up > 1 || turn_up == 1 && (instant_or_sorcery || c.layout != Layout::Normal || c.token)
    {
        p.push("a single morph or disguise ability requires a single-faced permanent card".into());
    }
    let timing = c
        .abilities
        .iter()
        .filter(|a| matches!(a, AbilityDef::CastTiming(_)))
        .count();
    if timing > 1 || timing == 1 && spells != 1 {
        p.push("a casting restriction must belong to one spell".into());
    }
    let mut kw = c.keywords.clone();
    kw.sort();
    kw.dedup();
    if kw.len() != c.keywords.len() {
        p.push("duplicate keyword".into());
    }
    if c.abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::Commander(card_model::CommanderRule::Companion(_))
            )
        })
        .count()
        > 1
    {
        p.push("a companion needs one requirement".into());
    }
    let mut limits = c.abilities.iter().filter_map(|a| match a {
        AbilityDef::Commander(card_model::CommanderRule::DeckLimit(n)) => Some(*n),
        _ => None,
    });
    if matches!(limits.next(), Some(Some(0 | 1))) || limits.next().is_some() {
        p.push("a card needs a single deck limit greater than one or no maximum".into());
    }
    // CR 118.8, 118.9d. Check the full payment against each alternative
    // below. An optional keyword may add to one fixed, mandatory price.
    let mut fixed = None;
    let mut choices = None;
    let mut optional = None;
    for ability in &c.abilities {
        let duplicate = match ability {
            AbilityDef::AdditionalCost(x) => fixed.replace(x).is_some(),
            AbilityDef::AdditionalCostChoice(options) => {
                choices.replace(options.as_slice()).is_some()
            }
            AbilityDef::OptionalCost { cost, .. } => optional.replace(cost).is_some(),
            _ => false,
        };
        if duplicate {
            p.push("multiple additional cost instructions".into());
        }
    }
    let reveal = fixed.and_then(|cost| cost.reveal_from_hand.as_deref());
    if reveal.is_some()
        != matches!(
            c.spell_ability(),
            Some(Body::Effect(Mode {
                effect: Effect::ExileByReveal(_),
                ..
            }))
        )
        || reveal.is_some_and(|ch| {
            ch.count != 1
                || choices.is_some()
                || optional.is_some()
                || c.abilities
                    .iter()
                    .any(|a| matches!(a, AbilityDef::AlternativeCost(_)))
                || fixed
                    != Some(&Cost {
                        reveal_from_hand: Some(Box::new(ch.clone())),
                        ..Default::default()
                    })
        })
    {
        p.push("compare against one mandatory reveal from hand".into());
    }
    if c.spell_ability().is_some_and(Body::grouped_modes)
        && (choices.is_some()
            || optional.is_some()
            || c.abilities
                .iter()
                .any(|a| matches!(a, AbilityDef::TargetReduction { .. })))
    {
        p.push("grouped modes need a single set of additional cost choices".into());
    }
    if choices.is_some() && (fixed.is_some() || optional.is_some()) {
        p.push("multiple additional cost instructions".into());
    }
    let none = Cost::default();
    let combined;
    let additional = if let Some(options) = choices {
        options
    } else if let (Some(must), Some(extra)) = (fixed, optional) {
        if let Some(all) = must.with(extra) {
            // Validate the non-waterbend costs together. The printed
            // waterbend component is checked separately.
            check_cost(
                &Cost {
                    waterbend: false,
                    ..all.clone()
                },
                false,
                &mut |m| p.push(m),
            );
            combined = all;
            std::slice::from_ref(&combined)
        } else {
            p.push("overlapping mandatory and optional payments".into());
            std::slice::from_ref(must)
        }
    } else {
        std::slice::from_ref(fixed.or(optional).unwrap_or(&none))
    };
    // D-159. Two overlapping graveyard payments require a joint
    // choice. D-2386 supplies that choice for evidence only.
    if c.keywords.contains(&card_model::Keyword::Delve)
        && (additional
            .iter()
            .any(|x| x.exile_from_graveyard.is_some() && x.evidence().is_none())
            || c.abilities.iter().any(|a| {
                matches!(a, AbilityDef::AlternativeCost(alt)
                if alt.cost.exile_from_graveyard.is_some())
            }))
    {
        p.push("delve combined with another graveyard exile payment".into());
    }
    // X in the mana cost, or "pay X life" in the additional cost (CR 107.3a).
    let card_has_x = c.mana_cost.as_ref().is_some_and(|m| m.has_x())
        || c.abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::AdditionalCost(x) if x.life_x || x.exile_x() || x.choice_x.is_some() || (x.waterbend && x.mana.as_ref().is_some_and(card_model::ManaCost::has_x))));
    let kicker_x = c.abilities.iter().any(|a| {
        matches!(a,
            AbilityDef::OptionalCost { kind: card_model::OptionalCostKind::Kicker, cost }
                if cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x))
    });
    // "Has [quoted ability]" names an ability of the card's `granted` list.
    let rules = Rules::face(c);
    // CR 607.2d. Each half must be printed on this face, with no
    // second chooser or other effect able to read the same link.
    {
        use cm::ContinuousEffect as E;
        let choose = rules.count(|a| matches!(a, AbilityDef::ChooseAsAttached));
        let name = rules.count(|e| matches!(e, E::SetAttachedName));
        let kind = rules.count(|e| matches!(e, E::SetAttachedCreatureType));
        if (choose, name, kind) != (0, 0, 0) && !(
            (choose, name, kind) == (1, 1, 1)
            && c.has_type(CardType::Artifact) && c.creature_types.iter().any(|s| s == "Equipment")
            && c.abilities.contains(&AbilityDef::ChooseAsAttached)
            && c.abilities.iter().any(|a| matches!(a, AbilityDef::Static {
                affected: cm::Affected::Enchanted, only_if: None, effects,
            } if effects.contains(&E::SetAttachedName) && effects.contains(&E::SetAttachedCreatureType)))
        ) {
            p.push("attachment choices require one printed pair on the same Equipment".into());
        }
    }

    // CR 608.2i. The per-player history is enabled for physical cards
    // with bending triggers. Other contexts need their own watchers.
    let checks_bending = |c: &Condition| matches!(c, Condition::BentAllThisTurn);
    if rules.has(checks_bending)
        && c.abilities.iter().chain(&c.granted).any(|a| {
            !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::YouBend,
                    ..
                }
            ) && Rules::of(a).has(checks_bending)
        })
    {
        p.push("checking all four kinds of bending requires a bending trigger".into());
    }

    if rules.has(|e| matches!(e, Effect::ExileOpponentsTopPrivately))
        && (super::links::private_linked_price(c).is_none()
            || rules.count(|e| matches!(e, Effect::ExileOpponentsTopPrivately)) != 1
            || rules.has(|e| matches!(e, Effect::Imprint(_) | Effect::ExileLinkedPrivateTop)))
    {
        p.push("private entry exile needs its own linked one-play permission".into());
    }
    // D-1543. CR 607.2a. Only a printed combat trigger and the
    // corresponding class level may share the private exile.
    if rules.has(|e| matches!(e, Effect::ExileLinkedPrivateTop))
        || rules.has(|item| matches!(item, cm::PlayerRule::ClassExile))
    {
        let hit = c.abilities.iter().any(|a| {
            matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Damage {
                        combat: Some(true),
                        to: card_model::DamageTo::Player(_),
                        per: card_model::DamagePer::Each,
                        ..
                    },
                    body: Body::Effect(Mode {
                        effect: Effect::ExileLinkedPrivateTop,
                        ..
                    }),
                    intervening_if: None,
                    once_each_turn: false
                }
            )
        });
        let level=c.abilities.iter().any(|a|matches!(a,AbilityDef::Static{
            affected:card_model::Affected::This,
            only_if:Some(Condition::ClassLevel{level:3,at_least:true}),
            effects
        } if matches!(effects.as_slice(), [card_model::ContinuousEffect::GrantAbilities(indices)] if indices.iter().any(|&i|
            matches!(c.granted.get(i as usize),Some(AbilityDef::PlayerRule{who:Who::You,rule:card_model::PlayerRule::ClassExile,only_if:None}))))));
        if !hit
            || !level
            || rules.count(|e| matches!(e, Effect::ExileLinkedPrivateTop)) != 1
            || rules.count(|item| matches!(item, cm::PlayerRule::ClassExile)) != 1
            || rules.has(|item| matches!(item, cm::Effect::Hideaway(..)))
            || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
        {
            p.push("linked private exile requires a single combat trigger and its level-three class rule".into());
        }
    }
    // D-2225. The permission and grant turn on at the same level,
    // but the former also applies to printed instances of sneak.
    let mut graveyard_sneak = None;
    if rules.has(|item| matches!(item, cm::PlayerRule::GraveyardSneak)) {
        if c.abilities
            .contains(&AbilityDef::graveyard_sneak_permission())
        {
            graveyard_sneak = c.granted.iter().enumerate().find_map(|(i, a)| {
                (matches!(
                    a,
                    AbilityDef::AlternativeCost(card_model::AltCost {
                        kind: card_model::AltKind::Sneak,
                        ..
                    })
                ) && c
                    .abilities
                    .contains(&AbilityDef::graveyard_creature_grant(i as u16)))
                .then_some(i)
            });
        }
        if graveyard_sneak.is_none()
            || rules.count(|item| matches!(item, cm::PlayerRule::GraveyardSneak)) != 1
        {
            p.push("graveyard sneak requires one matching Class level grant and permission".into());
        }
    }
    // D-1140. CR 607. Both ends of the link must be on this face
    // and use the same ordinary counter.
    if rules.has(|item| matches!(item, cm::Effect::NoteActivationMana))
        || rules.has(|item| matches!(item, cm::ManaProduce::StoredType))
    {
        let linked = c.abilities.iter().find_map(|a| match a {
            AbilityDef::Mana {
                produce: card_model::ManaProduce::StoredType,
                cost,
                ..
            } => cost.remove_counters,
            _ => None,
        });
        if rules.count(|item| matches!(item, cm::Effect::NoteActivationMana)) != 1
            || rules.count(|item| matches!(item, cm::ManaProduce::StoredType)) != 1
            || !linked.is_some_and(|(kind, _)| {
                matches!(kind, card_model::CounterKind::Named(_))
                    && kind.keyword().is_none()
                    && card_model::mana_storage(kind)
                        .iter()
                        .all(|a| c.abilities.contains(a))
            })
        {
            p.push("type storage requires one matching pair of activated abilities".into());
        }
    }
    // CR 702.95a. The two entry conditions and their untargeted
    // instructions form a single keyword on the printed creature.
    if rules.has(|item| matches!(item, cm::Effect::Soulbond))
        || rules.has(|item| matches!(item, cm::Condition::CanPair))
        || rules.has(|item| matches!(item, cm::Affected::Pair))
    {
        let exactly_one = |own| {
            let trigger = card_model::soulbond_trigger(own);
            c.abilities.iter().filter(|a| **a == trigger).count() == 1
        };
        if !creature
            || !exactly_one(true)
            || !exactly_one(false)
            || rules.count(|item| matches!(item, cm::Effect::Soulbond)) != 2
            || rules.count(|item| matches!(item, cm::Condition::CanPair)) != 2
        {
            p.push("soulbond needs both entry triggers on one creature".into());
        }
    }
    // CR 607.2a. One printed link per face. The effects must be
    // on the same definition, never granted piecemeal.
    let links = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::Mana {
                    produce: card_model::ManaProduce::ImprintedColor,
                    ..
                } | AbilityDef::ImprintReduction(_)
            )
        })
        .count();
    let returns=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Activated{body:Body::Effect(Mode{effect:Effect::LinkedToHands,targets,groups}),from:ActivationZone::Battlefield,..}
        if targets.is_empty()&&groups.is_empty())).count();
    if returns != rules.count(|item| matches!(item, cm::Effect::LinkedToHands))
        || (rules.has(|item| matches!(item, cm::ManaProduce::IfLinked { .. })) && returns != 1)
    {
        p.push("a linked mana count needs an entry exile with a matching return activation".into());
    }
    let copy_links = c.abilities.iter().filter(|a| matches!(a,
        AbilityDef::Activated { body: Body::Effect(Mode { targets, effect: Effect::May(inner), .. }), .. }
            if targets.is_empty() && matches!(inner.as_ref(),
                Effect::PlayNow { from: card_model::PlaySource::ImprintedCopies, .. }))).count();
    let imprints=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Triggered{when:Trigger::Enters(card_model::ObjFilter::This),intervening_if:None,once_each_turn:false,
            body: Body::Effect(Mode{effect:Effect::May(inner),targets,..})}
            if targets.is_empty() && matches!(inner.as_ref(),Effect::Imprint(exile) if matches!(exile.as_ref(),Effect::ChooseCards{from:card_model::CardZone::Hand,..})))).count();
    let hideaway = c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Triggered {when:Trigger::Enters(card_model::ObjFilter::This),intervening_if:None,once_each_turn:false,
            body:Body::Effect(Mode{effect:Effect::Hideaway(1..), targets,..})}
            if targets.is_empty())).count();
    let leave_to_hand = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a, AbilityDef::Triggered {
            when: Trigger::Leaves(cm::ObjFilter::This),
            body: Body::Effect(Mode {targets, groups, effect: Effect::LinkedGroupToHands}),
            intervening_if: None, once_each_turn: false
        } if targets.is_empty() && groups.is_empty())
        })
        .count();
    // D-2714. A single printed hideaway can instead link to an
    // unconditional return on departure. Count the pair only once.
    let hideaway_returns = usize::from(hideaway == 1 && leave_to_hand == 1);
    // CR 607.2a, 607.4. Each printed hideaway ability exiles a card.
    // A single damage trigger can refer to the combined group by
    // explicitly allowing one play, even after copied entry triggers.
    let one_from_hideaway=c.abilities.iter().any(|a|matches!(a,AbilityDef::Triggered{
        when:Trigger::Damage{by:Some(card_model::ObjFilter::This),to:card_model::DamageTo::Player(Who::Any),combat:Some(true),per:card_model::DamagePer::Each},
        intervening_if:Some(Condition::HasLinkedExile),
        body:Body::Effect(Mode{targets,groups,effect:Effect::PlayNow{
            from:card_model::PlaySource::Hideaway,count:Some(1),..
        }}),once_each_turn:false
    } if targets.is_empty()&&groups.is_empty()));
    if (hideaway > 1 && !one_from_hideaway)
        || hideaway != rules.count(|item| matches!(item, cm::Effect::Hideaway(..)))
        || usize::from(hideaway > 0)
            != hideaway_returns + rules.count(|item| matches!(item, cm::PlaySource::Hideaway))
        || hideaway_returns > 0
            && (rules.has(|item| matches!(item, cm::Condition::HasLinkedExile))
                || rules.has(|item| {
                    matches!(item, cm::Effect::Imprint(..) | cm::Effect::ExileTop { .. })
                }))
        || one_from_hideaway
            && (rules.count(|item| matches!(item, cm::Condition::HasLinkedExile)) != 1
                || rules.has(|item| matches!(item, cm::Effect::ExileTop { .. }))
                || rules.has(|item| matches!(item, cm::Effect::Imprint(..)))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
        || hideaway > 0
            && (links > 0
                || instant_or_sorcery
                || c.layout != Layout::Normal
                || back.is_some()
                || Rules::of(&c.granted).has(|from| matches!(from, cm::PlaySource::Hideaway)))
    {
        p.push(
            "hideaway needs matching printed entry triggers and one linked play or return".into(),
        );
    }
    // CR 107.3f, 506.4c. The optional tap price binds X on a
    // self-attack trigger. Direct damage can use any one attacker.
    let mut taps = 0;
    let mut recipients = 0;
    for ability in &c.abilities {
        if let AbilityDef::Triggered {
            when: Trigger::Attacks(card_model::ObjFilter::This),
            body:
                Body::Effect(Mode {
                    effect: Effect::May(inner),
                    ..
                }),
            ..
        } = ability
            && let Effect::TapForX { paid, .. } = inner.as_ref()
        {
            taps += 1;
            recipients +=
                Rules::of(paid).count(|item| matches!(item, cm::TargetRef::AttackDestination));
        } else if let AbilityDef::Triggered {
            when: Trigger::Attacks(_),
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect:
                        Effect::DealDamage {
                            to: TargetRef::AttackDestination,
                            by: card_model::DamageBy::This | card_model::DamageBy::Triggering,
                            ..
                        },
                    ..
                }),
            ..
        } = ability
            && targets.is_empty()
            && groups.is_empty()
        {
            recipients += 1;
        }
    }
    if taps != rules.count(|item| matches!(item, cm::Effect::TapForX { .. })) {
        p.push("variable taps require an optional self attack trigger".into());
    }
    if recipients != rules.count(|item| matches!(item, cm::TargetRef::AttackDestination)) {
        p.push("attack recipient needs an individual attack trigger".into());
    }
    let graveyard_links = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::Mana {
                    produce: card_model::ManaProduce::ExiledColors,
                    ..
                }
            )
        })
        .count();
    let groups=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Triggered{when:Trigger::Enters(card_model::ObjFilter::This),body:Body::Effect(m),intervening_if:None,once_each_turn:false}
            if matches!(&m.effect,Effect::Imprint(inner) if exiled_graveyard_group(m,inner)))).count();
    // D-2234. Keep the replacement and upkeep trigger on one printed
    // source. Their link cannot mix with a different exile group.
    let resolution_links = c
        .granted
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            matches!(
                a,
                AbilityDef::Replacement {
                    replaces: Replaces::RememberedSpellToGraveyard,
                    with: ReplaceWith::LinkedExile,
                }
            )
            .then_some(i)
        })
        .collect::<Vec<_>>();
    let random_casts = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::BeginningOf {
                        step: card_model::TriggerStep::Upkeep,
                        whose: Who::You
                    },
                    once_each_turn: false,
                    intervening_if: Some(Condition::Compare {
                        amount: Amount::LinkedCardCount,
                        cmp: card_model::Cmp::AtLeast,
                        n: 1..
                    }),
                    body: Body::Effect(Mode {
                        effect: Effect::PlayNow {
                            from: card_model::PlaySource::RandomLinkedSpell,
                            ..
                        },
                        ..
                    })
                }
            )
        })
        .count();
    if (!resolution_links.is_empty()
        || rules.has(|item| matches!(item, cm::PlaySource::RandomLinkedSpell)))
        && (instant_or_sorcery
            || hideaway > 0
            || imprints > 0
            || random_casts != 1
            || rules.count(|item| matches!(item, cm::PlaySource::RandomLinkedSpell)) != 1
            || rules.count(|item| matches!(item, cm::ReplaceWith::LinkedExile)) != 1
            || !matches!(resolution_links.as_slice(), [i] if
                c.abilities.iter().filter(|a|a.spell_resolution_rule() == Some(*i as u16)).count() == 1))
    {
        p.push("a random linked spell needs a single printed resolution replacement and upkeep trigger".into());
    }
    // CR 607.2a. Only the linked entry ability and the activation
    // using X can supply and consume this temporary group.
    let hand_exiles = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
        AbilityDef::Triggered { when:Trigger::Enters(card_model::ObjFilter::This),
            intervening_if:None, once_each_turn:false,
            body:Body::Effect(Mode { targets, groups, effect:Effect::Imprint(exile) }) }
        if targets.is_empty() && groups.is_empty() && **exile==Effect::temporary_hand_exile())
        })
        .count();
    let hand_copies = c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Activated {
            from:ActivationZone::Battlefield,cost,
            body:Body::Effect(Mode { targets, groups, effect:Effect::Seq(steps) }), ..
        } if targets.is_empty() && groups.is_empty()
            && cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
            && matches!(steps.as_slice(),[
                Effect::ChooseLinkedCreatureForX,
                Effect::BecomeCopy {recipient:None,what:ObjRef::Noted,except,keep_ability:false,until_end_of_turn:false}
            ] if except.is_empty()))).count();
    if hand_exiles != hand_copies
        || hand_copies != rules.count(|item| matches!(item, cm::Effect::ChooseLinkedCreatureForX))
        || hand_exiles > 0
            && (instant_or_sorcery
                || hideaway > 0
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
    {
        p.push("a copy at X needs one linked temporary exile from revealed hands".into());
    }
    let collections = c
        .abilities
        .iter()
        .filter(|a| {
            a.exiles_death_components()
                && matches!(
                    a,
                    AbilityDef::Triggered {
                        body: Body::Effect(Mode {
                            effect: Effect::May(_),
                            ..
                        }),
                        ..
                    }
                )
        })
        .count();
    if collections
        != c.abilities
            .iter()
            .filter(|a| linked_sacrifice_return(a))
            .count()
        || collections > 0
            && (instant_or_sorcery
                || hideaway > 0
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
    {
        p.push("an end-step sacrifice needs its own linked group of graveyard cards".into());
    }
    let stats = c.abilities.iter().filter(|a| linked_card_stats(a)).count();
    let graveyard_activations = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
        AbilityDef::Activated{body:Body::Effect(m),from:ActivationZone::Battlefield,..}
            if matches!(&m.effect,Effect::Imprint(inner) if exiled_graveyard_group(m,inner)))
        })
        .count();
    if stats != graveyard_activations
        || stats * 2 + random_casts + collections
            != rules.count(|item| matches!(item, cm::Amount::LinkedCardCount))
        || stats > 0
            && (hideaway > 0
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
                || rules.has(|item| matches!(item, cm::Effect::ExileForOwnerToken))
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
    {
        p.push("linked power and toughness require one printed graveyard exile activation".into());
    }
    let opponent_exiles = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a, AbilityDef::Triggered {
            when: Trigger::Dies(_), body: Body::Effect(m),
            intervening_if: None, once_each_turn: false,
        } if matches!(&m.effect,Effect::Imprint(inner) if opponents_exile_creatures(m,inner)))
        })
        .count();
    let sheltered=c.abilities.iter().filter(|a|
        matches!(a,AbilityDef::Activated{body:Body::Effect(m),from:ActivationZone::Battlefield,..}
            if matches!(&m.effect,Effect::Imprint(inner) if exile_controlled_creature(m,inner)))
    ).count();
    let combat_exiles = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,AbilityDef::Triggered{
            when:Trigger::BeginningOf { step:card_model::TriggerStep::BeginCombat, whose:Who::You },
            body:Body::Effect(m),intervening_if:None,once_each_turn:false}
            if matches!(&m.effect,Effect::Imprint(inner) if optional_graveyard_exile(m,inner)))
        })
        .count();
    let graveyard_targets=c.abilities.iter().filter(|a|
        matches!(a,AbilityDef::Activated{body:Body::Effect(m),from:ActivationZone::Battlefield,..}
            |AbilityDef::Triggered{when:Trigger::Enters(card_model::ObjFilter::This),body:Body::Effect(m),intervening_if:None,once_each_turn:false}
            if matches!(&m.effect,Effect::Imprint(inner) if exiled_graveyard_target(m,inner)))
    ).count();
    let discard_links=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Triggered{when:Trigger::Discards(Who::You)|Trigger::DiscardsMatching{who:Who::You,one_or_more:false,..},
            body:Body::Effect(Mode{targets,groups,effect:Effect::May(yes)}),intervening_if:None,once_each_turn:false}
            if targets.is_empty()&&groups.is_empty()&&matches!(yes.as_ref(),Effect::Imprint(exiled)
                if matches!(exiled.as_ref(),Effect::Exile{what:ObjRef::DiscardedCard})))).count();
    let discarded=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Triggered{when:Trigger::Discards(Who::You)|Trigger::DiscardsMatching{who:Who::You,one_or_more:false,..},
            body:Body::Effect(Mode{targets,groups,effect:Effect::Imprint(exiled)}),intervening_if:None,once_each_turn:false}
            if targets.is_empty()&&groups.is_empty()&&matches!(exiled.as_ref(),Effect::Exile{what:ObjRef::DiscardedCard}))).count();
    let hand_groups=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(Mode{targets,groups,effect:Effect::LinkedGroupToHands}),..}
            if targets.is_empty()&&groups.is_empty())).count();
    // D-2147. A printed draw replacement owns a separate
    // pair returning every linked card, without reading its face.
    let hidden_draws = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::Replacement {
                    replaces: Replaces::Draw(card_model::DrawCondition::Each),
                    with: ReplaceWith::DrawInstead(card_model::DrawAction::ExileHidden)
                }
            )
        })
        .count();
    let hidden_returns=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(steps)}),..}
            if targets.is_empty() && groups.is_empty() && matches!(steps.as_slice(),
                [Effect::Note(group),Effect::LoseLife{who:PlayerRef::You,amount:Amount::Noted(cards)}]
                if **group==Effect::LinkedGroupToHands && cards.is_empty()))).count();
    if hidden_draws != hidden_returns
        || hidden_draws
            != rules.count(|item| {
                matches!(
                    item,
                    cm::ReplaceWith::DrawInstead(cm::DrawAction::ExileHidden)
                )
            })
        || hidden_draws > 0
            && (hidden_draws != 1
                || instant_or_sorcery
                || rules.has(|item| matches!(item, cm::Effect::Imprint(..)))
                || rules.has(|item| {
                    matches!(
                        item,
                        cm::Cost {
                            behold_exile: Some(_),
                            ..
                        }
                    )
                }))
    {
        p.push("a hidden draw exile needs its own printed group return and life loss".into());
    }
    // D-1213. A printed entry and departure can also own this
    // group link. The two patterns must not share the same source.
    let mixed_entries = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
        AbilityDef::Triggered{when:Trigger::Enters(card_model::ObjFilter::This),
            body:Body::Effect(m),intervening_if:None,once_each_turn:false}
            if mixed_entry(m))
        })
        .count();
    // D-1558. A cast cost can own the link only on the
    // printed permanent that spell becomes. Keep other
    // prices and other exile links out of this pair.
    let behold = fixed.and_then(|cost| cost.behold_exile);
    if rules.count(|item| {
        matches!(
            item,
            cm::Cost {
                behold_exile: Some(_),
                ..
            }
        )
    }) != usize::from(behold.is_some())
        || behold.is_some()
            && (instant_or_sorcery
                || optional.is_some()
                || choices.is_some()
                || c.abilities
                    .iter()
                    .any(|a| matches!(a, AbilityDef::AlternativeCost(_)))
                || fixed
                    != Some(&Cost {
                        behold_exile: behold,
                        ..Cost::default()
                    })
                || mixed_entries + hand_groups != 0
                || rules.has(|item| matches!(item, cm::Effect::Imprint(..))))
    {
        p.push("behold and exile needs a single printed permanent spell cost".into());
    }
    let group_returns = hand_groups + leave_to_hand + hidden_returns;
    if discarded != hand_groups
        || mixed_entries + usize::from(behold.is_some()) + hideaway_returns != leave_to_hand
        || group_returns != rules.count(|item| matches!(item, cm::Effect::LinkedGroupToHands))
        || group_returns > 0
            && (hideaway > 0 && group_returns != hideaway_returns
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
                || rules.has(|item| matches!(item, cm::Effect::ExileForOwnerToken))
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
    {
        p.push(
            "a linked group return needs a matching printed discard, entry exile, hideaway or behold cost"
                .into(),
        );
    }
    let discard_uses=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(v)}),..}
            if targets.is_empty()&&groups.is_empty()&&matches!(v.as_slice(),[
                Effect::ChooseLinkedCard,Effect::PutInto{what:ObjRef::Noted,to:card_model::CardDest::Graveyard,..},
                Effect::If{..},Effect::If{..}]))).count();
    if discard_links != discard_uses
        || discard_uses != rules.count(|item| matches!(item, cm::Effect::ChooseLinkedCard))
    {
        p.push("a choice among discarded cards needs a linked exile trigger".into());
    }
    // D-962. A single discard or death exile can own the link.
    // A copied death trigger still uses the original printed ability.
    let death_cards=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Triggered{when:Trigger::Dies(card_model::ObjFilter::Matching(filter)),intervening_if:None,once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::May(yes)})}
            if targets.is_empty()&&groups.is_empty()&&filter.token==Some(false)&&filter.types==[CardType::Creature]
                && matches!(yes.as_ref(),Effect::IfDone{ first, then }
                    if matches!(then.as_ref(),Effect::LinkedOthersToGraveyards)
                        && matches!(first.as_ref(),Effect::Imprint(inner)
                            if matches!(inner.as_ref(),Effect::Exile{what:ObjRef::EventGraveyardCard}))))).count();
    let linked_copies=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Activated{from:ActivationZone::Battlefield,body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(v)}),..}
            if targets.is_empty()&&groups.is_empty()&&matches!(v.as_slice(),[
                Effect::Note(copy),Effect::DelayedTrigger{objects:Some(ObjRef::Noted),..}
            ] if matches!(copy.as_ref(),Effect::CopyPermanent{what:card_model::CopyWhat::LinkedCard,..}))
    )).count();
    if death_cards != linked_copies
        || linked_copies != rules.count(|item| matches!(item, cm::CopyWhat::LinkedCard))
        || death_cards != rules.count(|item| matches!(item, cm::Effect::LinkedOthersToGraveyards))
    {
        p.push("a card-copy activation needs a matching death trigger and return".into());
    }
    // CR 607.2a, 607.3. One source of links and two independent
    // consumers, all on this face. No other imprint can share the link.
    let chapter_life=c.abilities.iter().filter(|a| matches!(a,
        AbilityDef::Triggered{when:Trigger::Chapter(1),intervening_if:None,once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(steps)})}
        if targets.is_empty() && groups.is_empty() && matches!(steps.as_slice(),[
            Effect::Imprint(exile), Effect::GainLife{who:PlayerRef::You,amount:Amount::NotedTotal(cm::Measure::ManaValue)}
        ] if super::links::permanent_from_own_graveyard(exile)))).count();
    let chapter_value = c
        .abilities
        .iter()
        .filter(|a| super::links::value_chapter(a))
        .count();
    let chapter_return = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
        AbilityDef::Triggered{when:Trigger::Chapter(3),intervening_if:None,once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::ReturnWithLinkedCards})}
        if targets.is_empty() && groups.is_empty())
        })
        .count();
    if chapter_life != chapter_value
        || chapter_life != chapter_return
        || chapter_value != rules.count(|v| matches!(v, cm::Amount::LinkedCardsManaValue))
        || chapter_return != rules.count(|v| matches!(v, cm::Effect::ReturnWithLinkedCards))
        || chapter_life > 0
            && (hideaway > 0
                || chapter_life != 1
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile)))
    {
        p.push("linked mana value requires matching exile, counter and return chapters".into());
    }
    let chapter_exiles = c.abilities.iter().filter(|a| matches!(a,
        AbilityDef::Triggered { when: Trigger::Chapter(1), intervening_if: None, once_each_turn: false, body: Body::Effect(m) }
        if matches!(&m.effect,Effect::Imprint(inner) if chapter_exile(m,inner)))).count();
    let chapter_casts = c
        .abilities
        .iter()
        .filter(|a| linked_chapter_cast(a))
        .count();
    if chapter_casts != rules.count(|item| matches!(item, cm::PlaySource::LinkedChapterSpells))
        || chapter_exiles != usize::from(chapter_casts > 0)
        || chapter_casts > 0
            && (hideaway > 0
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile)))
    {
        p.push("chapter casts require a single matching opening exile chapter".into());
    }
    // D-967. One trigger can link to itself (CR 607.1c).
    let repeated_copies=c.abilities.iter().filter(|ability|matches!(ability,
        AbilityDef::Triggered{ body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(steps)}),.. }
            if targets.is_empty() && groups.is_empty() && matches!(steps.as_slice(),[
                Effect::Imprint(link),
                Effect::PlayNow{from:card_model::PlaySource::ImprintedCopies,..},
            ] if random_graveyard_exile(link,PlayerRef::You)))).count();
    let linked_prices: Vec<_> = c
        .abilities
        .iter()
        .filter_map(|a| linked_spell_price(c, a))
        .collect();
    if !linked_prices.is_empty()
        && (hideaway > 0
            || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
            || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile)))
    {
        p.push("a linked free spell needs its own exile group".into());
    }
    // CR 607.2a, 607.3. The attack checks this exact public
    // link twice. A copied entry may have supplied several cards.
    let spell_entries = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a, AbilityDef::Triggered {
            when: Trigger::Enters(cm::ObjFilter::This),
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false
        } if matches!(&mode.effect, Effect::Imprint(exile)
            if super::links::exiled_opposing_spell(mode, exile)))
        })
        .count();
    let spell_attacks = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a, AbilityDef::Triggered {
            when: Trigger::Attacks(cm::ObjFilter::This),
            body: Body::Effect(Mode {
                targets, groups,
                effect: Effect::PlayNow { from: cm::PlaySource::LinkedSpellCards, .. }
            }),
            intervening_if: Some(Condition::HasLinkedExile),
            once_each_turn: false
        } if targets.is_empty() && groups.is_empty())
        })
        .count();
    if spell_entries != spell_attacks
        || spell_attacks != rules.count(|item| matches!(item, cm::PlaySource::LinkedSpellCards))
        || spell_entries > 0
            && (instant_or_sorcery
                || hideaway != 0
                || c.layout != Layout::Normal
                || back.is_some()
                || rules.count(|item| matches!(item, cm::Condition::HasLinkedExile)) != 1
                || rules.count(|item| matches!(item, cm::Effect::Imprint(..))) != 1
                || rules.has(|item| {
                    matches!(
                        item,
                        cm::ReplaceWith::LinkedExile | cm::ReplaceWith::LinkedExileGainLife(..)
                    )
                })
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
    {
        p.push("an attack cast needs one printed entry exiling an opposing spell".into());
    }
    let attack_links=c.abilities.iter().filter(|a|matches!(a,AbilityDef::Triggered{
        when:Trigger::Enters(card_model::ObjFilter::This),body:Body::Effect(mode),intervening_if:None,once_each_turn:false
    } if matches!(&mode.effect,Effect::Imprint(exile) if temporary_attack_exile(mode,exile)))).count();
    if attack_links != rules.count(|item| matches!(item, cm::CopyWhat::LinkedPerOpponent))
        || attack_links
            != c.abilities
                .iter()
                .filter(|a| attacking_linked_copies(c, a))
                .count()
        || (attack_links > 0
            && (hideaway > 0
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))))
    {
        p.push("attacking copies need one linked exile until the source leaves".into());
    }
    let temporary_links=c.abilities.iter().filter(|a|matches!(a,AbilityDef::Triggered{
        when:Trigger::Enters(card_model::ObjFilter::This),body:Body::Effect(mode),intervening_if:None,once_each_turn:false
    } if matches!(&mode.effect,Effect::Imprint(exile) if temporary_player_exile(mode,exile)))).count();
    if temporary_links != rules.count(|item| matches!(item, cm::TargetFilter::LinkedExiledAtX))
        || temporary_links != c.abilities.iter().filter(|a| linked_exile_at_x(a)).count()
        || (temporary_links > 0
            && (hideaway > 0
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))))
    {
        p.push("a linked X target requires a single temporary exile and printed activation".into());
    }
    // D-1847. A single printed death link can support both
    // the untargeted activation cost and a targeted return.
    let death_exiles = c
        .abilities
        .iter()
        .filter(|a| a.exiles_death_components())
        .count();
    let linked_costs = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,AbilityDef::Activated{
        from:ActivationZone::Battlefield, cost, ..} if cost.process_linked_creature)
        })
        .count();
    let creature_returns=c.abilities.iter().filter(|a|matches!(a,AbilityDef::Activated{
        from:ActivationZone::Battlefield, cost,
        body:Body::Effect(Mode { targets,groups,effect:Effect::PutInto{
            what:ObjRef::Target(0), to:card_model::CardDest::Battlefield{tapped:true},
            shuffle:false,controller:Some(PlayerRef::You),transformed:false,below:0,counters,entering
        }}),..
    } if cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
        && targets==&[TargetFilter::LinkedCreatureAtX] && groups.is_empty()
        && counters.is_empty() && entering.is_empty())).count();
    if death_exiles != collections + usize::from(linked_costs + creature_returns > 0)
        || linked_costs
            != rules.count(|item| {
                matches!(
                    item,
                    cm::Cost {
                        process_linked_creature: true,
                        ..
                    }
                )
            })
        || creature_returns
            != rules.count(|item| matches!(item, cm::TargetFilter::LinkedCreatureAtX))
        || (death_exiles > 0
            && (hideaway > 0
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))))
    {
        p.push("a creature-card payment or linked return needs one printed death exile".into());
    }
    let uses = rules.count(|item| matches!(item, cm::Effect::Imprint(..)));
    let emblem_links = if rules.has(|item| matches!(item, cm::ReplaceWith::EntersEmblem { .. }))
        || rules.has(|item| matches!(item, cm::PlayerRule::PlayEmblemExile))
    {
        match entry_emblem_links(c) {
            Some(n) if n == uses => n,
            _ => {
                p.push("an entry emblem requires a single linked play grant with printed loyalty exiles".into());
                0
            }
        }
    } else {
        0
    };
    // D-1797. The combined trigger is a single link.
    let shared = c.abilities.iter().filter(|a| matches!(a,
        AbilityDef::Triggered{when,body:Body::Effect(m),intervening_if:None,once_each_turn:false}
            if shared_exile_event(when) && matches!(&m.effect,Effect::Imprint(inner) if linked_graveyard_choice(m,inner))
    )).count();
    let shared_costs = c
        .abilities
        .iter()
        .filter(|a| matches!(a, AbilityDef::SharedExiledTypeReduction))
        .count();
    let type_damage =
        rules.count(|item| matches!(item, cm::Condition::SharesCardTypeWithLinkedExile));
    if type_damage > 0
        && (type_damage != 1
            || shared_costs != 0
            || shared != 1
            || uses != 1
            || !linked_type_damage_pair(c))
    {
        p.push("linked type damage needs a single graveyard exile on entry and a land or spell trigger".into());
    }
    if shared_costs + type_damage != shared || (shared > 0 && hideaway > 0) {
        p.push("a shared-type ability needs its own graveyard exile on entry or attack".into());
    }
    let land_searches = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,AbilityDef::Triggered{
        when:Trigger::Enters(card_model::ObjFilter::This),body:Body::Effect(m),
        intervening_if:None,once_each_turn:false
    } if matches!(&m.effect,Effect::Imprint(inner) if exiled_distinct_lands(m,inner)))
        })
        .count();
    let random_entries = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,AbilityDef::Triggered{
        when:Trigger::BeginningOf{step:card_model::TriggerStep::EndStep,whose:Who::You},
        body:Body::Effect(Mode{targets,groups,effect:Effect::RandomLinkedEntry}),
        intervening_if:None,once_each_turn:false
    } if targets.is_empty() && groups.is_empty())
        })
        .count();
    if land_searches != random_entries
        || random_entries != rules.count(|item| matches!(item, cm::Effect::RandomLinkedEntry))
        || (land_searches > 0
            && (instant_or_sorcery
                || hideaway > 0
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))))
    {
        p.push("random entry requires an entry search for lands with different names".into());
    }
    let land_entries = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a, AbilityDef::Triggered {
                when: Trigger::Enters(card_model::ObjFilter::This),
                body: Body::Effect(m),
                intervening_if: None,
                once_each_turn: false,
            } if matches!(&m.effect, Effect::May(yes)
                if matches!(yes.as_ref(), Effect::Imprint(inner) if exiled_land_target(m, inner))))
        })
        .count();
    let land_mana = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a, AbilityDef::ManaTrigger {
                tapped: card_model::Affected::All(land),
                by: Who::Any,
                monarch: None,
                adds: card_model::ManaExtra::SameTypeIfLinkedName,
                to: card_model::ManaTo::TappedController,
            } if *land == card_model::Selector {
                types: vec![CardType::Land],
                ..Default::default()
            })
        })
        .count();
    // D-977. A printed pair of triggers, each resolving independently.
    let entry_exiles = c.abilities.iter().filter(|a| matches!(a,
        AbilityDef::Triggered{when: Trigger::Enters(card_model::ObjFilter::This),
            body: Body::Effect(m),intervening_if:None,once_each_turn:false}
            if matches!(match &m.effect {Effect::May(inner)=>inner.as_ref(), e=>e},Effect::Imprint(exile) if exiled_permanents(m,exile)))).count();
    let departures = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
        AbilityDef::Triggered{when: Trigger::Leaves(card_model::ObjFilter::This),
            body: Body::Effect(Mode{targets,groups,effect:Effect::LinkedToBattlefield{..}}),
            intervening_if:None,once_each_turn:false} if targets.is_empty()&&groups.is_empty())
        })
        .count();
    let linked_stats=c.abilities.iter().filter(|a|matches!(a,
        AbilityDef::Static{affected:card_model::Affected::This,only_if:None,effects}
            if matches!(effects.as_slice(),[card_model::ContinuousEffect::AddLinkedCreatureTypes,card_model::ContinuousEffect::SetLinkedBase]))).count();
    if linked_stats!=rules.count(|item|matches!(item,cm::ContinuousEffect::AddLinkedCreatureTypes))
        || linked_stats!=rules.count(|item|matches!(item,cm::ContinuousEffect::SetLinkedBase))
        || linked_stats>0 && !c.abilities.iter().any(|a|matches!(a,
            AbilityDef::Triggered{when:Trigger::Enters(card_model::ObjFilter::This),
                body: Body::Effect(Mode{targets,effect:Effect::May(exile),..}),..}
            if matches!(exile.as_ref(),Effect::Imprint(_))&&targets.as_slice()==[TargetFilter::Permanent(vec![card_model::Selector{
                types:vec![CardType::Creature],token:Some(false),..Default::default()
            }])]))
    {
        p.push("linked characteristics need one printed nontoken creature exile".into());
    }
    let repeated = c.abilities.iter().filter(|a| landfall_exile(a)).count();
    if repeated > 0 && (repeated != 1 || entry_exiles != 0 || departures != 1 || linked_stats != 0)
    {
        p.push("a recurring land entry exile needs one linked departure".into());
    }
    let entry_exiles = entry_exiles + repeated;
    if entry_exiles != departures + linked_stats
        || departures + collections
            != rules.count(|item| matches!(item, cm::Effect::LinkedToBattlefield { .. }))
        || entry_exiles > 0
            && (hideaway > 0
                || instant_or_sorcery
                || rules.has(|item| matches!(item, cm::Effect::ExileForOwnerToken))
                || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
                || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked)))
    {
        p.push(
            "a departure return or linked characteristics require one printed entry exile".into(),
        );
    }
    // CR 607.2a. A group exile and its restriction share a printed source.
    let combat_groups =
        rules.count(|item| matches!(item, cm::Trigger::EquippedBlocksOrBlockedByGroup));
    let group_exile = rules.count(|item| matches!(item, cm::Effect::MayExileCombatPartner));
    let bans = rules.count(|item| matches!(item, cm::PlayerRule::CantCastLinkedName));
    if combat_groups + group_exile + bans > 0
        && (combat_groups != 1
            || group_exile != 1
            || bans != 1
            || uses != 0
            || !c.has_type(CardType::Artifact)
            || !c.creature_types.iter().any(|s| s == "Equipment")
            || !c.abilities.contains(&AbilityDef::Triggered {
                when: Trigger::EquippedBlocksOrBlockedByGroup,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![],
                    groups: vec![],
                    effect: Effect::MayExileCombatPartner,
                }),
            })
            || !c.abilities.contains(&AbilityDef::PlayerRule {
                who: Who::Opponent,
                rule: cm::PlayerRule::CantCastLinkedName,
                only_if: None,
            }))
    {
        p.push("linked spell names need one printed Equipment group exile and its paired opponent restriction".into());
    }
    // CR 607.2a. Exactly one printed pair. An unrelated exile or
    // an ability supplied as a grant cannot create this permission.
    let linked_plays = rules.count(|item| {
        matches!(
            item,
            cm::PlayerRule::CastLinkedWithFlash | cm::PlayerRule::PlayLinkedAnyColor
        )
    });
    if linked_plays > 0 {
        let paired = c.abilities.iter().any(|a| {
            let entry = match a {
                AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: cm::PlayerRule::CastLinkedWithFlash,
                    only_if: Some(Condition::YourTurn),
                } => Mode::opponent_exiles_in_sequence(),
                AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: cm::PlayerRule::PlayLinkedAnyColor,
                    only_if: None,
                } => Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Imprint(Box::new(Effect::opponents_exile_from_hand())),
                },
                _ => return false,
            };
            c.abilities.contains(&AbilityDef::Triggered {
                when: Trigger::Enters(cm::ObjFilter::This),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(entry),
            })
        });
        if linked_plays != 1
            || uses != 1
            || instant_or_sorcery
            || !paired
            || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
            || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
        {
            p.push(
                "linked play requires one printed exile trigger and its matching permission".into(),
            );
        }
    }
    if uses
        != imprints
            + linked_plays
            + emblem_links
            + hand_exiles
            + shared
            + entry_exiles
            + mixed_entries
            + graveyard_activations
            + groups
            + land_searches
            + land_entries
            + graveyard_targets
            + combat_exiles
            + sheltered
            + opponent_exiles
            + discard_links
            + discarded
            + death_cards
            + death_exiles
            + repeated_copies
            + chapter_exiles
            + chapter_life
            + linked_prices.len()
            + spell_entries
            + attack_links
            + temporary_links
        || land_entries != land_mana
        || land_mana != rules.count(|item| matches!(item, cm::ManaExtra::SameTypeIfLinkedName))
        || (land_entries > 0 && hideaway > 0)
        || copy_links + repeated_copies
            != rules.count(|item| matches!(item, cm::PlaySource::ImprintedCopies))
        || imprints != links + copy_links + returns
        || groups != graveyard_links
        || uses > 1 && emblem_links == 0
        || ((groups > 0 || repeated_copies > 0) && hideaway > 0)
    {
        p.push("an imprint requires a single entry trigger linked to its ability".into());
    }

    for a in c.abilities.iter().chain(&c.granted) {
        if let Some(m) = a.persistent_mana()
            && m.until_combat_end
            && !(m.spend.is_none()
                && matches!(a,
                AbilityDef::Triggered { when, body:Body::Effect(mode), intervening_if:None, once_each_turn:false }
                if mode.targets.is_empty() && mode.groups.is_empty()
                    && matches!(mode.effect, Effect::PersistentMana(_))
                    && matches!((when, &m.add),
                        (Trigger::Attacks(card_model::ObjFilter::This),
                            Effect::AddMana {who:PlayerRef::You, mana:card_model::ManaType::Red, ..})
                        | (Trigger::PlayerAttacks { .. },
                            Effect::AddMana {who:PlayerRef::You, amount:Amount::Fixed(1..), ..})
                    )))
        {
            p.push("combat mana requires an independent attack trigger".into());
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::PersistentMana(..)))
        != c.abilities
            .iter()
            .chain(&c.granted)
            .filter(|a| a.persistent_mana().is_some())
            .count()
    {
        p.push("persistent mana requires one complete stack instruction".into());
    }
    if rules.count(|item| {
        matches!(
            item,
            cm::Effect::CopySpell {
                uncopyable: true,
                ..
            }
        )
    }) != c
        .abilities
        .iter()
        .chain(&c.granted)
        .filter(|a| a.uncopyable_activation())
        .count()
    {
        p.push("a copy prohibition must apply to a complete activation".into());
    }
    if rules.count(|item|matches!(item,cm::Cost { choice_x:Some(_),.. }))
        != c.abilities
            .iter()
            .chain(&c.granted)
            .filter(|a| matches!(a,AbilityDef::Activated{cost,..}|AbilityDef::Mana{cost,..}|AbilityDef::AdditionalCost(cost) if cost.choice_x.is_some()))
            .count()
    {
        p.push("choosing X objects requires an activation or additional spell cost".into());
    }
    // CR 400.7j. The paid object's identity must come from this
    // activation itself, never from an unrelated exile payment.
    let hand_exiles = c.abilities.iter().filter(|a| matches!(a,
        AbilityDef::Activated {cost: Cost{mana: Some(price),..},
        body: card_model::Body::Effect(card_model::Mode{effect:Effect::UntilCastLandMana{grant,permission},..}),..}
        if !price.has_x() && !price.symbols.is_empty()
            && **a == card_model::exile_hand_land_mana(price.clone(),*grant,*permission)
            && c.granted.get(usize::from(*grant)) == Some(&card_model::land_mana_pair())
            && c.granted.get(usize::from(*permission)) == Some(&card_model::exiled_owner_cast())))
        .count();
    if rules.count(|item| matches!(item, cm::Effect::UntilCastLandMana { .. })) != hand_exiles {
        p.push(
            "a land mana grant ending on cast needs the hand activation and its two grants".into(),
        );
    }
    // CR 607.2e. One pair per face. A granted ability, a nested
    // effect or a different entry event cannot supply the link.
    let notes = rules.count(|v| matches!(v, cm::ReplaceWith::NoteLife));
    let draws = rules.count(|v| matches!(v, cm::Effect::DrawIfMaintainedLife));
    if notes + draws > 0
        && (notes != 1
            || draws != 1
            || !c.abilities.contains(&AbilityDef::noted_life_upkeep())
            || !c.abilities.contains(&AbilityDef::Replacement {
                replaces: cm::Replaces::ThisEnters,
                with: cm::ReplaceWith::NoteLife,
            }))
    {
        p.push("noting life requires one linked entry and upkeep ability".into());
    }
    // D-2184. A payment-specific suspend instruction must refer
    // to exactly one nonland card exiled by this activation.
    let suspended_payments=c.abilities.iter().filter(|a|matches!(a,AbilityDef::Activated{
        from:ActivationZone::Battlefield,cost,body:card_model::Body::Effect(card_model::Mode{
            effect:Effect::ExileWithSuspend{what:card_model::ObjRef::Noted,counter:false,time:1..},targets,groups
        }),..
    } if targets.is_empty() && groups.is_empty() && cost.mana.as_ref().is_some_and(|mana|!mana.has_x())
        && *cost == Cost{mana:cost.mana.clone(),exile_from_hand:Some(card_model::CostChoice{
            count:1,what:vec![card_model::Selector{not_types:vec![CardType::Land],..Default::default()}]
        }),..Cost::default()})).count();
    if rules.count(|item| {
        matches!(
            item,
            cm::Effect::ExileWithSuspend {
                what: cm::ObjRef::Noted,
                ..
            }
        )
    }) != suspended_payments
    {
        p.push("suspending an exile payment needs one nonland card from hand".into());
    }
    let mut temporary_casts = Vec::new();
    for effect in rules.all::<Effect>() {
        let (index, grant) = match effect {
            Effect::GrantCreatureGraveyardCasts(index) => {
                (index, card_model::graveyard_cast_grant())
            }
            Effect::GrantGraveyardPlays { ability, .. } => {
                (ability, card_model::graveyard_play_grant())
            }
            _ => continue,
        };
        let i = usize::from(*index);
        if c.granted.get(i) == Some(&grant) {
            temporary_casts.push(i);
        } else {
            p.push("a temporary graveyard grant needs this card's casting permission".into());
        }
    }
    let mut temporary_flashback = Vec::new();
    for effect in rules.all::<Effect>() {
        let Effect::GrantFlashback { ability, .. } = effect else {
            continue;
        };
        let i = usize::from(*ability);
        if matches!(c.granted.get(i),Some(AbilityDef::AlternativeCost(a))
            if matches!(a.kind,card_model::AltKind::Flashback)&&a.cost==Cost::default()&&a.only_if.is_none()&&a.own_mana)
        {
            temporary_flashback.push(i);
        } else {
            p.push("a temporary grant needs a flashback ability using the card's mana cost".into());
        }
    }
    for effect in rules.all::<Effect>() {
        let Effect::Suspect { cant_block, .. } = effect else {
            continue;
        };
        if !matches!(
            c.granted.get(usize::from(*cant_block)),
            Some(AbilityDef::CombatRule {
                affected: card_model::Affected::This,
                rule: card_model::CombatRule::CantBlock
            })
        ) {
            p.push("suspect needs the granted blocking restriction".into());
        }
    }
    for part in rules.all::<card_model::ContinuousEffect>() {
        let card_model::ContinuousEffect::GrantAbilities(indices) = part else {
            continue;
        };
        if indices.is_empty() {
            p.push("an effect that gives no ability".into());
        }
        for &index in indices {
            if usize::from(index) >= c.granted.len() {
                p.push(format!("no granted ability {index}"));
            }
        }
    }
    // CR 607.2d: "the chosen type / color" needs an ability of the card that chooses it.
    if rules.has(|item| {
        matches!(
            item,
            cm::Effect::NextFlash {
                spell_type: None,
                ..
            }
        )
    }) {
        let linked = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::Choose(card_model::ChoiceOf::CreatureType)
                    }
                )
            })
            .count();
        let own = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Activated {
                        from: ActivationZone::Battlefield,
                        body: Body::Effect(Mode {
                            effect: Effect::NextFlash { spell_type: None },
                            ..
                        }),
                        ..
                    }
                )
            })
            .count();
        if linked != 1
            || rules.count(|item| {
                matches!(
                    item,
                    cm::Effect::NextFlash {
                        spell_type: None,
                        ..
                    }
                )
            }) != own
        {
            p.push("casting the next spell of the chosen type needs a linked entry choice and battlefield activation".into());
        }
    }
    // D-2504. Keep both halves of the printed link on this permanent.
    let chosen_value = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::PlayerRule {
                rule: card_model::PlayerRule::ForbidChosenNoncreatureValue,
                ..
            }
        )
    };
    let any_number = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::Choose(card_model::ChoiceOf::Number {
                    min: 0,
                    max: u32::MAX
                })
            }
        )
    };
    if (c.abilities.iter().any(chosen_value)
        || c.abilities.iter().any(any_number)
        || c.granted.iter().any(chosen_value)
        || c.granted.iter().any(any_number))
        && (c.abilities.iter().filter(|a| chosen_value(a)).count() != 1
            || c.abilities.iter().filter(|a| any_number(a)).count() != 1
            || rules.count(|item| matches!(item, cm::ChoiceOf::Number { .. })) != 1
            || c.granted.iter().any(chosen_value)
            || c.granted.iter().any(any_number))
    {
        p.push(
            "a chosen noncreature spell value requires one linked public number on entry".into(),
        );
    }
    if rules.has(|item| matches!(item, cm::Trigger::OpponentCastChosenNumber { .. }))
        && rules.count(|item| matches!(item, cm::ChoiceOf::Number { .. })) != 1
    {
        p.push("a spell comparison needs exactly one chosen number".into());
    }
    // D-1788, D-2140. CR 607.2d. The printed choice can supply a
    // restriction and a cost increase. Reject unrelated choices or grants.
    let named_tax = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::SpellTax {
                spells: card_model::TaxSpells::ChosenName,
                ..
            }
        )
    };
    if rules.has(|item| matches!(item, cm::ChoiceOf::CardName { .. }))
        || rules.has(|item| matches!(item, cm::PlayerRule::ChosenNameBan { .. }))
        || c.abilities.iter().chain(&c.granted).any(named_tax)
    {
        let choices = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::Choose(card_model::ChoiceOf::CardName { .. })
                    }
                )
            })
            .count();
        let links = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::PlayerRule {
                        who: Who::Any,
                        only_if: None,
                        rule: card_model::PlayerRule::ChosenNameBan { name: None, .. }
                    }
                )
            })
            .count();
        let taxes = c.abilities.iter().filter(|a| named_tax(a)).count();
        if choices != 1
            || links > 1
            || taxes > 1
            || links + taxes == 0
            || rules.count(|item| matches!(item, cm::ChoiceOf::CardName { .. })) != 1
            || rules.count(|item| matches!(item, cm::PlayerRule::ChosenNameBan { .. })) != links
            || c.granted.iter().any(named_tax)
        {
            p.push("an entry card name needs a printed linked restriction or tax".into());
        }
    }
    // D-1396. The pair is one entry choice. The other seat
    // is defined once per recipient in that same linked ability.
    if rules.has(|item| matches!(item, cm::ChoiceOf::TwoPlayers))
        || rules.has(|item| matches!(item, cm::DamageTo::OneOfChosenPlayers))
        || rules.has(|item| matches!(item, cm::PlayerRef::OtherChosenPlayer))
    {
        let picks = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::Choose(card_model::ChoiceOf::TwoPlayers)
                    }
                )
            })
            .count();
        let links = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::Damage {
                            to: card_model::DamageTo::OneOfChosenPlayers,
                            per: card_model::DamagePer::Recipient,
                            ..
                        },
                        body: Body::Effect(Mode {
                            effect: Effect::LoseLife {
                                who: PlayerRef::OtherChosenPlayer,
                                amount: Amount::TriggeringAmount
                            },
                            ..
                        }),
                        ..
                    }
                )
            })
            .count();
        if picks != 1
            || links != 1
            || rules.count(|item| matches!(item, cm::ChoiceOf::TwoPlayers)) != 1
            || rules.count(|item| matches!(item, cm::DamageTo::OneOfChosenPlayers)) != 1
            || rules.count(|item| matches!(item, cm::PlayerRef::OtherChosenPlayer)) != 1
            || rules.has(|item| matches!(item, cm::ChoiceOf::Player))
        {
            p.push("paired damage requires a single linked two-player entry choice".into());
        }
    }
    if rules.has(|item| matches!(item, cm::PlayerRef::ChosenAtEntry))
        || rules.has(|item| matches!(item, cm::ChoiceOf::Player))
        || rules.has(|item| matches!(item, cm::Amount::ChosenGraveyardSize))
        || rules.has(|item| matches!(item, cm::Trigger::ChosenPlayerCasts))
        || rules.has(|item| matches!(item, cm::DamageTo::ChosenPlayerOrPermanents))
    {
        let mut choices = 0;
        let mut uses = 0;
        let mut stats = 0;
        let mut casts = 0;
        let mut damage = 0;
        for ability in &c.abilities {
            match ability {
                AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::Choose(card_model::ChoiceOf::Player),
                } => choices += 1,
                AbilityDef::Replacement {
                    replaces:
                        Replaces::Damage {
                            to: cm::DamageTo::ChosenPlayerOrPermanents,
                            by: None,
                            by_zone: None,
                            unblocked: false,
                            untapped: false,
                            combat: None,
                            your_turn: None,
                            delirium: false,
                        },
                    with: ReplaceWith::Scale(cm::Calc::Times(2)),
                } => damage += 1,
                AbilityDef::Triggered {
                    when: Trigger::ChosenPlayerCasts,
                    ..
                } => casts += 1,
                AbilityDef::Static {
                    affected: card_model::Affected::This,
                    effects,
                    only_if: None,
                } if matches!(effects.as_slice(),[card_model::ContinuousEffect::SetPTBy{power:Some(p),toughness:Some(t)}]
                        if **p==Amount::ChosenGraveyardSize && **t==Amount::ChosenGraveyardSize) =>
                {
                    stats += 2
                }
                AbilityDef::Triggered {
                    when: Trigger::Damage { .. },
                    body,
                    ..
                }
                | AbilityDef::Activated {
                    from: ActivationZone::Battlefield,
                    body,
                    ..
                } if matches!(
                    body,
                    Body::Effect(Mode {
                        effect: Effect::DealDamage {
                            to: TargetRef::Players(PlayerRef::ChosenAtEntry),
                            ..
                        },
                        ..
                    })
                ) =>
                {
                    uses += 1
                }
                _ => {}
            }
        }
        if choices != 1
            || rules.count(|item| matches!(item, cm::ChoiceOf::Player)) != 1
            || rules.count(|item| matches!(item, cm::PlayerRef::ChosenAtEntry)) != uses
            || rules.count(|item| matches!(item, cm::Amount::ChosenGraveyardSize)) != stats
            || rules.count(|item| matches!(item, cm::Trigger::ChosenPlayerCasts)) != casts
            || rules.count(|item| matches!(item, cm::DamageTo::ChosenPlayerOrPermanents)) != damage
        {
            p.push("a chosen player reference requires one linked entry choice".into());
        }
    }
    let card_type = rules.has(|item| matches!(item, cm::ChoiceOf::CardType(..)));
    if rules.has(|item| matches!(item, cm::Keyword::Protection(cm::Quality::ChosenCardType)))
        && c.abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: card_model::Replaces::ThisEnters,
                        with: card_model::ReplaceWith::Choose(card_model::ChoiceOf::CardType(_))
                    }
                )
            })
            .count()
            != 1
    {
        p.push("protection from the chosen type needs one linked entry card type choice".into());
    }
    let listed_choice = rules.has(|item| matches!(item, cm::ReplaceWith::ChooseCreatureType(..)));
    let special_type_choice = rules
        .has(|item| matches!(item, cm::ReplaceWith::ChooseTypeWithCounters { .. }))
        || listed_choice;
    if listed_choice
        && (rules.has(|item| matches!(item, cm::ChoiceOf::CreatureType))
            || rules.has(|item| matches!(item, cm::ReplaceWith::ChooseTypeWithCounters { .. }))
            || rules.count(|item| matches!(item, cm::ReplaceWith::ChooseCreatureType(..))) != 1)
    {
        p.push("ambiguous creature type entry choices".into());
    }
    let land_choice = rules.has(|item| matches!(item, cm::ChoiceOf::BasicLand))
        || rules.has(|item| matches!(item, cm::ReplaceWith::ChooseLandThenPayLife(..)));
    if land_choice
        && (card_type
            || special_type_choice
            || rules.has(|item| matches!(item, cm::ChoiceOf::CreatureType)))
    {
        p.push("ambiguous type choice for a basic land type".into());
    }
    // CR 607.2d. A color chosen by some other spell or trigger
    // cannot supply this source's color-changing effect.
    let add_color = rules.count(|e| matches!(e, cm::ContinuousEffect::AddChosenColor));
    let set_color = rules.count(|e| matches!(e, cm::ContinuousEffect::SetChosenColor));
    if add_color != 0 || set_color != 0 {
        let linked = c
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::Choose(cm::ChoiceOf::Color)
                    }
                )
            })
            .count();
        let global=c.abilities.iter().any(|a|matches!(a,AbilityDef::Static{
            affected:cm::Affected::InZones{cards,zones},effects,only_if:None
        }if *cards==cm::Selector::default() && cm::AffectZone::all(zones) && effects.as_slice()==[cm::ContinuousEffect::AddChosenColor]));
        if add_color != 0 && (add_color != 1 || linked != 1 || !global) {
            p.push("adding a chosen color needs one as-entry color choice and an all-zone static ability".into());
        }
        if set_color != 0 {
            let local = c.abilities.iter().any(|a| {
                matches!(a,AbilityDef::Static{
                affected:cm::Affected::This | cm::Affected::Enchanted | cm::Affected::All(_),
                effects,only_if:None
            } if effects.as_slice()==[cm::ContinuousEffect::SetChosenColor])
            });
            if set_color != 1
                || add_color != 0
                || linked != 1
                || !local
                || rules.count(|v| matches!(v, cm::ChoiceOf::Color)) != 1
            {
                p.push("setting a chosen color needs one as-entry choice and a battlefield static ability".into());
            }
        }
    }
    if rules.has(|item| matches!(item, cm::ContinuousEffect::SetChosenLandType)) && !land_choice {
        p.push("no basic land type chosen for the land type change".into());
    }
    if card_type
        && (rules.has(|item| matches!(item, cm::ChoiceOf::CreatureType)) || special_type_choice)
    {
        p.push("ambiguous reference to a card type and a creature type".into());
    }
    for (refers, selected, choice) in [
        (
            !special_type_choice
                && ((!card_type
                    && (rules.has(|item| {
                        matches!(
                            item,
                            cm::Selector {
                                chosen: Some(cm::OfChosen::Type),
                                ..
                            }
                        )
                    }) || rules.has(|item| {
                        matches!(
                            item,
                            cm::Selector {
                                chosen: Some(cm::OfChosen::NotType),
                                ..
                            }
                        )
                    })))
                    || (!land_choice
                        && rules.has(|item| matches!(item, cm::ContinuousEffect::AddChosenType)))),
            rules.has(|choice| matches!(choice, cm::ChoiceOf::CreatureType)),
            "Choose(CreatureType)",
        ),
        (
            rules.has(|item| {
                matches!(
                    item,
                    cm::Selector {
                        chosen: Some(cm::OfChosen::Color),
                        ..
                    }
                )
            }),
            rules.has(|choice| matches!(choice, cm::ChoiceOf::Color)),
            "Choose(Color)",
        ),
    ] {
        if refers && !selected {
            p.push(format!("refers to a choice no ability makes ({choice})"));
        }
    }
    // CR 702.95a, 707.9b. Only a token copy of the source can
    // remove this keyword. Each exception must belong to one copy.
    let removals = rules.count(|item| matches!(item, cm::CopyExcept::RemoveSoulbond));
    if removals != 0
        && removals
            != rules.count(|item| {
                matches!(item, cm::Effect::CopyPermanent {
                    what: cm::CopyWhat::Obj(cm::ObjRef::This), except, ..
                } if except.contains(&cm::CopyExcept::RemoveSoulbond))
            })
    {
        p.push("removing soulbond requires a token copy of the source".into());
    }
    // "Except it has '…'" (CR 707.9a): abilities of the `granted` list.
    let mut copy_abilities = Vec::new();
    for change in rules.all::<card_model::CopyExcept>() {
        let card_model::CopyExcept::HasAbilities(list) = change else {
            continue;
        };
        if list.is_empty() {
            p.push("a copy exception that gives no ability".into());
        }
        for &index in list {
            let i = usize::from(index);
            if i < c.granted.len() {
                copy_abilities.push(i);
            } else {
                p.push(format!("no granted ability {index}"));
            }
        }
    }
    // CR 707.9a. IfNew adds the complete keyword definition as a
    // copy exception. Only that instance can give an entry replacement.
    let mut vanishing_entries = Vec::new();
    for a in &c.abilities {
        if let AbilityDef::Replacement {
            with:
                card_model::ReplaceWith::EntersAsCopy {
                    of,
                    except,
                    counters,
                    ..
                },
            ..
        } = a
        {
            if matches!(counters, Some(card_model::CopyCounters::PlusOne(0))) {
                p.push("additional copy counters must be positive".into());
            }
            if let Some(card_model::CopyCounters::IfCreatureWithChangeling(n)) = counters
                && (*n == 0
                    || except.as_slice()
                        != [
                            card_model::CopyExcept::Legendary,
                            card_model::CopyExcept::Snow,
                        ])
            {
                p.push(
                    "conditional changeling needs a legendary snow copy and a positive count"
                        .into(),
                );
            }
            if of.resolving_mana_value().is_some()
                && (!matches!(
                    of.mana_value_at_most.as_deref(),
                    Some(card_model::Amount::CastTotalManaSpent)
                ) || of.mana_value_min.is_some()
                    || of.mana_value_max.is_some()
                    || of.mana_value_test.is_some()
                    || !of.one_of.is_empty())
            {
                p.push("an entry copy may compare only with the mana spent to cast it".into());
            }
            for part in except {
                if let card_model::CopyExcept::VanishingIfNew { n, indices } = part {
                    if *n > 0
                        && indices
                            .iter()
                            .zip(card_model::vanishing(Some(*n)))
                            .all(|(&i, expected)| c.granted.get(i as usize) == Some(&expected))
                    {
                        vanishing_entries.push(indices[0] as usize);
                    } else {
                        p.push("invalid vanishing copy exception".into());
                    }
                }
            }
        }
    }
    // CR 615.1a. Only the prevention effect can use this remembered spell.
    for index in rules
        .all::<card_model::Mode>()
        .filter_map(card_model::Mode::spell_damage_prevention)
    {
        if c.granted.get(usize::from(index)) != Some(&AbilityDef::prevent_remembered_damage()) {
            p.push("a targeted spell needs its own damage prevention rule".into());
        }
    }
    // The abilities lasting effects carry ("target creature can't be blocked this turn").
    let mut lasting: Vec<usize> = Vec::new();
    // CR 611.2a, 614.5. Only this upkeep grants the single-use
    // replacement. It in turn grants one play permission.
    let mut next_draws = 0;
    let mut exile_draws = 0;
    for a in &c.abilities {
        // D-2307. A printed replacement grants a separate permission
        // for each draw and has no upkeep listener to consume.
        if let AbilityDef::Replacement {
            replaces: Replaces::Draw(card_model::DrawCondition::Each),
            with:
                ReplaceWith::DrawInstead(card_model::DrawAction::ExileForTurn {
                    permission,
                    count: 1..,
                }),
        } = a
            && c.granted.get(usize::from(*permission)) == Some(&card_model::play_exiled_cards())
        {
            lasting.push(usize::from(*permission));
            exile_draws += 1;
        }
        if let AbilityDef::Triggered {
            when:
                Trigger::BeginningOf {
                    step: card_model::TriggerStep::Upkeep,
                    whose: card_model::Who::Opponent,
                },
            body:
                Body::Effect(Mode {
                    effect: Effect::ReplaceNextDraw { rule },
                    targets,
                    groups,
                }),
            intervening_if: None,
            once_each_turn: false,
        } = a
            && targets.is_empty()
            && groups.is_empty()
            && let Some(AbilityDef::Replacement {
                replaces: Replaces::Draw(card_model::DrawCondition::NextOfRemembered),
                with: ReplaceWith::DrawInstead(card_model::DrawAction::ExileForPlay(permission)),
            }) = c.granted.get(usize::from(*rule))
            && c.granted.get(usize::from(*permission)) == Some(&card_model::play_exiled_cards())
        {
            lasting.extend([usize::from(*rule), usize::from(*permission)]);
            next_draws += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::DrawAction::ExileForTurn { .. })) != exile_draws {
        p.push(
            "a draw replaced by exile needs a positive count and a matching play permission".into(),
        );
    }
    if rules.count(|item| matches!(item, cm::Effect::ReplaceNextDraw { .. })) != next_draws
        || rules.count(|item| matches!(item, cm::DrawAction::ExileForPlay(..))) != next_draws
    {
        p.push(
            "a next draw replacement needs an opponent's upkeep and a matching exile permission"
                .into(),
        );
    }
    // D-2728. One permission for all actual exiles, using ordinary
    // costs, land play rules and timing. Check the whole spell here.
    let ordered = rules.count(|e| matches!(e, Effect::ExileTopForTargetDamage));
    if ordered != 0 {
        let paired = c.granted.iter().enumerate().any(|(i, grant)| {
            let (Ok(i), Some(Body::Effect(mode))) = (u16::try_from(i), c.spell_ability()) else {
                return false;
            };
            *grant == cm::play_exiled_cards() && *mode == Mode::exile_top_for_target_damage(i)
        });
        if ordered != 1 || !paired {
            p.push(
                "ordered damage needs its legal target group and linked exile permission".into(),
            );
        }
    }
    // D-956. Only a single-use permission paired with the set of
    // exiled objects can be spent. Other lasting effects may carry
    // several unrelated grants and may not remember any cards.
    let exile_choices: Vec<_> = c
        .abilities
        .iter()
        .filter_map(|a| {
            let mode = match a {
                AbilityDef::Activated {
                    body: Body::Effect(mode),
                    ..
                }
                | AbilityDef::Triggered {
                    body: Body::Effect(mode),
                    ..
                } => mode,
                _ => return None,
            };
            let Effect::Seq(steps) = &mode.effect else {
                return None;
            };
            let [
                Effect::Note(exiled),
                Effect::Lasting {
                    abilities,
                    about: Some(card_model::ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ] = steps.as_slice()
            else {
                return None;
            };
            let [index] = abilities.as_slice() else {
                return None;
            };
            matches!(
                **exiled,
                Effect::ExileTop {
                    count: card_model::Amount::Fixed(1..),
                    ..
                }
            )
            .then_some(usize::from(*index))
        })
        .collect();
    // D-957. Require a separate matching price for every spell type.
    let mut by_type = Vec::new();
    for a in &c.abilities {
        let AbilityDef::Spell(Body::Effect(Mode {
            effect: Effect::Seq(steps),
            ..
        })) = a
        else {
            continue;
        };
        let [
            _,
            Effect::PutOneExiledLand,
            Effect::Lasting { abilities, .. },
        ] = steps.as_slice()
        else {
            continue;
        };
        if abilities.len()==CardType::SPELL_TYPES.len()&&abilities.iter().zip(CardType::SPELL_TYPES).all(|(&id,ty)|matches!(c.granted.get(usize::from(id)),Some(AbilityDef::AlternativeCost(card_model::AltCost{
            kind:card_model::AltKind::ExileChoice(card_model::ExileChoice::SpellType(kind)),..
        })) if *kind==ty)){
            by_type.extend(abilities.iter().copied().map(usize::from));
        }
    }
    if by_type.len()
        != rules.count(|item| matches!(item, cm::Effect::PutOneExiledLand))
            * CardType::SPELL_TYPES.len()
    {
        p.push("expected one separate grant for each nonland spell type".into());
    }
    // D-966. Only a newly exiled card can receive this permission.
    let mut owner_casts = 0;
    for a in &c.abilities {
        if let AbilityDef::Triggered {
            body: Body::Effect(mode),
            ..
        } = a
            && matches!(
                mode.targets.as_slice(),
                [TargetFilter::Creature] | [TargetFilter::Permanent(_)]
            )
            && let Effect::Seq(steps) = &mode.effect
            && let [Effect::Note(exile), Effect::OwnerCastNoted { rule }] = steps.as_slice()
            && matches!(
                **exile,
                Effect::Exile {
                    what: ObjRef::Target(0)
                }
            )
            && c.granted.get(usize::from(*rule)) == Some(&card_model::exiled_owner_cast())
        {
            lasting.push(usize::from(*rule));
            owner_casts += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::OwnerCastNoted { .. })) != owner_casts {
        p.push("the owner's casting permission requires a single permanent target exiled by the trigger".into());
    }
    // D-870. A public creature target supplies the owner's name
    // restriction. A granted rule alone has no name to check against.
    let mut named = 0;
    for a in &c.abilities {
        if let AbilityDef::Triggered {
            body: Body::Effect(mode),
            ..
        } = a
            && mode.groups.is_empty()
            && matches!(
                mode.targets.as_slice(),
                [TargetFilter::Creature] | [TargetFilter::Permanent(_)]
            )
            && let Effect::Seq(steps) = &mode.effect
            && let [
                Effect::ReturnToHand {
                    what: card_model::ObjRef::Target(0),
                },
                Effect::RestrictReturnedName { rule },
            ] = steps.as_slice()
            && c.granted.get(usize::from(*rule)) == Some(&card_model::returned_name_ban())
        {
            lasting.push(usize::from(*rule));
            named += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::RestrictReturnedName { .. })) != named
        || rules.count(|item| matches!(item, cm::PlayerRule::CantCastNamed(..))) != named
    {
        p.push("a name restriction needs a paired return and a single target".into());
    }
    let mut evasions = 0;
    for a in &c.abilities {
        if let AbilityDef::Activated {
            body:
                Body::Effect(Mode {
                    effect: Effect::ChooseColorEvasion { restrictions, .. },
                    ..
                }),
            ..
        } = a
        {
            for (&index, color) in restrictions.iter().zip(card_model::Color::ALL) {
                let i = usize::from(index);
                if c.granted.get(i) != Some(&card_model::color_evasion(color)) {
                    p.push("evasion needs a matching restriction for each color".into());
                }
                lasting.push(i);
            }
            evasions += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::ChooseColorEvasion { .. })) != evasions {
        p.push("choosing a color for evasion needs an independent activation".into());
    }
    // D-1817. No declared targets. One damage redirection
    // replacement refers to the object chosen as the spell resolves.
    if rules.has(|item| matches!(item, cm::Effect::ChooseDamageRedirect { .. })) {
        let mut paired = 0;
        for ability in &c.abilities {
            if let AbilityDef::Spell(Body::Effect(Mode {
                effect: Effect::ChooseDamageRedirect { rule, .. },
                targets,
                groups,
            })) = ability
                && targets.is_empty()
                && groups.is_empty()
                && let Some(AbilityDef::Replacement {
                    replaces:
                        Replaces::Damage {
                            by: None,
                            by_zone: None,
                            unblocked: false,
                            untapped: false,
                            delirium: false,
                            your_turn: None,
                            combat: None,
                            to:
                                card_model::DamageTo::Either {
                                    player: card_model::Who::You,
                                    permanent: card_model::ObjFilter::Matching(card),
                                },
                        },
                    with: ReplaceWith::Redirect(card_model::DamageRedirect::Remembered),
                }) = c.granted.get(*rule as usize)
                && *card
                    == (card_model::Selector {
                        controller: card_model::Who::You,
                        ..card_model::Selector::default()
                    })
            {
                lasting.push(*rule as usize);
                paired += 1;
            }
        }
        if rules.count(|item| matches!(item, cm::Effect::ChooseDamageRedirect { .. })) != paired {
            p.push("choosing a redirection recipient requires one replacement of damage to you and your permanents".into());
        }
    }
    // D-857. A recipient-dependent replacement must be paired
    // with exactly one player supplied by the damage event.
    if rules.has(|item| matches!(item, cm::Effect::ScaleDamageToRecipient { .. }))
        || rules.has(|item| matches!(item, cm::DamageTo::RememberedPlayerOrPermanents))
    {
        let mut paired = 0;
        for ability in &c.abilities {
            if let AbilityDef::Triggered {
                when:
                    Trigger::Damage {
                        to: card_model::DamageTo::Player(_),
                        ..
                    },
                body:
                    Body::Effect(Mode {
                        effect: Effect::ScaleDamageToRecipient { rule },
                        targets,
                        groups,
                    }),
                ..
            } = ability
                && targets.is_empty()
                && groups.is_empty()
                && matches!(
                    c.granted.get(*rule as usize),
                    Some(AbilityDef::Replacement {
                        replaces: Replaces::Damage {
                            to: card_model::DamageTo::RememberedPlayerOrPermanents,
                            ..
                        },
                        with: ReplaceWith::Scale(_),
                    })
                )
            {
                lasting.push(*rule as usize);
                paired += 1;
            }
        }
        if rules.count(|item| matches!(item, cm::Effect::ScaleDamageToRecipient { .. })) != paired
            || rules.count(|item| matches!(item, cm::DamageTo::RememberedPlayerOrPermanents))
                != paired
        {
            p.push(
                "a remembered damage recipient needs one paired damage trigger and replacement"
                    .into(),
            );
        }
    }
    if rules.has(|item| matches!(item, cm::Effect::ForbidDamagedLifeGain { .. })) {
        let mut paired = 0;
        for ability in &c.abilities {
            if let AbilityDef::Triggered {
                when:
                    Trigger::Damage {
                        to: card_model::DamageTo::Permanent(card_model::ObjFilter::This),
                        by: None,
                        combat: None,
                        per: card_model::DamagePer::Recipient,
                    },
                body:
                    Body::Effect(Mode {
                        targets,
                        groups,
                        effect: Effect::Seq(steps),
                    }),
                ..
            } = ability
                && targets == &[TargetFilter::AnyExceptSource]
                && groups.is_empty()
                && let [Effect::Note(hit), Effect::ForbidDamagedLifeGain { rule }] =
                    steps.as_slice()
                && matches!(
                    hit.as_ref(),
                    Effect::DealDamage {
                        to: TargetRef::Target(0),
                        by: card_model::DamageBy::This,
                        amount: Amount::TriggeringAmount
                    }
                )
                && c.granted.get(*rule as usize) == Some(&card_model::life_gain_ban())
            {
                lasting.push(*rule as usize);
                paired += 1;
            }
        }
        if rules.count(|item| matches!(item, cm::Effect::ForbidDamagedLifeGain { .. })) != paired {
            p.push("a permanent life-gain ban needs its own noted hit and player rule".into());
        }
    }
    for ability in &c.abilities {
        if let AbilityDef::Activated {
            body:
                Body::Effect(Mode {
                    effect: Effect::RestrictDamagedPlayer { rule },
                    ..
                }),
            ..
        } = ability
        {
            lasting.push(usize::from(*rule));
        }
    }
    for ability in &c.abilities {
        if let AbilityDef::Spell(Body::Effect(Mode {
            effect: Effect::BorrowOpponentCreatures { attack, sacrifice },
            ..
        })) = ability
        {
            lasting.extend([usize::from(*attack), usize::from(*sacrifice)]);
        }
    }
    for ability in &c.abilities {
        if let AbilityDef::Activated {
            body:
                Body::Effect(Mode {
                    effect: Effect::RestrictHighestLifeBlocks { rule },
                    ..
                }),
            ..
        } = ability
        {
            lasting.push(usize::from(*rule));
        }
    }
    for ability in c.abilities.iter().chain(&c.granted) {
        if let AbilityDef::Triggered {
            body:
                Body::Effect(Mode {
                    effect:
                        Effect::EachMayChoose(
                            card_model::PermanentChoice::CountersWithProtection { rule, .. }
                            | card_model::PermanentChoice::CountersWithAttackRestriction {
                                rule, ..
                            },
                        )
                        | Effect::AttackRolls { rule, .. }
                        | Effect::EachMayDrawWithRestriction { rule },
                    ..
                }),
            ..
        } = ability
        {
            lasting.push(usize::from(*rule));
        }
    }
    // CR 701.18b. The spell and land events form one play test.
    let plays = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
                AbilityDef::Triggered { when, .. } if when.played_card_type_count().is_some()
            )
        })
        .count();
    if rules.count(|item| {
        matches!(
            item,
            cm::Selector {
                min_card_types: Some(_),
                ..
            }
        )
    }) != 2 * plays
    {
        p.push("a card-type count requires matching spell and land play events".into());
    }
    // CR 701.15b. Keep the effect scoped to the exact resulting group.
    let mut goaded_creations = 0;
    for a in &c.abilities {
        if let AbilityDef::Triggered {
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::CreateGoadedTokens { goad, .. },
                }),
            intervening_if: None,
            once_each_turn: false,
            ..
        } = a
        {
            let i = usize::from(*goad);
            if !targets.is_empty()
                || !groups.is_empty()
                || !matches!(
                    c.granted.get(i),
                    Some(AbilityDef::CombatRule {
                        affected: cm::Affected::Remembered,
                        rule: cm::CombatRule::Goad
                    })
                )
            {
                p.push("created tokens need a lasting goad rule for the group".into());
            }
            lasting.push(i);
            goaded_creations += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::CreateGoadedTokens { .. })) != goaded_creations
    {
        p.push("creating permanently goaded tokens requires a direct trigger".into());
    }
    // CR 603.4. Without the nontoken gate the created copies
    // would trigger the same instructions recursively.
    let mut opponent_copies = 0;
    for a in &c.abilities {
        if let AbilityDef::Triggered {
            when: Trigger::Enters(card_model::ObjFilter::ThisMatching(filter)),
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::OpponentsCreateCopies { goad },
                }),
            intervening_if: None,
            once_each_turn: false,
        } = a
        {
            let i = usize::from(*goad);
            if !targets.is_empty()
                || !groups.is_empty()
                || filter.token != Some(false)
                || !matches!(
                    c.granted.get(i),
                    Some(AbilityDef::CombatRule {
                        affected: card_model::Affected::Remembered,
                        rule: card_model::CombatRule::Goad
                    })
                )
            {
                p.push("opponent copies need a nontoken source and a lasting goad rule".into());
            }
            lasting.push(i);
            opponent_copies += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::OpponentsCreateCopies { .. }))
        != opponent_copies
    {
        p.push("opponent copies require a nontoken self-entry trigger".into());
    }
    // CR 701.6, 602.5. A successful counter supplies one exact
    // permanent to the matching activation rule.
    let mut counter_bans = 0;
    for a in &c.abilities {
        if let AbilityDef::Spell(Body::Effect(Mode {
            targets,
            groups,
            effect: Effect::CounterAndPreventActivations { rule },
        })) = a
        {
            let index = usize::from(*rule);
            if !groups.is_empty()
                || !matches!(
                    targets.as_slice(),
                    [TargetFilter::AbilityOnStack {
                        activated: true,
                        triggered: true,
                        yours: false,
                        from_cards: false
                    }]
                )
                || c.granted.get(index) != Some(&card_model::prevent_activations())
            {
                p.push(
                    "an activation ban requires one targeted ability and its permanent's rule"
                        .into(),
                );
            }
            lasting.push(index);
            counter_bans += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::CounterAndPreventActivations { .. }))
        != counter_bans
    {
        p.push("an activation ban after a counter needs a standalone spell".into());
    }
    if c.abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::PlayerRule {
                    rule: cm::PlayerRule::SourceActivationMana(_),
                    ..
                }
            )
        })
        .count()
        > 1
    {
        p.push("only one activation mana conversion per permanent is supported".into());
    }
    if rules.count(|item| matches!(item, cm::Effect::GainTargetActivations))
        != c.abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Activated {
                        body: Body::Effect(Mode {
                            effect: Effect::GainTargetActivations,
                            ..
                        }),
                        ..
                    }
                )
            })
            .count()
    {
        p.push("a creature's activations can only be acquired by a permanent's own ability".into());
    }
    let mut goads = 0;
    for a in &c.abilities {
        if let AbilityDef::Spell(Body::Effect(mode)) = a
            && let Effect::Seq(steps) = &mode.effect
            && let [_, Effect::GoadWhileCounter { kind, rules }] = steps.as_slice()
            && *mode == Mode::return_with_goad(*kind, *rules)
        {
            for (&index, expected) in rules.iter().zip(cm::counter_goad_rules()) {
                let i = usize::from(index);
                if c.granted.get(i) != Some(&expected) {
                    p.push("a counter-dependent goad needs its remembered combat rules".into());
                }
                lasting.push(i);
            }
            goads += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::GoadWhileCounter { .. })) != goads {
        p.push("counter-dependent goad requires a standalone graveyard return".into());
    }
    let mut vows = 0;
    for a in &c.abilities {
        if let AbilityDef::Spell(Body::Effect(Mode {
            targets,
            groups,
            effect: Effect::KeepCreatureWithVow { restriction },
        })) = a
        {
            let i = usize::from(*restriction);
            if !targets.is_empty()
                || !groups.is_empty()
                || c.granted.get(i) != Some(&card_model::vow_restriction())
            {
                p.push("a vow needs an untargeted choice and its combat restriction".into());
            }
            lasting.push(i);
            vows += 1;
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::KeepCreatureWithVow { .. })) != vows {
        p.push("the vow restriction must belong to a standalone spell".into());
    }
    // D-1673. Bind a single exiled reference card to its own
    // batch. A group exiled from one library would be ambiguous.
    for (i, grant) in c.granted.iter().enumerate() {
        if matches!(grant, AbilityDef::AlternativeCost(card_model::AltCost {
            kind:card_model::AltKind::WithoutManaCost(card_model::FreeCast::ExileOwnedOrLesser),..
        })) && !c.abilities.iter().any(|a| matches!(a,
            AbilityDef::Triggered{body:Body::Effect(Mode {targets,groups,effect:Effect::Seq(sequence)}),..}
                if targets.is_empty() && groups.is_empty()
                    && matches!(sequence.as_slice(),[Effect::Note(first),Effect::Lasting {
                        abilities,about:Some(card_model::ObjRef::Noted),until_end_of_turn:true,
                        while_source:false,until_your_next_turn:false,until_your_turn_begins:false,
                        until_your_next_end_step:false
                    }] if abilities==&[i as u16] && matches!(first.as_ref(),
                        Effect::ExileTop{who:PlayerRef::Each,count:Amount::Fixed(1)}))
        )) {
            p.push("playing exiled cards of lesser mana value requires one card from each library and a turn duration".into());
        }
    }
    // D-1568, D-1616. A remembered permission must be carried
    // by its own resolution with one target or one mandatory choice.
    for (i, grant) in c.granted.iter().enumerate() {
        if matches!(grant,AbilityDef::PlayerRule{
            rule:card_model::PlayerRule::ZoneSpell(card_model::ZoneSpell::GraveyardTargetThisTurn{..}),..
        }) && !c.abilities.iter().any(|a| matches!(a,
            AbilityDef::Activated{body:card_model::Body::Effect(m),..}
                if m.groups.is_empty() && matches!(m.targets.as_slice(),
                    [card_model::TargetFilter::CardInGraveyard{whose:card_model::Who::You,cards}]
                        if *cards==(card_model::Selector{
                            types:vec![CardType::Instant,CardType::Sorcery],
                            ..Default::default()
                        }))
                    && matches!(&m.effect,Effect::Lasting{
                        abilities,about:Some(card_model::ObjRef::Target(0)),until_end_of_turn:true,
                        while_source:false,until_your_next_turn:false,until_your_turn_begins:false,
                        until_your_next_end_step:false
                    } if abilities==&[i as u16])
        ) || matches!(a,AbilityDef::Spell(Body::Effect(m)) if m.chosen_graveyard_spell()==Some(i as u16)))
        {p.push("a graveyard allowance needs a single instant or sorcery target or choice and a turn duration".into());}
    }
    let mut recasts = 0;
    let mut cast_limits = 0;
    for a in c.abilities.iter().chain(&c.granted) {
        if let Some((_, grant)) = a.permanent_allowance()
            && !matches!(
                c.granted.get(usize::from(grant)),
                Some(AbilityDef::Triggered {
                    when: card_model::Trigger::Dies(card_model::ObjFilter::This),
                    once_each_turn: false,
                    intervening_if: None,
                    ..
                })
            )
        {
            p.push("a shared permanent allowance needs the permanent's own death trigger".into());
        }
        if let Some(index) = a.zone_entry_replacement() {
            let i = usize::from(index);
            if c.granted.get(i)
                != Some(&AbilityDef::Replacement {
                    replaces: Replaces::RememberedEnters {
                        per_command_cast: false,
                    },
                    with: ReplaceWith::EntersWithCounters {
                        kind: card_model::CounterKind::FINALITY,
                        n: 1,
                    },
                })
            {
                p.push("a cast with finality needs its own counter replacement".into());
            }
            lasting.push(i);
        }
        if let Some(exile) = a.recast_exile() {
            // D-469, D-1206, D-1530 and D-1656 use immediate casts.
            match a {
                AbilityDef::Activated { .. }
                | AbilityDef::Triggered { .. }
                | AbilityDef::Spell(Body::Effect(Mode {
                    effect: Effect::PlayNow { .. },
                    ..
                })) => recasts += 1,
                AbilityDef::Spell(Body::Effect(Mode {
                    effect: Effect::Seq(parts),
                    ..
                })) if matches!(
                    parts.last(),
                    Some(Effect::PlayNow {
                        from: card_model::PlaySource::TargetGraveyardSpell { .. },
                        ..
                    })
                ) =>
                {
                    recasts += 1
                }
                AbilityDef::Spell(_) => cast_limits += 1,
                _ => {}
            }
            let i = usize::from(exile);
            let replaces = if matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..} if mode.paid_graveyard_cast()==Some(exile))
            {
                Replaces::RememberedInstantOrSorceryToGraveyard
            } else {
                Replaces::RememberedSpellToGraveyard
            };
            if c.granted.get(i)
                != Some(&AbilityDef::Replacement {
                    replaces,
                    with: ReplaceWith::Exile,
                })
            {
                p.push("recast needs its own exile replacement".into());
            }
            lasting.push(i);
        }
        if let AbilityDef::Mana { riders, .. } = a
            && let Some(extra) = &riders.counters
        {
            let i = usize::from(extra.replacement);
            let s = &extra.spells;
            let commander = *s
                == card_model::Selector {
                    owner: card_model::Who::You,
                    commander: Some(true),
                    ..Default::default()
                };
            let creature = *s
                == card_model::Selector {
                    types: vec![CardType::Creature],
                    not_subtypes: s.not_subtypes.clone(),
                    color_count: s.color_count,
                    ..Default::default()
                }
                && s.not_subtypes
                    .iter()
                    .all(|t| card_model::CREATURE_TYPES.contains(&t.as_str()));
            if (!commander && !creature)
                || c.granted.get(i)
                    != Some(&AbilityDef::Replacement {
                        replaces: Replaces::RememberedEnters {
                            per_command_cast: commander,
                        },
                        with: ReplaceWith::EntersWithCounters {
                            kind: card_model::CounterKind::PlusOne,
                            n: 1,
                        },
                    })
            {
                p.push("counter mana needs a matching spell filter and entry replacement".into());
            }
            lasting.push(i);
        }
    }
    // CR 608.2g. A resolving life price is private to one immediate
    // instruction. Never interpret its index as an ordinary spell price.
    let mut resolving_prices: Vec<_> = c
        .abilities
        .iter()
        .filter_map(|a| match a {
            AbilityDef::Triggered {
                body:
                    Body::Effect(Mode {
                        effect:
                            Effect::PlayNow {
                                from: card_model::PlaySource::HandOrGraveyardLife { price },
                                ..
                            }
                            | Effect::ExileForCast(cm::ExileForCast::DamagedPlayerNonlandForLife {
                                price,
                            }),
                        ..
                    }),
                ..
            } => Some(usize::from(*price)),
            _ => None,
        })
        .collect();
    if resolving_prices.len()
        != rules.count(|item| matches!(item, cm::PlaySource::HandOrGraveyardLife { .. }))
            + rules
                .count(|item| matches!(item, cm::ExileForCast::DamagedPlayerNonlandForLife { .. }))
        || resolving_prices.iter().any(|&i| {
            !matches!(
                c.granted.get(i),
                Some(AbilityDef::AlternativeCost(card_model::AltCost {
                    kind: card_model::AltKind::ResolvingLife,
                    ..
                }))
            )
        })
    {
        p.push("casting during resolution for life needs a linked resolution price".into());
    }
    // CR 118.9, 608.2g. A grant can supply a fixed price for its own
    // immediate copy. The index must resolve on the card giving the trigger.
    let mut copies = 0;
    for ability in &c.granted {
        if let AbilityDef::Triggered {
            when: Trigger::Attacks(cm::ObjFilter::This),
            body:
                Body::Effect(Mode {
                    effect: Effect::Seq(steps),
                    ..
                }),
            intervening_if: None,
            once_each_turn: false,
        } = ability
            && let Some(Effect::PlayNow {
                from: cm::PlaySource::ExiledCopyForPrice { price, generic },
                ..
            }) = steps.last()
            && let i = usize::from(*price)
            && !resolving_prices.contains(&i)
            && let Some(AbilityDef::AlternativeCost(alt)) = c.granted.get(i)
            && alt.kind == cm::AltKind::FixedSpellPrice
            && alt
                .cost
                .mana
                .as_ref()
                .is_some_and(|m| m.symbols == [cm::ManaSymbol::Generic(*generic)])
        {
            resolving_prices.push(i);
            copies += 1;
        }
    }
    if copies != rules.count(|item| matches!(item, cm::PlaySource::ExiledCopyForPrice { .. })) {
        p.push("a fixed-price copy needs a granted attack trigger with a matching price".into());
    }
    if rules.count(|item| matches!(item, cm::PlaySource::HandOrGraveyardSpells { .. }))
        != cast_limits
    {
        p.push("a shared cast limit requires one spell with a self-exile instruction".into());
    }
    if rules.count(|item| matches!(item, cm::PlaySource::GraveyardTargets { .. }))
        + rules.count(|item| {
            matches!(
                item,
                cm::PlaySource::GraveyardSpell { .. } | cm::PlaySource::TargetGraveyardSpell { .. }
            )
        })
        + rules.count(|item| matches!(item, cm::PlaySource::GraveyardPair { .. }))
        != recasts
    {
        p.push("a graveyard recast needs a supported immediate cast permission".into());
    }
    // D-869, D-2428. The casting ban can be accompanied by a
    // nonmana activation ban or access to the affected library.
    for effect in rules.all::<Effect>() {
        let Effect::PlayerLasting { abilities, .. } = effect else {
            continue;
        };
        use card_model::{Activations, Affected, PlayerRule, Who};
        if matches!(
            effect,
            Effect::PlayerLasting {
                who: cm::PlayerRef::TriggeringController,
                ..
            }
        ) {
            if !matches!(abilities.as_slice(),[i] if c.granted.get(usize::from(*i))==Some(&cm::play_exiled_cards_with_mana(true)))
            {
                p.push(
                    "the damage source's controller needs a single exile play permission".into(),
                );
            }
            continue;
        }
        if abilities.is_empty() {
            p.push("invalid rule for one player this turn".into());
        }
        for (n, &index) in abilities.iter().enumerate() {
            let rule = c.granted.get(usize::from(index));
            let valid = match (n, rule) {
                (
                    0,
                    Some(AbilityDef::PlayerRule {
                        who: Who::Any,
                        only_if: None,
                        rule:
                            PlayerRule::CantCast {
                                from,
                                more_than: None,
                                unless_sorcery_timing: false,
                                ..
                            },
                    }),
                ) => from.is_empty(),
                (
                    1,
                    Some(AbilityDef::PlayerRule {
                        who: Who::Any,
                        only_if: None,
                        rule:
                            PlayerRule::CantActivate {
                                sources: Affected::All(s),
                                zones,
                                abilities: Activations::NotMana,
                            },
                    }),
                ) => *s == card_model::Selector::default() && zones.is_empty(),
                (
                    1,
                    Some(AbilityDef::PlayerRule {
                        who: Who::You,
                        only_if: None,
                        rule: PlayerRule::PlayAffectedLibraryTop,
                    }),
                ) => {
                    matches!(
                        effect,
                        Effect::PlayerLasting {
                            who: card_model::PlayerRef::Target(0),
                            ..
                        }
                    ) && matches!(c.granted.get(usize::from(abilities[0])),Some(AbilityDef::PlayerRule{
                        rule: PlayerRule::CantCast {spells,..},..
                    }) if spells.is_empty())
                }
                _ => false,
            };
            if !valid {
                p.push("invalid rule for one player this turn".into());
            }
        }
    }

    for effect in rules.all::<Effect>() {
        if let Effect::ChooseForCombat { rule, .. } = effect {
            if matches!(
                c.granted.get(usize::from(*rule)),
                Some(AbilityDef::CombatRule {
                    affected: card_model::Affected::Remembered,
                    rule: card_model::CombatRule::MustAttack | card_model::CombatRule::MustBlock,
                })
            ) {
                lasting.push(usize::from(*rule));
            } else {
                p.push("chosen creatures need a matching attack or block requirement".into());
            }
            continue;
        }
        let (Effect::Lasting { abilities, .. }
        | Effect::PlayerLasting { abilities, .. }
        | Effect::SourceControlLasting { abilities, .. }
        | Effect::CombatLasting { abilities, .. }) = effect
        else {
            continue;
        };
        let start = lasting.len();
        if abilities.is_empty() {
            p.push("a lasting effect of nothing".into());
        }
        for &index in abilities {
            let i = usize::from(index);
            if i < c.granted.len() {
                lasting.push(i);
            } else {
                p.push(format!("no granted ability {index}"));
            }
        }
        let granted = &lasting[start..];
        if granted.len() > 1
            && granted.iter().any(|&i| {
                matches!(
                    c.granted[i],
                    AbilityDef::Replacement {
                        with: card_model::ReplaceWith::EntersWithCountersForTypes(_)
                            | card_model::ReplaceWith::EntersWithCountersFromSource(_)
                            | card_model::ReplaceWith::EntersWithCountersFromSpellValue { .. },
                        ..
                    }
                )
            })
        {
            p.push("a variable entry count needs its own lasting replacement".into());
        }
        if granted.iter().any(|&i| {
            matches!(
                c.granted[i],
                AbilityDef::AlternativeCost(card_model::AltCost {
                    kind: card_model::AltKind::LibraryTopLife,
                    ..
                })
            )
        }) && (granted.len() != 2 || !granted.iter().any(|&i| looks_at_top(&c.granted[i])))
        {
            p.push("a temporary top-card life price needs access in the same effect".into());
        }
    }
    // The abilities of the emblems the card makes (CR 114).
    let mut emblem: Vec<usize> = Vec::new();
    for effect in rules.all::<Effect>() {
        let Effect::Emblem { abilities, .. } = effect else {
            continue;
        };
        for &index in abilities {
            let i = usize::from(index);
            if i < c.granted.len() {
                emblem.push(i);
            } else {
                p.push(format!("no granted ability {index} for an emblem"));
            }
        }
    }
    // The delayed triggered abilities the card creates (CR 603.7).
    let mut delayed: Vec<usize> = Vec::new();
    // D-946. Don't join unrelated exile, replacement or imprint
    // abilities, including multiple readers on a single definition.
    let death_links = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::Replacement {
                    replaces: Replaces::Dies(_),
                    with: ReplaceWith::LinkedExile,
                    ..
                }
            )
        })
        .count();
    let returns = rules.count(|item| matches!(item, cm::ObjRef::LinkedCreatures))
        + rules.count(|item| {
            matches!(
                item,
                cm::Effect::PutLinkedCreature | cm::Effect::PutLinkedCreatureWithCounters { .. }
            )
        });
    // D-1848. A targeted graveyard exile can instead support a
    // continuing spell permission for its controller's own cards.
    let linked_casts = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(
                a,
                AbilityDef::PlayerRule {
                    who: Who::You,
                    only_if: None,
                    rule: card_model::PlayerRule::ZoneSpell(
                        card_model::ZoneSpell::LinkedCreatureFinality { .. }
                    )
                } | AbilityDef::PlayerRule {
                    who: Who::You,
                    only_if: Some(Condition::YourTurn),
                    rule: card_model::PlayerRule::ZoneSpell(
                        card_model::ZoneSpell::LinkedCreatureCounters { .. }
                    )
                }
            )
        })
        .count();
    // D-2038. A targeted copy uses one printed graveyard activation.
    // Do not mix its targets with an unrelated exile or return link.
    let linked_copies = c
        .abilities
        .iter()
        .filter(|a| {
            matches!(a,
            AbilityDef::Activated {from:ActivationZone::Battlefield,body:Body::Effect(m),..}
            if m.targets==[TargetFilter::LinkedExiledCreature] && m.groups.is_empty()
                && matches!(m.effect,Effect::CopyPermanent {
                    what:card_model::CopyWhat::Obj(ObjRef::Target(0)),..
                }))
        })
        .count();
    if linked_casts + linked_copies > 0 && (linked_casts+linked_copies!=1 || graveyard_targets!=1 || hideaway>0
        || rules.has(|item|matches!(item,cm::ReplaceWith::LinkedExile)) || rules.has(|item|matches!(item,cm::PlayerRule::PlayLinked))
        || rules.count(|item|matches!(item,cm::TargetFilter::LinkedExiledCreature))!=linked_copies
        || !c.abilities.iter().any(|a|matches!(a,AbilityDef::Activated{from:ActivationZone::Battlefield,
            body:Body::Effect(m),..} if matches!(&m.effect,Effect::Imprint(inner) if matches!(inner.as_ref(),Effect::Exile{what:ObjRef::Target(0)})
                && exiled_graveyard_target(m,inner))))) {
        p.push("a linked cast or copy needs a single printed graveyard exile activation".into());
    }
    let target_links = graveyard_targets.saturating_sub(linked_casts + linked_copies)
        + opponent_exiles
        + sheltered
        + combat_exiles;
    if (returns > 0 || death_links + target_links > 0)
        && (returns != 1
            || c.abilities
                .iter()
                .filter(|a| return_linked_to_owners(a))
                .count()
                != sheltered
            || c.abilities
                .iter()
                .filter(|a| returns_linked_creatures(a))
                .count()
                != 1
            || death_links + target_links != 1
            || c.abilities
                .iter()
                .filter(|a| counter_linked_entry(a))
                .count()
                != combat_exiles
            || rules.count(|item| matches!(item, cm::Effect::PutLinkedCreatureWithCounters { .. }))
                != opponent_exiles + combat_exiles
            || rules.count(|item| matches!(item, cm::ReplaceWith::LinkedExile)) != death_links
            || uses != target_links
            || hideaway > 0)
    {
        p.push("a linked return requires exactly one printed exile ability".into());
    }
    if linked_copies == 0
        && rules.has(|item| matches!(item, cm::TargetFilter::LinkedExiledCreature))
        && c.abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    AbilityDef::Replacement {
                        with: card_model::ReplaceWith::LinkedExileGainLife(_),
                        ..
                    }
                )
            })
            .count()
            != 1
    {
        p.push("a creature exiled by a replacement requires a single matching printed link".into());
    }
    if rules.has(|item| matches!(item, cm::Effect::ExileForOwnerToken))
        || rules.has(|item| {
            matches!(
                item,
                cm::Effect::LinkedOwnerTokens { .. } | cm::Effect::LinkedOwnersManifestDread
            )
        })
    {
        use card_model::ObjFilter;
        let mut entries = 0;
        let mut exits = 0;
        for ability in &c.abilities {
            if let AbilityDef::Triggered {
                when,
                body: Body::Effect(mode),
                intervening_if: None,
                once_each_turn: false,
            } = ability
            {
                match (when, &mode.effect) {
                    (Trigger::Enters(ObjFilter::This), Effect::ExileForOwnerToken)
                        if matches!(
                            mode.targets.as_slice(),
                            [TargetFilter::Creature | TargetFilter::Permanent(_)]
                        ) =>
                    {
                        entries += 1
                    }
                    (
                        Trigger::Leaves(ObjFilter::This),
                        Effect::LinkedOwnerTokens { .. } | Effect::LinkedOwnersManifestDread,
                    ) if mode.targets.is_empty() => exits += 1,
                    _ => {}
                }
            }
        }
        if (entries, exits) != (1, 1)
            || rules.count(|item| matches!(item, cm::Effect::ExileForOwnerToken)) != 1
            || rules.count(|item| {
                matches!(
                    item,
                    cm::Effect::LinkedOwnerTokens { .. } | cm::Effect::LinkedOwnersManifestDread
                )
            }) != 1
        {
            p.push("linked owner effects need paired printed entry and exit triggers".into());
        }
    }
    // D-1724. Exactly one printed trigger can populate the link.
    if rules.has(|item| matches!(item, cm::LimitedPrice::LinkedThisTurn(..))) {
        let source = c.abilities.iter().any(|a| {
            matches!(
                a,
                AbilityDef::Triggered {
                    body: Body::Effect(Mode {
                        effect: Effect::ExileTop { .. },
                        ..
                    }),
                    ..
                }
            )
        });
        if !source
            || rules.count(|item| matches!(item, cm::Effect::ExileTop { .. })) != 1
            || rules.count(|item| matches!(item, cm::LimitedPrice::LinkedThisTurn(..))) != 1
            || hideaway != 0
            || uses != 0
            || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
            || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
        {
            p.push("a limited linked cast needs one printed top-card exile trigger".into());
        }
    }
    // D-1729. Only these two top-card exiles are linked. The
    // secondary trigger observes only a play via this permission.
    if rules.has(|item| matches!(item, cm::Trigger::PlayedLinkedCard))
        || rules.has(|item| matches!(item, cm::PlayerRule::ZoneSpell(cm::ZoneSpell::SharedExile)))
    {
        let mut enter = false;
        let mut refill = false;
        for a in &c.abilities {
            if let AbilityDef::Triggered {
                when,
                intervening_if: None,
                once_each_turn: false,
                body:
                    Body::Effect(Mode {
                        targets,
                        groups,
                        effect:
                            Effect::ExileTop {
                                who,
                                count: Amount::Fixed(1..),
                            },
                    }),
            } = a
                && targets.is_empty()
                && groups.is_empty()
            {
                match (when, who) {
                    (Trigger::PlayedLinkedCard, card_model::PlayerRef::TriggeringPlayer) => {
                        refill = true
                    }
                    (Trigger::Any(pair), card_model::PlayerRef::Each)
                        if matches!(
                            pair.as_slice(),
                            [
                                Trigger::Enters(card_model::ObjFilter::This),
                                Trigger::PlayerLoses(card_model::LosingPlayer::Opponent)
                            ]
                        ) =>
                    {
                        enter = true
                    }
                    _ => {}
                }
            }
        }
        if !enter
            || !refill
            || hideaway != 0
            || uses != 0
            || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
            || rules.count(|item| matches!(item, cm::Effect::ExileTop { .. })) != 2
            || rules.count(|item| matches!(item, cm::Trigger::PlayedLinkedCard)) != 1
            || rules
                .count(|item| matches!(item, cm::PlayerRule::ZoneSpell(cm::ZoneSpell::SharedExile)))
                != 1
            || !c.abilities.iter().any(AbilityDef::shared_exile)
        {
            p.push("a shared pool needs one linked permission, initial exile and refill".into());
        }
    }
    // CR 607.2a. One printed ability exiles top cards and the
    // end-step ability checks and moves only those cards.
    if rules.has(|item| matches!(item, cm::Effect::LinkedToGraveyards))
        || (rules.has(|item| matches!(item, cm::Condition::HasLinkedExile))
            && !one_from_hideaway
            && spell_attacks == 0)
    {
        let first = |m: &Mode, exile: bool| {
            let Effect::Seq(steps) = &m.effect else {
                return false;
            };
            let Some(Effect::Note(inner)) = steps.first() else {
                return false;
            };
            if exile {
                matches!(
                    inner.as_ref(),
                    Effect::ExileTop {
                        who: card_model::PlayerRef::You,
                        ..
                    }
                )
            } else {
                matches!(inner.as_ref(), Effect::LinkedToGraveyards)
            }
        };
        let source = c.abilities.iter().any(|a| {
            matches!(
                a, AbilityDef::Triggered { body: Body::Effect(m), .. } if first(m, true)
            )
        });
        let sink = c.abilities.iter().any(|a| {
            matches!(
                a, AbilityDef::Triggered {
                    when: Trigger::BeginningOf {
                        step: card_model::TriggerStep::EndStep,
                        whose: card_model::Who::You,
                    },
                    intervening_if: Some(card_model::Condition::HasLinkedExile),
                    body: Body::Effect(m),
                    ..
                } if m.targets.is_empty() && first(m, false)
            )
        });
        if !source
            || !sink
            || instant_or_sorcery
            || c.layout != Layout::Normal
            || back.is_some()
            || rules.count(|item| matches!(item, cm::Effect::LinkedToGraveyards)) != 1
            || rules.count(|item| matches!(item, cm::Condition::HasLinkedExile)) != 1
            || rules.count(|item| matches!(item, cm::Effect::ExileTop { .. })) != 1
            || uses != 0
            || hideaway != 0
            || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExileGainLife(..)))
            || rules.has(|item| matches!(item, cm::ReplaceWith::LinkedExile))
            || rules.has(|item| matches!(item, cm::Effect::ExileForOwnerToken))
            || rules.has(|item| matches!(item, cm::PlayerRule::PlayLinked))
        {
            p.push("a linked end step requires a single printed top-card exile ability".into());
        }
    }
    let mut token_departures = 0;
    let mut token_payments = 0;
    for ability in &c.abilities {
        if let AbilityDef::Activated {
            from: ActivationZone::Battlefield,
            body:
                Body::Effect(Mode {
                    effect: Effect::ExileTopForToken { departure, .. },
                    targets,
                    groups,
                }),
            ..
        } = ability
        {
            let index = usize::from(*departure);
            if !targets.is_empty()
                || !groups.is_empty()
                || c.granted.get(index) != Some(&card_model::token_departure_return())
            {
                p.push(
                    "face-down exile with a token requires its delayed departure trigger".into(),
                );
            }
            token_departures += 1;
            delayed.push(index);
        }
        if let AbilityDef::Activated {
            from: ActivationZone::Battlefield,
            cost,
            body:
                Body::Effect(Mode {
                    effect: Effect::TokenForExileCost { departure, .. },
                    targets,
                    groups,
                }),
            ..
        } = ability
        {
            let index = usize::from(*departure);
            if !targets.is_empty()
                || !groups.is_empty()
                || !exile_source_and_others(cost)
                || c.granted.get(index) != Some(&card_model::token_departure_battlefield())
            {
                p.push("a token returning exiled permanents requires the activation payment and its delayed trigger".into());
            }
            token_payments += 1;
            delayed.push(index);
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::TokenForExileCost { .. })) != token_payments {
        p.push("a token returning an exile cost requires a printed activation".into());
    }
    if rules.count(|item| matches!(item, cm::Effect::ExileTopForToken { .. })) != token_departures {
        p.push("exile with a token requires a single printed activation".into());
    }
    let mut linked_enchants = Vec::new();
    for a in &c.abilities {
        if let AbilityDef::Triggered {
            body:
                Body::Effect(Mode {
                    effect:
                        Effect::ReanimateAura {
                            targeted,
                            tapped,
                            enchant,
                            leave,
                        },
                    ..
                }),
            ..
        } = a
        {
            let give = usize::from(*enchant);
            let release = usize::from(*leave);
            if a != &card_model::reanimation_aura(*targeted, *tapped, *enchant, *leave)
                || !c.has_type(CardType::Enchantment)
                || (*targeted && c.creature_types.iter().any(|t| t == "Aura"))
                || (!*targeted && c.enchant() != Some(TargetFilter::graveyard_creature()))
                || c.granted.get(give)
                    != Some(&AbilityDef::Enchant(TargetFilter::ReanimatedCreature))
                || c.granted.get(release) != Some(&card_model::reanimation_departure())
            {
                p.push("reanimating an Aura needs its linked enchant and departure".into());
            }
            linked_enchants.push(give);
            delayed.push(release);
        }
    }
    if rules.count(|item| matches!(item, cm::Effect::ReanimateAura { .. })) != linked_enchants.len()
        || rules.has(|item| matches!(item, cm::ContinuousEffect::LoseGraveyardEnchant))
    {
        p.push("a linked enchant change requires a complete enters trigger".into());
    }
    let mut combat_rules = 0;
    let mut turn_rules = 0;
    for a in c.abilities.iter().chain(&c.granted) {
        if let AbilityDef::Replacement {
            with: ReplaceWith::ExileUntilEndStep { trigger },
            replaces,
        } = a
        {
            let index = usize::from(*trigger);
            let expected = if matches!(replaces, Replaces::RememberedSpellToGraveyard) {
                card_model::return_to_hand_at_end_step()
            } else {
                card_model::return_at_end_step()
            };
            if c.granted.get(index) != Some(&expected) {
                p.push("a temporary exile replacement needs its end step return".into());
            }
            delayed.push(index);
        }
        if let AbilityDef::Triggered {
            when: Trigger::Enters(_),
            body:
                Body::Effect(Mode {
                    effect:
                        Effect::ExtraPhases {
                            phase: card_model::AddedPhase::Combat,
                            after: card_model::PhaseBoundary::Main,
                            count: Amount::Fixed(1),
                            followed_by_main: false,
                            untap_trigger: Some(index),
                        },
                    ..
                }),
            intervening_if: Some(card_model::Condition::YourMainPhase),
            ..
        } = a
        {
            combat_rules += 1;
            let i = usize::from(*index);
            if c.granted.get(i) != Some(&card_model::added_combat_untap()) {
                p.push("the additional combat needs its untap trigger".into());
            }
            delayed.push(i);
        }
        if let AbilityDef::Spell(Body::Effect(Mode {
            effect:
                Effect::ExtraPhases {
                    phase: card_model::AddedPhase::Combat,
                    after: card_model::PhaseBoundary::SecondMain,
                    count: Amount::Fixed(1),
                    followed_by_main: true,
                    untap_trigger: Some(index),
                },
            ..
        })) = a
        {
            combat_rules += 1;
            let i = usize::from(*index);
            if c.granted.get(i) != Some(&card_model::added_combat_untap_attackers()) {
                p.push("the reserved combat needs its attacker untap trigger".into());
            }
            delayed.push(i);
        }
        // D-189. Only a spell granting its controller the turn can
        // carry one of these turn-specific abilities.
        if let AbilityDef::Spell(Body::Effect(Mode {
            effect:
                Effect::ExtraTurns {
                    special: Some(rule),
                    ..
                },
            ..
        })) = a
        {
            use card_model::ExtraTurnRule;
            turn_rules += 1;
            match rule {
                ExtraTurnRule::SkipUntap(index) => {
                    let i = usize::from(*index);
                    if c.granted.get(i) != Some(&AbilityDef::SkipNextUntapStep) {
                        p.push("an extra turn needs its untap skip".into());
                    }
                    lasting.push(i);
                }
                ExtraTurnRule::LoseAtEnd(index) => {
                    let i = usize::from(*index);
                    if c.granted.get(i) != Some(&card_model::extra_turn_loss()) {
                        p.push("an extra turn needs its end step trigger".into());
                    }
                    delayed.push(i);
                }
            }
        }
        if let AbilityDef::AlternativeCost(alt) = a
            && let card_model::AltKind::GrantedBlitz {
                battlefield,
                end_step,
                ..
            } = alt.kind
        {
            let valid = c
                .granted
                .get(usize::from(battlefield))
                .is_some_and(|grant| {
                    let AbilityDef::Static { effects, .. } = grant else {
                        return false;
                    };
                    let [_, card_model::ContinuousEffect::GrantAbilities(v)] = effects.as_slice()
                    else {
                        return false;
                    };
                    let [dies] = v.as_slice() else { return false };
                    *grant == card_model::paid_blitz_grant(*dies)
                        && c.granted.get(usize::from(*dies)) == Some(&card_model::draw_on_death())
                });
            let index = usize::from(end_step);
            if !valid || c.granted.get(index) != Some(&card_model::sacrifice_at_end_step()) {
                p.push("granted blitz needs its battlefield ability, dies trigger and delayed sacrifice".into());
            }
            delayed.push(index);
        }
        if let AbilityDef::AlternativeCost(alt) = a
            && let card_model::AltKind::Blitz { end_step, dies } = alt.kind
        {
            let i = usize::from(end_step);
            if c.granted.get(i) != Some(&card_model::sacrifice_at_end_step())
                || c.granted.get(usize::from(dies)) != Some(&card_model::draw_on_death())
                || !c.abilities.contains(&card_model::blitz_grant(dies))
            {
                p.push("blitz needs its haste, dies and delayed sacrifice abilities".into());
            }
            delayed.push(i);
        }
        if let AbilityDef::AlternativeCost(alt) = a
            && let card_model::AltKind::Dash { end_step } = alt.kind
        {
            let i = end_step as usize;
            if c.granted.get(i) != Some(&card_model::dash_return())
                || !c.abilities.contains(&card_model::dash_haste())
            {
                p.push("dash needs its haste ability and delayed return".into());
            }
            delayed.push(i);
        }
        if let AbilityDef::AlternativeCost(alt) = a
            && let card_model::AltKind::Warp { end, permission } = alt.kind
        {
            if c.granted.get(usize::from(end)) != Some(&card_model::warp_end(permission))
                || c.granted.get(usize::from(permission)) != Some(&card_model::warp_permission())
            {
                p.push("warp needs its end step trigger and cast permission".into());
            }
            delayed.push(usize::from(end));
            lasting.push(usize::from(permission));
        }
        if let AbilityDef::FlashWithSacrifice { cleanup } = a {
            let i = usize::from(*cleanup);
            if c.granted.get(i) != Some(&card_model::cleanup_sacrifice()) {
                p.push("casting outside sorcery timing needs its cleanup sacrifice".into());
            }
            delayed.push(i);
        }
        if let AbilityDef::Cipher { trigger } = a {
            let i = usize::from(*trigger);
            if c.granted.get(i) != Some(&card_model::cipher_trigger()) {
                p.push("cipher needs its combat damage trigger".into());
            }
        }
        if let AbilityDef::Paradigm { trigger } = a {
            let i = usize::from(*trigger);
            if c.granted.get(i) != Some(&card_model::paradigm_trigger()) {
                p.push("paradigm needs its precombat main trigger".into());
            }
            delayed.push(i);
        }
        if let AbilityDef::RevealOpening { trigger } = a {
            let i = usize::from(*trigger);
            if c.granted
                .get(i)
                .and_then(AbilityDef::opening_trigger)
                .is_none()
            {
                p.push("an opening reveal needs a one-shot upkeep or main phase trigger".into());
            }
            delayed.push(i);
        }
        if let AbilityDef::Rebound { upkeep } = a {
            let i = *upkeep as usize;
            if c.granted.get(i) != Some(&card_model::rebound_upkeep()) {
                p.push("rebound needs its upkeep trigger".into());
            }
            delayed.push(i);
        }
    }
    if rules.count(|item| {
        matches!(
            item,
            cm::Effect::ExtraTurns {
                special: Some(cm::ExtraTurnRule::SkipUntap(_)),
                ..
            }
        )
    }) + rules.count(|item| {
        matches!(
            item,
            cm::Effect::ExtraTurns {
                special: Some(cm::ExtraTurnRule::LoseAtEnd(_)),
                ..
            }
        )
    }) != turn_rules
    {
        p.push("extra turn rule outside a standalone spell".into());
    }
    if rules.count(|item| {
        matches!(
            item,
            cm::Effect::ExtraPhases {
                untap_trigger: Some(_),
                ..
            }
        )
    }) != combat_rules
    {
        p.push("delayed untap needs a matching single combat grant".into());
    }
    // D-1040. The return and its conditional replacement need
    // one exiled card supplied by the same resolution.
    if rules.has(|item| matches!(item, cm::Effect::ReturnWithCounterIf { .. })) {
        let mut paired = 0;
        for body in bodies(c) {
            let Body::Effect(Mode {
                effect: Effect::Seq(steps),
                targets,
                groups,
            }) = body
            else {
                continue;
            };
            if let [
                Effect::Note(first),
                Effect::DelayedTrigger {
                    ability,
                    window: card_model::DelayWindow::Next,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Noted),
                    one: true,
                    every_time: false,
                },
            ] = steps.as_slice()
                && matches!(
                    first.as_ref(),
                    Effect::Exile {
                        what: ObjRef::Target(0)
                    }
                )
                && matches!(
                    targets.as_slice(),
                    [TargetFilter::Creature | TargetFilter::Permanent(_)]
                )
                && groups.is_empty()
                && matches!(c.granted.get(*ability as usize), Some(AbilityDef::Triggered{
                    when: Trigger::BeginningOf {step:card_model::TriggerStep::EndStep,whose:Who::Any},
                    intervening_if:None, once_each_turn:false,
                    body:Body::Effect(Mode{effect:Effect::ReturnWithCounterIf{..},targets,groups})
                }) if targets.is_empty() && groups.is_empty())
            {
                paired += 1;
            }
        }
        if rules.count(|item| matches!(item, cm::Effect::ReturnWithCounterIf { .. })) != paired {
            p.push(
                "a conditional entry counter requires an end-step return of one exiled permanent"
                    .into(),
            );
        }
    }
    // D-971. Bind the entry replacement to one simultaneous
    // exile and one return of that exact group.
    if rules.has(|item| matches!(item, cm::Effect::ReturnWithTypeCounters)) {
        let mut paired = 0;
        for body in bodies(c) {
            let Body::Effect(mode) = body else { continue };
            let Effect::Seq(steps) = &mode.effect else {
                continue;
            };
            let [
                Effect::Note(moved),
                Effect::DelayedTrigger {
                    ability,
                    window: card_model::DelayWindow::Next,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Noted),
                    one: false,
                    every_time: false,
                },
            ] = steps.as_slice()
            else {
                continue;
            };
            let yours = |ty| card_model::Selector {
                types: vec![ty],
                controller: Who::You,
                ..Default::default()
            };
            if mode.variable_targets() == Some(card_model::VariableTargets::AnyNumber)
                && mode.targets
                    == [TargetFilter::Permanent(vec![
                        yours(CardType::Creature),
                        yours(CardType::Planeswalker),
                    ])]
                && matches!(moved.as_ref(), Effect::EachTarget(e) if matches!(e.as_ref(),Effect::Exile{what:ObjRef::Target(0)}))
                && matches!(c.granted.get(*ability as usize),Some(AbilityDef::Triggered{
                    when: Trigger::BeginningOf {step:card_model::TriggerStep::EndStep,whose:Who::Any},
                    intervening_if:None,once_each_turn:false,
                    body:Body::Effect(Mode{effect:Effect::ReturnWithTypeCounters,targets,groups})
                }) if targets.is_empty() && groups.is_empty())
            {
                paired += 1;
            }
        }
        if rules.count(|item| matches!(item, cm::Effect::ReturnWithTypeCounters)) != paired {
            p.push(
                "conditional entry counters need the end-step return of the exiled target group"
                    .into(),
            );
        }
    }
    // D-859. A return with one fewer counter is only defined for
    // a matching positive death condition and remembered card.
    if rules.has(|item| matches!(item, cm::Effect::ReturnWithFewerCounters(..))) {
        let mut paired = 0;
        for a in &c.abilities {
            let AbilityDef::Triggered {
                when:
                    Trigger::DiesWithCounters {
                        what: card_model::ObjFilter::This,
                        test,
                    },
                body:
                    Body::Effect(Mode {
                        effect:
                            Effect::DelayedTrigger {
                                ability,
                                window: card_model::DelayWindow::Next,
                                player: None,
                                amount: Some(Amount::Calc(base, card_model::Calc::Minus(1))),
                                objects: Some(ObjRef::TriggeringCard),
                                one: true,
                                every_time: false,
                            },
                        targets,
                        groups,
                    }),
                ..
            } = a
            else {
                continue;
            };
            if test.min > 0
                && targets.is_empty()
                && groups.is_empty()
                && **base == Amount::DepartedCounters(Some(test.kind))
                && matches!(c.granted.get(*ability as usize), Some(AbilityDef::Triggered{
                    when: Trigger::BeginningOf {step:card_model::TriggerStep::EndStep,whose:Who::Any},
                    intervening_if:None,once_each_turn:false,
                    body:Body::Effect(Mode{effect: Effect::ReturnWithFewerCounters(kind),targets,groups})
                }) if *kind==test.kind && targets.is_empty() && groups.is_empty())
            {
                paired += 1;
            }
        }
        if rules.count(|item| matches!(item, cm::Effect::ReturnWithFewerCounters(..))) != paired {
            p.push(
                "a return with one fewer counter needs a matching death condition and delay".into(),
            );
        }
    }
    // Those that remember an amount ("that much" of the delayed ability).
    let mut delayed_amount: Vec<usize> = Vec::new();
    // Reflexive ones (CR 603.12), and those with a stated duration (603.7b) — D-106.
    let mut reflexive: Vec<usize> = Vec::new();
    let mut reflexive_counter: Vec<usize> = Vec::new();
    let mut every_time: Vec<usize> = Vec::new();
    // D-1080, D-1620, D-1879. Replacements can create reflexive triggers
    // outside a resolving spell.
    for a in &c.abilities {
        if let AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with:
                ReplaceWith::EntersAsCopy {
                    of,
                    origin_trigger: Some(slot),
                    graveyard,
                    counters: None,
                    ..
                },
        } = a
        {
            let i = usize::from(*slot);
            let valid = of.types == [CardType::Creature]
                && if *graveyard {
                    c.granted.get(i) == Some(&AbilityDef::exile_copied_card())
                } else {
                    c.granted.iter().enumerate().any(|(j, rule)| {
                        matches!(rule, AbilityDef::DoesntUntapDuringStep)
                            && u16::try_from(j).is_ok_and(|index| {
                                c.granted.get(i) == Some(&AbilityDef::tap_copied_permanent(index))
                            })
                    })
                };
            if valid {
                delayed.push(i);
                reflexive.push(i);
            } else {
                p.push("an entry copy needs a matching trigger for its model zone".into());
            }
        } else if matches!(
            a,
            AbilityDef::Replacement {
                with: ReplaceWith::EntersAsCopy {
                    origin_trigger: Some(_),
                    ..
                },
                ..
            }
        ) {
            p.push("a copy trigger requires its own entry model".into());
        }
        if let AbilityDef::Replacement {
            replaces: Replaces::Dies(_),
            with: ReplaceWith::ExileThenTrigger { trigger },
        } = a
        {
            let i = usize::from(*trigger);
            if matches!(c.granted.get(i), Some(AbilityDef::Triggered {
                when: Trigger::Reflexive, intervening_if: None, once_each_turn: false,
                body: Body::Effect(mode)
            }) if mode.targets.is_empty() && mode.groups.is_empty()
                && reflexive_exile_token(&mode.effect))
            {
                delayed.push(i);
                reflexive.push(i);
            } else {
                p.push("reflexive exile requires a token for its controller".into());
            }
        }
        if let AbilityDef::Replacement {
            with:
                ReplaceWith::PreventThen {
                    effect: card_model::AfterPrevention::ReflexiveDamage(slot),
                    ..
                },
            ..
        } = a
        {
            let i = usize::from(*slot);
            if !matches!(
                a,
                AbilityDef::Replacement {
                    replaces: Replaces::Damage {
                        to: card_model::DamageTo::Permanent(card_model::ObjFilter::This),
                        ..
                    },
                    with: ReplaceWith::PreventThen {
                        always: false,
                        per_source: false,
                        ..
                    },
                }
            ) || !matches!(c.granted.get(i),Some(AbilityDef::Triggered{
                when:card_model::Trigger::Reflexive,intervening_if:None,once_each_turn:false,
                body:Body::Effect(mode)
            }) if mode.targets==[TargetFilter::AnyExceptSource] && mode.groups.is_empty()
                && matches!(mode.effect, Effect::DealDamage{by:card_model::DamageBy::This,
                    amount:Amount::TriggeringAmount,to:TargetRef::Target(0)}))
            {
                p.push(
                    "reflexive prevention must deal the prevented amount to any other target"
                        .into(),
                );
            } else {
                delayed.push(i);
                reflexive.push(i);
                delayed_amount.push(i);
            }
        }
    }
    for effect in rules.all::<Effect>() {
        use card_model::DelayWindow;
        let Effect::DelayedTrigger {
            ability,
            amount,
            window,
            every_time: is_every_time,
            ..
        } = effect
        else {
            continue;
        };
        let remembers_amount = amount.is_some();
        let paid_x = matches!(
            window,
            DelayWindow::PaidX(_) | DelayWindow::CollectEvidenceX
        );
        let paid_modes = matches!(window, DelayWindow::PaidModes { .. });
        let is_reflexive = paid_x
            || paid_modes
            || matches!(
                window,
                DelayWindow::Reflexive
                    | DelayWindow::ReflexiveCounter(_)
                    | DelayWindow::ReflexiveTokens { .. }
                    | DelayWindow::ReflexiveSearch
                    | DelayWindow::ReflexiveEquipment
            );
        let is_every_time = *is_every_time;
        let i = usize::from(*ability);
        if i < c.granted.len() {
            delayed.push(i);
            if matches!(
                c.granted[i],
                AbilityDef::Triggered {
                    when: card_model::Trigger::PlayerAttacks { .. },
                    ..
                }
            ) && !is_every_time
                && !matches!(window, DelayWindow::ThisTurn)
            {
                p.push("the next attack must occur this turn".into());
            }
            if paid_modes
                || matches!(
                    c.granted[i],
                    AbilityDef::Triggered {
                        when: Trigger::PaidModes,
                        ..
                    }
                )
            {
                // Keep the announced ceiling and the granted body's
                // choice bound in sync. Other delayed triggers must
                // never reinterpret their amount as a mode limit.
                if !paid_modes || !paired_mode_payment(c, i) {
                    p.push("a repeated payment needs a matching modal trigger".into());
                }
            }
            if remembers_amount || paid_x {
                delayed_amount.push(i);
            }
            if is_reflexive {
                reflexive.push(i);
                if matches!(window, DelayWindow::ReflexiveCounter(_)) {
                    reflexive_counter.push(i);
                }
                if is_every_time {
                    p.push("a reflexive triggered ability triggers once".into());
                }
            } else if is_every_time {
                every_time.push(i);
            }
        } else {
            p.push(format!("no granted ability {i} for a delayed trigger"));
        }
    }
    if rules.has(|item| {
        matches!(
            item,
            cm::Effect::Lasting {
                while_source: true,
                ..
            }
        )
    }) && instant_or_sorcery
    {
        p.push("an effect of a spell can't last while its source stays".into());
    }
    // CR 310.4b, 310.12b. Both abilities are intrinsic to a Siege.
    let siege = c.has_type(CardType::Battle) && c.creature_types.iter().any(|s| s == "Siege");
    if c.has_type(CardType::Battle) != c.defense.is_some()
        || c.defense.is_some_and(|n| {
            !c.abilities.iter().any(|a| {
                matches!(a, AbilityDef::Replacement {
                    replaces: card_model::Replaces::ThisEnters,
                    with: card_model::ReplaceWith::EntersWithCounters { kind, n:m },
                } if *kind == card_model::CounterKind::DEFENSE && *m == n)
            })
        })
    {
        p.push(
            "a battle needs its printed defense and matching entry replacement (CR 310.4b)".into(),
        );
    }
    if siege
        != c.abilities.iter().any(|a| {
            matches!(
                a,
                AbilityDef::Triggered {
                    when: card_model::Trigger::SiegeDefeated,
                    ..
                }
            ) && *a == card_model::siege_defeated()
        })
    {
        p.push("the defeat trigger is intrinsic to a Siege (CR 310.12b)".into());
    }
    // CR 306.5a–b: a planeswalker has a printed loyalty and enters with that many loyalty
    // counters (its intrinsic replacement ability, as compiled).
    if c.has_type(CardType::Planeswalker) && !c.abilities.iter().any(|a| c.intrinsic_loyalty(a)) {
        p.push("a planeswalker enters with its printed loyalty (CR 306.5b)".into());
    }

    let context = FaceContext {
        facts: FaceFacts {
            c,
            back,
            creature,
            land,
            instant_or_sorcery,
            transformed,
            entry_words,
            graveyard_sneak,
        },
        costs: CastingCosts {
            additional,
            choices,
            fixed,
            optional,
            card_has_x,
            kicker_x,
        },
        grants: Grants {
            by_type,
            copy_abilities,
            delayed,
            delayed_amount,
            emblem,
            every_time,
            exile_choices,
            lasting,
            linked_enchants,
            linked_prices,
            reflexive,
            reflexive_counter,
            resolution_links,
            resolving_prices,
            temporary_casts,
            temporary_flashback,
            vanishing_entries,
        },
    };
    for (i, ability) in c.abilities.iter().enumerate() {
        context.check(ability, ability::Slot::Printed(i), &mut p);
    }
    for (i, ability) in c.granted.iter().enumerate() {
        context.check(ability, ability::Slot::Granted(i), &mut p);
    }
    p
}
