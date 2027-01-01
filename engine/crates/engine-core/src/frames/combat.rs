//! Combat (CR 506–511 (2026-11-06)). Declarations are decomposed into one decision per
//! creature (spec §8.5) so option lists never enumerate whole attack configurations.

mod prices;
use super::{ApplyFrame, Flow, Frame, Input};
use crate::actions::{GameAction, execute};
use crate::decision::{ChoiceKind, OptionDesc, Primitive, Response};
use crate::declaration::{Answer, Attacker, Choice, Creature, Duty, Kind, Limit, Rules};
use crate::events::{DamageTarget, Event};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::chars;
use crate::replacement::Proposed;
use crate::state::{AttackDestination as Destination, AttackInfo, GameState};
use alloc::vec;
use alloc::vec::Vec;
use card_model::{AbilityDef, Affected, CardType, CombatRule, Keyword};
use serde::{Deserialize, Serialize};

fn creatures_controlled_by(st: &GameState, p: PlayerId) -> Vec<ObjectId> {
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| {
            let c = chars(st, id);
            c.controller == p && c.is(CardType::Creature) && !c.is(CardType::Battle)
        })
        .collect()
}

/// A combat rule in force, and whose it is.
struct Rule<'a> {
    who: crate::effects::Bearer<'a>,
    affected: &'a Affected,
    rule: &'a CombatRule,
    affected_player: Option<PlayerId>,
}

/// Every combat rule in force (CR 508.1c, 509.1b, 510.1a): the static abilities permanents
/// currently have (CLAUDE.md invariant 4), and the ones lasting effects carry ("target
/// creature can't be blocked this turn", CR 611.2).
fn combat_rules(st: &GameState) -> Vec<Rule<'_>> {
    let mut out = Vec::new();
    // Permanents, then emblems (CR 114.4).
    // The preview shares this pass. Borrow the layered abilities
    // instead of copying each permanent's characteristics.
    let layered = crate::layers::view(st);
    for id in st
        .zones
        .battlefield
        .iter()
        .copied()
        .chain(crate::effects::emblems(st))
    {
        let off_board;
        let c = match layered.get(&id) {
            Some(c) => c,
            None => {
                off_board = chars(st, id);
                &off_board
            }
        };
        for &a in &c.abilities {
            if let AbilityDef::CombatRule { affected, rule } = st.catalog.ability(a) {
                out.push(Rule {
                    affected_player: None,
                    who: crate::effects::Bearer {
                        source: id,
                        controller: crate::layers::controller_of(st, id),
                        about: &[],
                    },
                    affected,
                    rule,
                });
            }
        }
    }
    for (e, _, a) in crate::effects::lasting_abilities(st) {
        if let AbilityDef::CombatRule { affected, rule } = a {
            // CR 611.2a. During that player's next turn only.
            if matches!(rule, CombatRule::CantAttackPlayerOrPermanents)
                && (st.turn.active != e.controller
                    || e.until_next_turn_after
                        .is_none_or(|t| t >= st.turn.turn_number))
            {
                continue;
            }
            // D-1820. Use the last choice for this source. A
            // different source imposes an independent restriction.
            if matches!(rule, CombatRule::NearestDefender { .. }) {
                out.retain(|prior| {
                    prior.who.source != e.source
                        || !matches!(prior.rule, CombatRule::NearestDefender { .. })
                });
            }
            out.push(Rule {
                affected_player: e.affected_player,
                who: crate::effects::Bearer {
                    source: e.source,
                    controller: e.controller,
                    about: e.about.as_slice(),
                },
                affected,
                rule,
            });
        }
    }
    // D-1569. Install both parts on exactly the removed creatures
    // for this additional combat. The normal declaration solver
    // handles competing requirements, attack taxes and goad.
    if let Some(group) = &st.turn.phases.redirected {
        static RULES: [CombatRule; 2] = [
            CombatRule::MustAttack,
            CombatRule::CantAttackAt {
                on: card_model::Taxed::YouOrYourPlaneswalkers,
                unless: None,
            },
        ];
        for rule in &RULES {
            out.push(Rule {
                affected_player: None,
                who: crate::effects::Bearer {
                    source: group.source,
                    controller: group.controller,
                    about: &group.attackers,
                },
                affected: &Affected::Remembered,
                rule,
            });
        }
    }
    // CR 508.1c, 509.1b. A restriction isn't applied inside
    // the layer walk. Check current characteristics and counts.
    out.retain_mut(|r| {
        while let CombatRule::Conditional { test, rule } = r.rule {
            if !crate::triggers::condition_holds(st, Some(test), r.who.controller, r.who.source) {
                return false;
            }
            r.rule = rule;
        }
        true
    });
    out
}

/// Is `obj` one of the permanents the rule applies to?
fn rule_affects(st: &GameState, r: &Rule<'_>, obj: ObjectId) -> bool {
    match r.affected {
        Affected::This => obj == r.who.source,
        Affected::Pair => st
            .paired_with(r.who.source)
            .is_some_and(|other| obj == r.who.source || obj == other),
        Affected::Remembered => r.who.about.contains(&obj),
        // (Combat rules are about permanents: card-db never makes one reach other zones.)
        Affected::InZones { .. } | Affected::Qualified { .. } => false,
        Affected::Enchanted => {
            st.objects.get(&r.who.source).and_then(|o| o.attached_to) == Some(obj)
        }
        Affected::All(sel) => crate::layers::matches(
            st,
            sel,
            &chars(st, obj),
            st.object(obj),
            r.who.source,
            r.who.controller,
        ),
    }
}

/// CR 510.1a. A creature assigning no combat damage assigns none
/// even if another effect would use toughness for the amount.
fn assignment_override(
    st: &GameState,
    rules: &[Rule<'_>],
    id: ObjectId,
    c: &crate::layers::Characteristics,
) -> Option<u32> {
    use card_model::CombatAssignment as How;
    let mut amount = None;
    for r in rules {
        let CombatRule::Assignment(how) = r.rule else {
            continue;
        };
        if !rule_affects(st, r, id) {
            continue;
        }
        let toughness = c.toughness.unwrap_or(0);
        match how {
            How::NoDamage => return Some(0),
            How::ToughnessIfGreater if toughness <= c.power.unwrap_or(0) => continue,
            How::ToughnessIfVigilant if !c.has(Keyword::Vigilance) => continue,
            _ => amount = Some(toughness.max(0) as u32),
        }
    }
    amount
}

fn blocker_limits(
    st: &GameState,
    rules: &[Rule<'_>],
    id: ObjectId,
) -> Vec<card_model::BlockerLimit> {
    rules
        .iter()
        .filter_map(|r| match r.rule {
            CombatRule::BlockerLimit(limit) if rule_affects(st, r, id) => Some(*limit),
            _ => None,
        })
        .collect()
}

/// CR 701.15b–d. Combine goad actions and live static rules. Multiple
/// sources with the same controller contribute just one pair of requirements.
fn goaders(st: &GameState, rules: &[Rule<'_>], id: ObjectId) -> Vec<PlayerId> {
    let mut by = st.object(id).goaded.clone();
    for r in rules {
        let qualifies = match r.rule {
            CombatRule::Goad => true,
            CombatRule::GoadLowerPower => {
                chars(st, id).power.unwrap_or(0) < chars(st, r.who.source).power.unwrap_or(0)
            }
            CombatRule::GoadSameName => {
                // CR 201.2a. Compare present names including copy effects.
                // Two nameless permanents do not share a name.
                let source = chars(st, r.who.source);
                !source.name.is_empty() && chars(st, id).name == source.name
            }
            _ => continue,
        };
        if qualifies && !by.contains(&r.who.controller) && rule_affects(st, r, id) {
            by.push(r.who.controller);
        }
    }
    by
}

/// CR 701.15, 701.60. Include lasting goad rules and action-based
/// designations, with one visit per creature even if both apply.
pub(super) fn goaded_or_suspected(st: &GameState) -> Vec<ObjectId> {
    let rules = combat_rules(st);
    let view = crate::layers::view(st);
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            view.get(id).is_some_and(|c| c.is(CardType::Creature))
                && (st.object(*id).suspected || !goaders(st, &rules, *id).is_empty())
        })
        .collect()
}

pub(crate) fn is_goaded(st: &GameState, id: ObjectId) -> bool {
    !goaders(st, &combat_rules(st), id).is_empty()
}

pub(crate) fn is_goaded_by(st: &GameState, id: ObjectId, by: PlayerId) -> bool {
    goaders(st, &combat_rules(st), id).contains(&by)
}

pub(crate) fn show_combat_rules(st: &GameState, permanents: &mut [crate::view::ObjectView]) {
    let rules = combat_rules(st);
    if !rules.iter().any(|r| {
        matches!(
            r.rule,
            CombatRule::Assignment(_)
                | CombatRule::BlockerLimit(_)
                | CombatRule::Goad
                | CombatRule::GoadLowerPower
                | CombatRule::GoadSameName
        )
    }) {
        return;
    }
    let layered = crate::layers::view(st);
    for o in permanents {
        if let Some(c) = layered.get(&o.id)
            && c.is(CardType::Creature)
        {
            o.combat_damage_override = assignment_override(st, &rules, o.id, c);
            o.blocker_limits = blocker_limits(st, &rules, o.id);
            o.goaded = goaders(st, &rules, o.id);
        }
    }
}

/// CR 508.1c: is `creature` forbidden to attack ("can't attack")?
fn cant_attack(st: &GameState, rules: &[Rule<'_>], creature: ObjectId) -> bool {
    if st.turn.phases.land_combat && !chars(st, creature).is(CardType::Land) {
        return true;
    }
    rules.iter().any(|r| match r.rule {
        CombatRule::CantAttack => rule_affects(st, r, creature),
        // CR 107.1b, 402.3, 508.1c. A negative power never
        // exceeds a hand size, including an empty hand.
        CombatRule::CantAttackAboveHandSize => {
            rule_affects(st, r, creature)
                && chars(st, creature).power.unwrap_or(0).max(0) as usize
                    > st.zones.hands[r.who.controller.index()].len()
        }
        CombatRule::CantAttackAfterCasting => {
            rule_affects(st, r, creature)
                && !st
                    .player(crate::layers::controller_of(st, creature))
                    .cast_this_turn
                    .is_empty()
        }
        CombatRule::CantAttackAfterAttackingLastTurn => {
            rule_affects(st, r, creature)
                && st
                    .player(crate::layers::controller_of(st, creature))
                    .attackers_last_turn
                    .contains(&creature)
        }
        _ => false,
    })
}

/// CR 509.1b: is `creature` forbidden to block at all ("can't block")?
fn cant_block(st: &GameState, rules: &[Rule<'_>], creature: ObjectId) -> bool {
    chars(st, creature).has(Keyword::Decayed)
        || rules.iter().any(|r| match r.rule {
            CombatRule::CantBlock => rule_affects(st, r, creature),
            CombatRule::CantBlockIfGoaded => {
                rule_affects(st, r, creature) && !goaders(st, rules, creature).is_empty()
            }
            CombatRule::CantBlockUnlessYouControlMore(kind) => {
                rule_affects(st, r, creature)
                    && st.turn.active != r.who.controller
                    && !defender_satisfies(
                        st,
                        r,
                        st.turn.active,
                        &card_model::DefenderTest::FewerThanYou(*kind),
                    )
            }
            _ => false,
        })
}

/// CR 509.1b: may `blocker` block `attacker` (which attacks `defender`), as far as evasion
/// abilities go? (Menace counts blockers and is checked on the whole declaration.)
fn can_block(
    st: &GameState,
    rules: &[Rule<'_>],
    blocker: ObjectId,
    attacker: ObjectId,
    defender: PlayerId,
) -> bool {
    let (a, b) = (chars(st, attacker), chars(st, blocker));
    let artifact = b.is(CardType::Artifact);
    // CR 702.9b: flying — only by flying and/or reach.
    if a.has(Keyword::Flying) && !(b.has(Keyword::Flying) || b.has(Keyword::Reach)) {
        return false;
    }
    // CR 702.36b: fear — only by artifact and/or black creatures.
    if a.has(Keyword::Fear) && !(artifact || b.colors.contains(&card_model::Color::Black)) {
        return false;
    }
    // CR 702.13b: intimidate — only by artifact creatures and/or creatures that share a
    // color with it.
    if a.has(Keyword::Intimidate) && !(artifact || b.colors.iter().any(|c| a.colors.contains(c))) {
        return false;
    }
    // CR 702.28b: shadow — only by shadow, and shadow blocks only shadow.
    if a.has(Keyword::Shadow) != b.has(Keyword::Shadow) {
        return false;
    }
    // CR 702.31b: horsemanship — only by horsemanship.
    if a.has(Keyword::Horsemanship) && !b.has(Keyword::Horsemanship) {
        return false;
    }
    // CR 702.118b, 107.1b. Compare current signed powers when declaring blockers.
    // CR 701.54c. The emblem imposes the same restriction as
    // skulk but does not give the creature a keyword.
    if (a.has(Keyword::Skulk) || st.ring_bearer(a.controller) == Some(attacker))
        && b.power.unwrap_or(0) > a.power.unwrap_or(0)
    {
        return false;
    }
    // CR 702.16f: an attacking creature with protection — not by creatures with the quality.
    if !crate::protection::may_block(st, blocker, attacker) {
        return false;
    }
    // "Can't be blocked [by …]" and "can't block [creatures …]".
    for r in rules {
        let matches = |sel: &card_model::Selector, obj: ObjectId| {
            crate::layers::matches(
                st,
                sel,
                &chars(st, obj),
                st.object(obj),
                r.who.source,
                r.who.controller,
            )
        };
        let forbidden = match r.rule {
            CombatRule::CantBeBlockedIfDefenderHasCounter(kind) => {
                rule_affects(st, r, attacker) && st.player(defender).counters_of(*kind) > 0
            }
            CombatRule::CantBeBlockedIfDefenderControls { by, what, at_least } => {
                rule_affects(st, r, attacker)
                    && by.as_ref().is_none_or(|sel| matches(sel, blocker))
                    && st
                        .zones
                        .battlefield
                        .iter()
                        .filter(|&&id| {
                            crate::layers::controller_of(st, id) == defender && matches(what, id)
                        })
                        .count()
                        >= *at_least as usize
            }
            CombatRule::CantBeBlockedIf { by, test } => {
                rule_affects(st, r, attacker)
                    && crate::triggers::condition_holds(
                        st,
                        Some(test),
                        r.who.controller,
                        r.who.source,
                    )
                    && by.as_ref().is_none_or(|sel| matches(sel, blocker))
            }
            CombatRule::CantBeBlocked { by } => {
                rule_affects(st, r, attacker)
                    && r.affected_player
                        .is_none_or(|player| b.controller == player)
                    && by.as_ref().is_none_or(|sel| matches(sel, blocker))
            }
            // CR 107.1b, 509.1b. Compare signed, layered values
            // at declaration. Equal power never fails a strict test.
            CombatRule::CantBeBlockedByPower { greater } => {
                rule_affects(st, r, attacker) && {
                    let source = chars(st, r.who.source).power.unwrap_or(0);
                    let power = b.power.unwrap_or(0);
                    if *greater {
                        power > source
                    } else {
                        power < source
                    }
                }
            }
            CombatRule::CantBlockStronger => {
                rule_affects(st, r, blocker) && a.power.unwrap_or(0) > b.power.unwrap_or(0)
            }
            CombatRule::CantBlockAttackers(sel) => {
                rule_affects(st, r, blocker) && matches(sel, attacker)
            }
            CombatRule::CantBlockSource => rule_affects(st, r, blocker) && attacker == r.who.source,
            // Requirements, and restrictions on the whole declaration (D-094).
            CombatRule::CantAttack
            | CombatRule::CantBlock
            | CombatRule::CantBlockIfGoaded
            | CombatRule::AsUnblocked { .. }
            | CombatRule::AdditionalBlocks(_)
            | CombatRule::Goad
            | CombatRule::GoadLowerPower
            | CombatRule::GoadSameName
            | CombatRule::MustAttack
            | CombatRule::MustJoinAttack
            | CombatRule::MustAttackYou
            | CombatRule::MustAttackHighestLifeOpponent
            | CombatRule::MustAttackOtherPlayer
            | CombatRule::MustBlock
            | CombatRule::MustBlockSource
            | CombatRule::MustBeBlocked
            | CombatRule::MustBeBlockedByAll
            | CombatRule::CanOnlyAttackAlone
            | CombatRule::CantAttackAlone
            | CombatRule::CantBlockAlone
            | CombatRule::NearestDefender { .. }
            | CombatRule::ChosenAttackDirection
            | CombatRule::CantAttackAt { .. }
            | CombatRule::CantAttackPlaneswalkersOfType(_)
            | CombatRule::CantAttackPlayer
            | CombatRule::CantAttackPlayerOrWalkers
            | CombatRule::CantAttackYouOrYourPermanents
            | CombatRule::CantAttackPlayerOrPermanents
            | CombatRule::AttackAsThoughHaste { .. }
            | CombatRule::CanAttackWithDefender
            | CombatRule::CanAttackLastAttackersWithDefender
            | CombatRule::Assignment(_)
            | CombatRule::BlockerLimit(_)
            | CombatRule::MaxAttackingSource(_)
            | CombatRule::MaxAttackers { .. }
            | CombatRule::MaxBlockers(_)
            | CombatRule::MaxOpponentBlockers(_)
            | CombatRule::CantAttackOwner
            | CombatRule::CantAttackOwnerOrWalkers
            | CombatRule::CantAttackSource
            | CombatRule::CantRepeatPlayer
            | CombatRule::CantAttackAboveHandSize
            | CombatRule::CantAttackAfterCasting
            | CombatRule::CantAttackAfterAttackingLastTurn
            | CombatRule::CantBlockUnlessYouControlMore(_)
            | CombatRule::Conditional { .. }
            | CombatRule::AttackCounterTax { .. }
            | CombatRule::AttackTax { .. }
            | CombatRule::BlockTax(_)
            | CombatRule::AttackPhyrexian { .. } => false,
        };
        if forbidden {
            return false;
        }
    }
    // CR 702.14c: landwalk — not at all while the defending player controls such a land.
    for k in a.keywords.iter().filter(|k| k.is_landwalk()) {
        use card_model::{LandwalkTest, Supertype};
        let has_land = st.zones.battlefield.iter().any(|&id| {
            let c = chars(st, id);
            if c.controller != defender || !c.is(CardType::Land) {
                return false;
            }
            match k {
                Keyword::Landwalk(t) => c.land_types.contains(t),
                Keyword::LandwalkWith(test) => match test {
                    LandwalkTest::Nonbasic => !c.supertypes.contains(&Supertype::Basic),
                    LandwalkTest::Legendary => c.supertypes.contains(&Supertype::Legendary),
                    LandwalkTest::Artifact => c.is(CardType::Artifact),
                    LandwalkTest::Snow(kind) => {
                        c.supertypes.contains(&Supertype::Snow)
                            && kind.is_none_or(|t| c.land_types.contains(&t))
                    }
                    LandwalkTest::Desert => c.subtypes.iter().any(|s| s == "Desert"),
                },
                _ => false,
            }
        });
        if has_land {
            return false;
        }
    }
    true
}

/// CR 508.1b. Opponents in seat order, each followed by their planeswalkers
/// in timestamp order. These destinations and the rules in force are common
/// to all candidates in one declaration. Read both from the current layers
/// once per calculation, never across a state change (D-093).
fn attack_destinations(st: &GameState, ap: PlayerId) -> Vec<Destination> {
    let permanents: Vec<_> = st
        .zones
        .battlefield
        .iter()
        .copied()
        .filter_map(|id| {
            let c = chars(st, id);
            if c.is(CardType::Battle) {
                let protector = st.object(id).protector?;
                Some((protector, Destination::Battle(id)))
            } else if c.is(CardType::Planeswalker) {
                Some((c.controller, Destination::Planeswalker(id)))
            } else {
                None
            }
        })
        .collect();
    let mut destinations = Vec::new();
    for defender in st.opponents(ap) {
        destinations.push(Destination::Player(defender));
        for &(player, to) in &permanents {
            if player == defender {
                destinations.push(to);
            }
        }
    }
    destinations
}

fn attack_at(attacker: ObjectId, to: Destination) -> OptionDesc {
    match to {
        Destination::Player(defender) => OptionDesc::Attack { attacker, defender },
        Destination::Planeswalker(planeswalker) => OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        },
        Destination::Battle(battle) => OptionDesc::AttackBattle { attacker, battle },
    }
}

/// CR 508.4, 508.7. Decode an already legal choice without declaring a new attack.
pub(super) fn chosen_destination(
    st: &GameState,
    choice: &OptionDesc,
) -> (ObjectId, PlayerId, Option<ObjectId>, Option<ObjectId>) {
    match *choice {
        OptionDesc::Attack { attacker, defender } => (attacker, defender, None, None),
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        } => (
            attacker,
            crate::layers::controller_of(st, planeswalker),
            Some(planeswalker),
            None,
        ),
        OptionDesc::AttackBattle { attacker, battle } => (
            attacker,
            st.object(battle).protector.expect("protected battle"),
            None,
            Some(battle),
        ),
        _ => unreachable!("not a defender: {choice:?}"),
    }
}

pub(crate) fn attack_options(st: &GameState, ap: PlayerId, creature: ObjectId) -> Vec<OptionDesc> {
    attack_destinations(st, ap)
        .into_iter()
        .map(|to| attack_at(creature, to))
        .collect()
}

/// CR 509.1a: the creatures attacking `defender` that `blocker` may block. CR 509.1b /
/// 702.9b: evasion (flying, …) is judged here; menace, which counts blockers, on the whole
/// declaration. Never depends on the other blocks chosen (D-093).
fn block_options(
    st: &GameState,
    rules: &[Rule<'_>],
    defender: PlayerId,
    blocker: ObjectId,
) -> Vec<OptionDesc> {
    st.combat
        .as_ref()
        .expect("combat")
        .attackers
        .iter()
        .filter(|a| a.defender == defender)
        .filter(|a| can_block(st, rules, blocker, a.attacker, defender))
        .map(|a| OptionDesc::Block {
            blocker,
            attacker: a.attacker,
        })
        .collect()
}

/// One creature still to be asked about in a declaration of attackers or blockers, with the
/// options it may still take (D-093, D-094; `PlayerView::declaration`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarationAsk {
    pub creature: ObjectId,
    pub options: Vec<OptionDesc>,
    /// What each attack or block costs in generic mana, in the order of `options`
    /// (CR 508.1h, 509.1d). Empty when none costs anything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<u32>,
    /// Symbols to add to the generic amounts in the same order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phyrexian: Vec<Vec<card_model::Color>>,
}

/// A declaration in progress, as its player sees it (D-094): the rules it is judged by and
/// the answers given so far (one per creature of `rules`, in order).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InProgress {
    pub rules: Rules,
    pub answered: Vec<Answer>,
}

/// CR 508.1c–d, 701.15b (2026-11-06): the declaration of attackers' rules — each candidate's
/// choices, how many requirements each obeys, and "can't attack alone".
pub(crate) fn attack_rules(st: &GameState, ap: PlayerId, candidates: &[ObjectId]) -> Rules {
    attack_rules_with_payment(st, ap, candidates, true)
}

fn attack_rules_with_payment(
    st: &GameState,
    ap: PlayerId,
    candidates: &[ObjectId],
    check_payment: bool,
) -> Rules {
    let rules = combat_rules(st);
    let destinations = attack_destinations(st, ap);
    // CR 508.1b–d. Include every opponent, even when some attacks
    // will be forbidden or taxed. A planeswalker or battle cannot
    // satisfy a requirement to attack a player.
    let highest_life = destinations
        .iter()
        .filter_map(|dest| match dest {
            Destination::Player(p) => Some(st.player(*p).life),
            _ => None,
        })
        .max();
    let creatures = candidates
        .iter()
        .map(|&c| {
            let mut duties = Vec::new();
            let mut each = 0;
            let mut alone = false;
            let current = chars(st, c);
            let mut ignore_defender=!current.has(Keyword::Defender);
            let mut unrestricted = !st.object(c).summoning_sick || current.has(Keyword::Haste);
            let mut permissions = Vec::new();
            let mut against_last_attackers=false;
            for r in &rules {
                if !rule_affects(st, r, c) {
                    continue;
                }
                match r.rule {
                    CombatRule::AttackAsThoughHaste { opponents_only:false }=>unrestricted=true,
                    CombatRule::AttackAsThoughHaste { opponents_only:true }=>permissions.push(r.who.controller),
                    CombatRule::CanAttackWithDefender=>ignore_defender=true,
                    CombatRule::CanAttackLastAttackersWithDefender=>against_last_attackers=true,
                    CombatRule::MustAttack => {
                        each += 1;
                        duties.push(Duty::AttacksIfAble {
                            source: r.who.source,
                        });
                    }
                    CombatRule::MustAttackYou => duties.push(Duty::AttacksPlayerIfAble {
                        player: r.who.controller,
                    }),
                    CombatRule::MustAttackHighestLifeOpponent => {
                        duties.push(Duty::AttacksHighestLifeOpponentIfAble {
                            source: r.who.source,
                        })
                    }
                    CombatRule::MustAttackOtherPlayer => {
                        duties.push(Duty::AttacksOtherPlayerIfAble {
                            other_than: r.who.controller,
                        })
                    }
                    CombatRule::CanOnlyAttackAlone => duties.push(Duty::CanOnlyAttackAlone{
                        source:r.who.source,
                    }),
                    CombatRule::CantAttackAlone => {
                        alone = true;
                        duties.push(Duty::CantAttackAlone {
                            source: r.who.source,
                        });
                    }
                    _ => {}
                }
            }
            // CR 701.15b–c: each goading player — "attacks if able", and "attacks a player
            // other than that player if able".
            let goaders = goaders(st, &rules, c);
            for &by in &goaders {
                each += 1;
                duties.push(Duty::Goaded { by });
            }
            // CR 508.1d, 702.141a. These apply in every combat
            // this turn. Attacking a planeswalker doesn't count.
            let assigned = st.attack_this_turn.get(&c).map_or(&[][..], Vec::as_slice);
            let this_combat = st.turn.attack_this_combat.get(&c).map_or(&[][..], Vec::as_slice);
            for &player in assigned.iter().chain(this_combat) {
                duties.push(Duty::AttacksPlayerIfAble { player });
            }
            let choices = destinations
                .iter()
                // D-1827. Independent permissions combine by union.
                // A battle's protector does not make it an opponent
                // or a planeswalker (CR 508.1b, 609.4).
                .filter(|&&to| unrestricted || match to {
                    Destination::Battle(_) => false,
                    Destination::Player(player) => permissions.iter().any(|&by|by!=player),
                    Destination::Planeswalker(id) => {
                        let player=crate::layers::controller_of(st,id);
                        permissions.iter().any(|&by|by!=player)
                    }
                })
                .map(|&to| attack_at(c, to))
                // CR 508.1b–d. Never count forbidden choices toward
                // the greatest achievable number of requirements.
                .filter(|option|ignore_defender || (against_last_attackers && matches!(option,OptionDesc::Attack {defender,..} if st.player(*defender).players_attacked_last_turn.contains(&ap))))
                .filter(|option| !forbidden_attack(st, &rules, c, option))
                .map(|option| {
                    let other = match option {
                        OptionDesc::Attack { defender, .. } => {
                            // CR 508.1d. Each matching requirement counts, even
                            // from a player who also goaded this creature.
                            duties
                                .iter()
                                .filter(|d| match d {
                                    Duty::Goaded { by }
                                    | Duty::AttacksOtherPlayerIfAble { other_than: by } => {
                                        *by != defender
                                    }
                                    Duty::AttacksHighestLifeOpponentIfAble { .. } => {
                                        Some(st.player(defender).life) == highest_life
                                    }
                                    Duty::AttacksPlayerIfAble { player } => *player == defender,
                                    _ => false,
                                })
                                .count() as u32
                        }
                        _ => 0,
                    };
                    let (cost, phyrexian) = attack_cost(st, &rules, c, &option);
                    Choice {
                        cost,
                        phyrexian,
                        option,
                        obeys: each + other,
                    }
                })
                .collect();
            Creature {
                creature: c,
                choices,
                alone,
                duties,
                mana: 0,
            }
        })
        .collect();
    // CR 802.3a. Multiple restrictions applying to the same
    // group impose the smallest maximum, never a cumulative fee.
    let mut limits: Vec<Limit> = Vec::new();
    for r in &rules {
        let (defender, planeswalker, max) = match *r.rule {
            CombatRule::MaxAttackers { max, you } => (you.then_some(r.who.controller), None, max),
            CombatRule::MaxAttackingSource(max) => (None, Some(r.who.source), max),
            _ => continue,
        };
        if let Some(limit) = limits
            .iter_mut()
            .find(|l| l.defender == defender && l.planeswalker == planeswalker)
        {
            limit.max = limit.max.min(max);
        } else {
            limits.push(Limit {
                defender,
                planeswalker,
                max,
            });
        }
    }
    let together: Vec<_> = rules
        .iter()
        .filter(|r| matches!(r.rule, CombatRule::MustJoinAttack) && r.who.controller != ap)
        .map(|r| r.who.source)
        .collect();
    let mut rules = Rules {
        kind: Kind::Attackers,
        limits,
        creatures,
        attackers: Vec::new(),
        budget: 0,
        prices: None,
    };
    if !together.is_empty() {
        // CR 508.1d. The declaration with no attackers does not
        // turn the requirement on. Compute it before adding the
        // per-attacker duties. No requirement forces a payment.
        let may_stay_home = rules.best(&[]) == Some(0);
        for c in &mut rules.creatures {
            c.duties
                .extend(together.iter().map(|&source| Duty::JoinAttack {
                    source,
                    may_stay_home,
                }));
            for choice in &mut c.choices {
                choice.obeys += together.len() as u32;
            }
        }
    }
    if !check_payment {
        // D-1774. A different chooser has no access to the
        // active player's private payment options.
        rules.budget = u32::MAX;
        return rules;
    }
    rules.budget = budget(st, ap, &rules);
    if rules
        .creatures
        .iter()
        .flat_map(|c| &c.choices)
        .any(|x| !x.phyrexian.is_empty())
    {
        rules.prices = prices::prices(st, ap, &rules);
        return rules;
    }
    // CR 508.1f: a chosen attacker without vigilance is tapped before the cost is paid
    // (508.1i–j) — it can't tap for mana then. What each such creature with a mana ability
    // would take away from what the player can pay (D-099).
    if rules.budget > 0 {
        for i in 0..rules.creatures.len() {
            let c = rules.creatures[i].creature;
            if !chars(st, c).has(Keyword::Vigilance) && taps_for_mana(st, c) {
                let mut without = st.clone();
                without.object_mut(c).tapped = true;
                without.generation += 1;
                without.layer_cache.invalidate();
                rules.creatures[i].mana = rules.budget.saturating_sub(budget(&without, ap, &rules));
            }
        }
    }
    rules
}

/// Has `creature` a mana ability with {T} in its cost (CR 605.1a)?
fn taps_for_mana(st: &GameState, creature: ObjectId) -> bool {
    // CR 305.6: a land creature with a basic land type has "{T}: Add [mana]" (a Forest an
    // effect made a creature) — no `AbilityDef` of its own (D-111, found by a soak).
    let c = chars(st, creature);
    if c.is(card_model::CardType::Land) && !c.land_abilities_lost && !c.land_types.is_empty() {
        return true;
    }
    crate::layers::abilities(st, creature)
        .into_iter()
        .any(|(_, a)| matches!(a, AbilityDef::Mana { cost, .. } if cost.tap))
}

/// CR 508.1b, 508.5. Does this attack fall under the named
/// destination? If so, who defends against this specific creature?
fn defending_player(
    st: &GameState,
    on: card_model::Taxed,
    you: PlayerId,
    option: &OptionDesc,
) -> Option<PlayerId> {
    use card_model::Taxed;
    // CR 310.9d. A tax for attacking a player or their planeswalkers
    // doesn't apply to a battle. A general attack tax still does.
    if let OptionDesc::AttackBattle { battle, .. } = *option {
        return if matches!(on, Taxed::Anyone) {
            st.object(battle).protector
        } else {
            None
        };
    }
    let (defender, walker) = match *option {
        OptionDesc::Attack { defender, .. } => (defender, false),
        OptionDesc::AttackPlaneswalker { planeswalker, .. } => {
            (crate::layers::controller_of(st, planeswalker), true)
        }
        _ => return None,
    };
    match on {
        Taxed::Anyone => Some(defender),
        Taxed::You if walker => None,
        Taxed::YourPlaneswalkers if !walker => None,
        _ => (defender == you).then_some(defender),
    }
}

fn defender_satisfies(
    st: &GameState,
    r: &Rule<'_>,
    defender: PlayerId,
    test: &card_model::DefenderTest,
) -> bool {
    use card_model::DefenderTest;
    match test {
        DefenderTest::Controls { what, present } => {
            st.zones.battlefield.iter().any(|&id| {
                let c = chars(st, id);
                c.controller == defender
                    && crate::layers::matches(
                        st,
                        what,
                        &c,
                        st.object(id),
                        r.who.source,
                        r.who.controller,
                    )
            }) == *present
        }
        DefenderTest::Poisoned => {
            st.player(defender)
                .counters_of(card_model::CounterKind::POISON)
                > 0
        }
        DefenderTest::Monarch => st.monarch == Some(defender),
        DefenderTest::GraveyardAtLeast(n) => {
            st.zones.graveyards[defender.index()].len() >= *n as usize
        }
        DefenderTest::FewerThanYou(kind) => {
            let count = |player| {
                st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| {
                        let c = chars(st, id);
                        c.controller == player && c.is(*kind)
                    })
                    .count()
            };
            count(defender) < count(r.who.controller)
        }
    }
}

fn forbidden_attack(
    st: &GameState,
    rules: &[Rule<'_>],
    creature: ObjectId,
    option: &OptionDesc,
) -> bool {
    rules.iter().any(|r| {
        let direction = match r.rule {
            CombatRule::NearestDefender { right } => Some(*right),
            CombatRule::ChosenAttackDirection => {
                // CR 607.2d, 707.2. A copy acquired without entering
                // has no linked choice, so it adds no restriction.
                let Some(card_model::Chosen::Word(choice)) =
                    st.object(r.who.source).chosen(card_model::ChoiceOf::direction())
                else {
                    return false;
                };
                Some(choice.second)
            }
            _ => None,
        };
        if let Some(right) = direction {
            let defender = match *option {
                OptionDesc::Attack { defender, .. } => defender,
                OptionDesc::AttackPlaneswalker { planeswalker, .. } => {
                    crate::layers::controller_of(st, planeswalker)
                }
                // Battles aren't players or planeswalkers, even when
                // protected by the nearest opponent (CR 508.1b).
                OptionDesc::AttackBattle { .. } => return true,
                _ => return false,
            };
            let order = st.turn_order_from(st.turn.active);
            let nearest = if right { order.last() } else { order.get(1) };
            return nearest != Some(&defender);
        }
        if let CombatRule::CantAttackPlaneswalkersOfType(kind)=r.rule{
            return matches!(option,OptionDesc::AttackPlaneswalker{planeswalker,..}
                if crate::layers::controller_of(st,*planeswalker)==r.who.controller
                && chars(st,*planeswalker).has_subtype(kind))
                && Some(crate::layers::controller_of(st,creature))==r.affected_player
                && rule_affects(st,r,creature);
        }
        if matches!(r.rule, CombatRule::CantAttackPlayer) {
            return matches!(option,OptionDesc::Attack{defender,..} if Some(*defender)==r.affected_player)
                && rule_affects(st,r,creature);
        }
        if matches!(r.rule, CombatRule::CantAttackPlayerOrWalkers) {
            let against=match *option {
                OptionDesc::Attack{defender,..}=>defender,
                OptionDesc::AttackPlaneswalker{planeswalker,..}=>crate::layers::controller_of(st,planeswalker),
                _=>return false,
            };
            return Some(against)==r.affected_player && rule_affects(st,r,creature);
        }
        if matches!(r.rule, CombatRule::CantAttackPlayerOrPermanents | CombatRule::CantAttackYouOrYourPermanents) {
            let protected=if matches!(r.rule,CombatRule::CantAttackYouOrYourPermanents) {
                Some(r.who.controller)
            } else {r.affected_player};
            // CR 310.9. A battle's controller can differ from
            // the player who protects it.
            let against = match *option {
                OptionDesc::Attack{defender,..}=>defender,
                OptionDesc::AttackPlaneswalker{planeswalker:id,..} | OptionDesc::AttackBattle{battle:id,..}=>crate::layers::controller_of(st,id),
                _=>return false,
            };
            return Some(against)==protected && rule_affects(st,r,creature);
        }
        if matches!(r.rule, CombatRule::CantAttackSource) {
            return matches!(option,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==r.who.source)
                &&rule_affects(st,r,creature);
        }
        if matches!(r.rule, CombatRule::CantAttackOwner|CombatRule::CantAttackOwnerOrWalkers){
            let owner=st.object(creature).owner;
            let prohibited=match option{
                OptionDesc::Attack{defender,..}=>*defender==owner,
                OptionDesc::AttackPlaneswalker{planeswalker,..}=>matches!(r.rule,CombatRule::CantAttackOwnerOrWalkers)
                    && crate::layers::controller_of(st,*planeswalker)==owner,
                _=>false,
            };
            return prohibited &&rule_affects(st,r,creature);
        }
        if matches!(r.rule, CombatRule::CantRepeatPlayer) {
            return matches!(option,OptionDesc::Attack {defender,..}
                if st.player(*defender).attacked_by_this_turn.contains(&r.who.source))
                && rule_affects(st, r, creature);
        }
        let CombatRule::CantAttackAt { on, unless } = r.rule else {
            return false;
        };
        defending_player(st, *on, r.who.controller, option).is_some_and(|defender| {
            r.affected_player.is_none_or(|player|crate::layers::controller_of(st,creature)==player)
                && rule_affects(st, r, creature)
                && !unless
                    .as_ref()
                    .is_some_and(|test| defender_satisfies(st, r, defender, test))
        })
    })
}

/// CR 508.1d,h. Check each tax on the proposed destination.
fn attack_cost(
    st: &GameState,
    rules: &[Rule<'_>],
    creature: ObjectId,
    option: &OptionDesc,
) -> (u32, Vec<card_model::Color>) {
    let mut generic = 0u32;
    let mut symbols = Vec::new();
    for r in rules {
        let (CombatRule::AttackTax { on, .. }
        | CombatRule::AttackCounterTax { on }
        | CombatRule::AttackPhyrexian { on, .. }) = r.rule
        else {
            continue;
        };
        let you = r.who.controller;
        if !rule_affects(st, r, creature) || defending_player(st, *on, you, option).is_none() {
            continue;
        }
        match r.rule {
            CombatRule::AttackTax { amount, .. } => {
                generic = generic.saturating_add(crate::layers::count_amount(
                    st,
                    amount,
                    r.who.source,
                    you,
                ))
            }
            CombatRule::AttackCounterTax { .. } => {
                generic = generic.saturating_add(crate::layers::count_amount(
                    st,
                    &card_model::Amount::AllCountersOnThis,
                    creature,
                    you,
                ))
            }
            CombatRule::AttackPhyrexian { color, .. } => symbols.push(*color),
            _ => unreachable!(),
        }
    }
    (generic, symbols)
}

/// CR 508.1i–j, 118.3: the most generic mana `ap` could pay now (mana abilities included,
/// D-066's planner) — 0 if nothing in the declaration costs anything. Paying {n} is possible
/// for every n up to the most, so it is found by doubling, then halving (at most 4,096).
fn budget(st: &GameState, ap: PlayerId, rules: &Rules) -> u32 {
    let most: u32 = rules
        .creatures
        .iter()
        .map(|c| c.choices.iter().map(|x| x.cost).max().unwrap_or(0))
        .fold(0, u32::saturating_add);
    if most == 0 {
        return 0;
    }
    let source = rules.creatures[0].creature;
    let payable = |n: u32| n == 0 || super::cast::can_pay(st, ap, source, &generic(n));
    let (mut lo, mut hi) = (0, most);
    while payable(hi) {
        if hi >= 4096 {
            return hi;
        }
        lo = hi;
        hi *= 2;
    }
    // payable(lo), not payable(hi).
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if payable(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// A cost of {n}.
fn generic(n: u32) -> card_model::Cost {
    card_model::Cost {
        mana: Some(card_model::ManaCost {
            symbols: vec![card_model::ManaSymbol::Generic(n)],
        }),
        ..Default::default()
    }
}

/// CR 509.1d. All supported block prices apply equally to every blocker.
fn block_cost(rules: &[Rule<'_>]) -> u32 {
    rules
        .iter()
        .filter_map(|r| match r.rule {
            CombatRule::BlockTax(n) => Some(*n),
            _ => None,
        })
        .fold(0, u32::saturating_add)
}

/// CR 508.1k, 509.1g. A mana ability can sacrifice a chosen creature.
fn still_controlled(st: &GameState, id: ObjectId, player: PlayerId) -> bool {
    st.still_there(id) && crate::layers::controller_of(st, id) == player
}

/// CR 509.1b–c (2026-11-06): `defender`'s declaration of blockers — the candidates that may
/// block something (the others are never asked), how many requirements each block obeys, and
/// each attacker's menace and "must be blocked".
pub(crate) fn block_rules(st: &GameState, defender: PlayerId, candidates: &[ObjectId]) -> Rules {
    let rules = combat_rules(st);
    let cost = block_cost(&rules);
    let creatures = if rules.iter().any(|r| {
        matches!(
            r.rule,
            CombatRule::BlockerLimit(card_model::BlockerLimit::All)
        )
    }) {
        creatures_controlled_by(st, defender).len()
    } else {
        0
    };
    let attackers: Vec<Attacker> = st
        .combat
        .as_ref()
        .map(|c| c.attackers.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|a| a.defender == defender)
        .map(|a| {
            let limits = blocker_limits(st, &rules, a.attacker);
            let (min_blockers, max_blockers) = card_model::BlockerLimit::bounds(&limits, creatures);
            Attacker {
                attacker: a.attacker,
                min_blockers,
                max_blockers,
                menace: chars(st, a.attacker).has(Keyword::Menace),
                must_be_blocked: rules
                    .iter()
                    .filter(|r| {
                        matches!(r.rule, CombatRule::MustBeBlocked)
                            && rule_affects(st, r, a.attacker)
                    })
                    .count() as u32,
            }
        })
        .collect();
    let creatures = candidates
        .iter()
        .filter_map(|&b| {
            let options = block_options(st, &rules, defender, b);
            if options.is_empty() {
                return None;
            }
            let mut slots = 1usize;
            for r in &rules {
                if let CombatRule::AdditionalBlocks(n) = r.rule
                    && rule_affects(st, r, b)
                {
                    slots = slots
                        .saturating_add(n.map_or(options.len(), |n| n as usize))
                        .min(options.len());
                }
            }
            let mut duties = Vec::new();
            let mut each = 0;
            let mut alone = false;
            for r in &rules {
                if matches!(r.rule, CombatRule::CantBlockAlone) && rule_affects(st, r, b) {
                    alone = true;
                    duties.push(Duty::CantBlockAlone {
                        source: r.who.source,
                    });
                }
                if matches!(r.rule, CombatRule::MustBlock) && rule_affects(st, r, b) {
                    each += 1;
                    duties.push(Duty::BlocksIfAble {
                        source: r.who.source,
                    });
                }
            }
            let choices = options
                .into_iter()
                .map(|option| {
                    let OptionDesc::Block { attacker, .. } = option else {
                        unreachable!("block options")
                    };
                    let mut obeys = each;
                    // D-688. Score only a legal pair. A change of source
                    // does not change which attacker must be blocked.
                    for r in &st.block_requirements {
                        if r.blocker == b && r.attacker == attacker {
                            obeys += 1;
                            let d = Duty::BlocksAttackerIfAble {
                                attacker,
                                source: r.source,
                            };
                            if !duties.contains(&d) {
                                duties.push(d);
                            }
                        }
                    }
                    for r in &rules {
                        let this = match r.rule {
                            // "Blocks this creature if able".
                            CombatRule::MustBlockSource => {
                                r.who.source == attacker && rule_affects(st, r, b)
                            }
                            // The attacker's "all creatures able to block it do so".
                            CombatRule::MustBeBlockedByAll => rule_affects(st, r, attacker),
                            _ => false,
                        };
                        if this {
                            obeys += 1;
                            let d = Duty::BlocksAttackerIfAble {
                                attacker,
                                source: r.who.source,
                            };
                            if !duties.contains(&d) {
                                duties.push(d);
                            }
                        }
                    }
                    Choice {
                        option,
                        obeys,
                        cost,
                        phyrexian: Vec::new(),
                    }
                })
                .collect();
            Some(core::iter::repeat_n(
                Creature {
                    creature: b,
                    choices,
                    alone,
                    duties,
                    mana: 0,
                },
                slots,
            ))
        })
        .flatten()
        .collect();
    // CR 802.4b. Ignore blocking creatures of other players.
    let limits = rules
        .iter()
        .filter_map(|r| match *r.rule {
            CombatRule::MaxBlockers(max) => Some(max),
            CombatRule::MaxOpponentBlockers(max) if r.who.controller != defender => Some(max),
            _ => None,
        })
        .min()
        .map(|max| Limit {
            defender: None,
            planeswalker: None,
            max,
        })
        .into_iter()
        .collect();
    let mut rules = Rules {
        kind: Kind::Blockers,
        limits,
        creatures,
        attackers,
        budget: 0,
        prices: None,
    };
    if cost > 0 {
        // Another player may propose blocks but can't probe the
        // defender's mana sources or commit a payment for them.
        rules.budget = if crate::players::chooses_blocks(st, defender) == defender {
            budget(st, defender, &rules)
        } else {
            u32::MAX
        };
    }
    rules
}

/// The answer given for `creature` (one of `rules`), from what the frame chose.
fn answer_of(rules: &Rules, i: usize, picked: Option<&OptionDesc>) -> Answer {
    let picked = picked?;
    rules.creatures[i]
        .choices
        .iter()
        .position(|c| c.option == *picked)
}

/// The declaration in progress, if the top frame is one: its rules and the answers so far.
pub(crate) fn in_progress(st: &GameState) -> Option<InProgress> {
    match st.frames.last() {
        Some(Frame::DeclareAttackers(f)) if !f.paid && f.selection.is_none() => {
            let rules = attack_rules(st, st.turn.active, &f.candidates);
            let answered = f.answers(&rules);
            Some(InProgress { rules, answered })
        }
        Some(Frame::DeclareBlockers(f)) => {
            let &defender = f.defenders.get(f.defender_idx)?;
            let rules = block_rules(st, defender, &f.candidates);
            let answered = f.answers(&rules);
            Some(InProgress { rules, answered })
        }
        _ => None,
    }
}

/// What creature `i` of a declaration may answer now (D-094): the choices (and "no") that
/// still lead to a legal declaration.
fn offered(p: &InProgress, i: usize) -> (Vec<OptionDesc>, bool) {
    let legal = if i == p.answered.len() {
        p.rules
            .legal_next(&p.answered)
            .expect("current declaration slot")
    } else {
        let fixed: Vec<_> = p.answered.iter().copied().map(Some).collect();
        p.rules.legal(&fixed, i)
    };
    let options = p.rules.creatures[i]
        .choices
        .iter()
        .zip(&legal.choices)
        .filter(|(_, ok)| **ok)
        .map(|(c, _)| c.option.clone())
        .collect();
    (options, legal.none)
}

/// The rest of the declaration in progress (D-093, D-094): every creature still to be asked
/// about, the one asked now first, in order, each with the options it may still take given
/// the answers so far — each part of at least one legal declaration agreeing with them. A
/// later creature's options when it is asked are these or fewer (the answers in between can
/// narrow them, never widen them).
pub(crate) fn declaration_preview(st: &GameState) -> Vec<DeclarationAsk> {
    let Some(p) = in_progress(st) else {
        return Vec::new();
    };
    // A creature with nothing it may still do won't be asked (options only narrow).
    (p.answered.len()..p.rules.creatures.len())
        .map(|i| {
            let c = &p.rules.creatures[i];
            let options = offered(&p, i).0;
            let costs: Vec<u32> = options
                .iter()
                .map(|o| {
                    c.choices
                        .iter()
                        .find(|x| x.option == *o)
                        .map_or(0, |x| x.cost)
                })
                .collect();
            let phyrexian = if c.choices.iter().any(|x| !x.phyrexian.is_empty()) {
                options
                    .iter()
                    .map(|o| {
                        c.choices
                            .iter()
                            .find(|x| x.option == *o)
                            .map(|x| x.phyrexian.clone())
                            .unwrap_or_default()
                    })
                    .collect()
            } else {
                Vec::new()
            };
            DeclarationAsk {
                phyrexian,
                creature: c.creature,
                options,
                costs: if costs.iter().any(|n| *n > 0) {
                    costs
                } else {
                    Vec::new()
                },
            }
        })
        .filter(|a| !a.options.is_empty())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclareAttackersFrame {
    pub candidates: Vec<ObjectId>,
    pub next: usize,
    /// Each attacker and its defending player (CR 508.5).
    pub chosen: Vec<(ObjectId, PlayerId)>,
    /// The attackers among `chosen` that attack a planeswalker, and which (CR 508.1b).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planeswalkers: Vec<(ObjectId, ObjectId)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub battles: Vec<(ObjectId, ObjectId)>,
    /// CR 508.1f–j. The chosen attackers have been tapped and
    /// payment has begun. Don't tap again after a suspension.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub paid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payment: Option<alloc::boxed::Box<AttackPayment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selection: Option<alloc::boxed::Box<AttackSelection>>,
    /// D-2036. Requirements must survive a payment that removes a source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    required: Vec<ObjectId>,
}

/// CR 508.1a–b. A partial group has no assigned destinations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct AttackSelection {
    chooser: PlayerId,
    group: Vec<bool>,
    declined: Vec<Vec<bool>>,
}

impl AttackSelection {
    /// Test a partial membership proposal without enumerating all
    /// subsets. Split a feasible prefix only where it overlaps a group
    /// already refused. A free declaration always remains available.
    fn can_select(&self, rules: &Rules, yes: bool) -> bool {
        let mut prefix = self.group.clone();
        prefix.push(yes);
        let mut todo = vec![prefix];
        while let Some(mut p) = todo.pop() {
            if !rules.attack_group_possible(&p, &[], true) {
                continue;
            }
            if !self.declined.iter().any(|v| v.starts_with(&p)) {
                return true;
            }
            if p.len() < rules.creatures.len() {
                p.push(false);
                todo.push(p.clone());
                *p.last_mut().unwrap() = true;
                todo.push(p);
            }
        }
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct AttackPayment {
    tax: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    phyrexian: Vec<card_model::Color>,
    /// CR 701.43d. Keep each ability distinct, even on the same attacker.
    exert: Vec<(ObjectId, card_model::AbilityId, bool)>,
    next: usize,
}

impl DeclareAttackersFrame {
    /// D-1774. Only public prices accompany the proposed creatures.
    pub(crate) fn proposed_attackers(&self, st: &GameState) -> Vec<DeclarationAsk> {
        let Some(selection) = &self.selection else {
            return Vec::new();
        };
        let rules = attack_rules_with_payment(st, st.turn.active, &self.candidates, false);
        rules
            .creatures
            .into_iter()
            .zip(&selection.group)
            .filter(|(_, selected)| **selected)
            .map(|(c, _)| DeclarationAsk {
                creature: c.creature,
                costs: c.choices.iter().map(|x| x.cost).collect(),
                phyrexian: c.choices.iter().map(|x| x.phyrexian.clone()).collect(),
                options: c.choices.into_iter().map(|x| x.option).collect(),
            })
            .collect()
    }

    /// The answers given so far, one per creature asked (D-094).
    fn answers(&self, rules: &Rules) -> Vec<Answer> {
        (0..self.next.min(self.candidates.len()))
            .map(|i| {
                let c = self.candidates[i];
                let picked = self.chosen.iter().find(|(a, _)| *a == c).map(|&(a, d)| {
                    if let Some(&(_, battle)) = self.battles.iter().find(|(x, _)| *x == a) {
                        return OptionDesc::AttackBattle {
                            attacker: a,
                            battle,
                        };
                    }
                    match self.planeswalkers.iter().find(|(x, _)| *x == a) {
                        Some(&(_, planeswalker)) => OptionDesc::AttackPlaneswalker {
                            attacker: a,
                            planeswalker,
                        },
                        None => OptionDesc::Attack {
                            attacker: a,
                            defender: d,
                        },
                    }
                });
                answer_of(rules, i, picked.as_ref())
            })
            .collect()
    }

    pub(crate) fn new(st: &GameState) -> Self {
        // CR 508.1a: untapped, and either haste or controlled continuously since the turn
        // began (CR 302.6, 702.10b).
        let rules = combat_rules(st);
        let candidates = creatures_controlled_by(st, st.turn.active)
            .into_iter()
            .filter(|&id| {
                let o = st.object(id);
                let c = chars(st, id);
                // CR 702.3b: a creature with defender can't attack. One already attacking
                // (put onto the battlefield attacking in the beginning of combat step, CR
                // 508.4) is not declared again.
                !o.tapped
                    && !st
                        .combat
                        .as_ref()
                        .is_some_and(|c| c.attackers.iter().any(|a| a.attacker == id))
                    && (!o.summoning_sick || c.has(Keyword::Haste)
                        || rules.iter().any(|r| matches!(r.rule,CombatRule::AttackAsThoughHaste{..}) && rule_affects(st,r,id)))
                    // CR 609.4. Only the restriction intrinsic to
                    // defender is ignored. Other prohibitions survive.
                    && (!c.has(Keyword::Defender)
                        || rules.iter().any(|r| matches!(r.rule, CombatRule::CanAttackWithDefender|CombatRule::CanAttackLastAttackersWithDefender)
                            && rule_affects(st, r, id)))
                    && !cant_attack(st, &rules, id)
            })
            .collect();
        let chooser = crate::players::chooses_attackers(st);
        DeclareAttackersFrame {
            candidates,
            required: Vec::new(),
            selection: (chooser != st.turn.active).then(|| {
                alloc::boxed::Box::new(AttackSelection {
                    chooser,
                    group: Vec::new(),
                    declined: Vec::new(),
                })
            }),
            next: 0,
            chosen: Vec::new(),
            planeswalkers: Vec::new(),
            battles: Vec::new(),
            paid: false,
            payment: None,
        }
    }

    pub(crate) fn run(mut self, st: &mut GameState, mut input: Option<Input>) -> Flow {
        let ap = st.turn.active;
        if !self.paid
            && let Some(selection) = &mut self.selection
        {
            if let Some(inp) = &input {
                if matches!(inp.decision.kind, ChoiceKind::ChooseAttacker { .. }) {
                    selection
                        .group
                        .push(matches!(inp.picked_one(), Some(OptionDesc::Accept)));
                    input = None;
                } else if matches!(inp.picked_one(), Some(OptionDesc::Decline)) {
                    // CR 508.1d. A refusal happens before the first
                    // destination and before tapping or paying costs.
                    debug_assert!(self.chosen.is_empty());
                    selection
                        .declined
                        .push(core::mem::take(&mut selection.group));
                    self.next = 0;
                    input = None;
                }
            }
            if selection.group.len() < self.candidates.len() {
                let rules = attack_rules_with_payment(st, ap, &self.candidates, false);
                while let Some(&creature) = self.candidates.get(selection.group.len()) {
                    let yes = selection.can_select(&rules, true);
                    let no = selection.can_select(&rules, false);
                    if yes && no {
                        let chooser = selection.chooser;
                        return Flow::ask_one(
                            Frame::DeclareAttackers(self),
                            chooser,
                            ChoiceKind::ChooseAttacker { creature },
                            vec![OptionDesc::Accept, OptionDesc::Decline],
                        );
                    }
                    debug_assert!(yes || no);
                    selection.group.push(yes);
                }
            }
        }
        if let (Some(payment), Some(inp)) = (&mut self.payment, &input) {
            payment.exert[payment.next].2 = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            payment.next += 1;
        } else if let Some(inp) = input {
            match inp.picked_one().cloned() {
                Some(OptionDesc::Attack { attacker, defender }) => {
                    self.chosen.push((attacker, defender))
                }
                Some(OptionDesc::AttackBattle { attacker, battle }) => {
                    let defender = st.object(battle).protector.expect("attackable battle");
                    self.chosen.push((attacker, defender));
                    self.battles.push((attacker, battle));
                }
                Some(OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker,
                }) => {
                    let defender = crate::layers::controller_of(st, planeswalker);
                    self.chosen.push((attacker, defender));
                    self.planeswalkers.push((attacker, planeswalker));
                }
                _ => {}
            }
            self.next += 1;
        }
        while self.next < self.candidates.len() {
            if let Some(selection) = &self.selection {
                if !selection.group[self.next] {
                    self.next += 1;
                    continue;
                }
                let rules = attack_rules(st, ap, &self.candidates);
                let mut answers = self.answers(&rules);
                let attacker = self.candidates[self.next];
                let mut options = Vec::new();
                for (i, choice) in rules.creatures[self.next].choices.iter().enumerate() {
                    answers.push(Some(i));
                    if rules.attack_group_possible(&selection.group, &answers, true) {
                        options.push(choice.option.clone());
                    }
                    answers.pop();
                }
                // CR 508.1d. Decline the whole proposal only if no
                // set of destinations avoids paying. Once the active
                // player chooses a destination they commit to finishing.
                if self.chosen.is_empty()
                    && !rules.attack_group_possible(&selection.group, &[], false)
                {
                    options.push(OptionDesc::Decline);
                }
                debug_assert!(!options.is_empty());
                return Flow::ask_one(
                    Frame::DeclareAttackers(self),
                    ap,
                    ChoiceKind::AttackDestination { attacker },
                    options,
                );
            }
            // CR 508.1c–d (D-094): only answers that still lead to a legal declaration.
            let rules = attack_rules(st, ap, &self.candidates);
            let p = InProgress {
                answered: self.answers(&rules),
                rules,
            };
            let (options, none) = offered(&p, self.next);
            // Nothing it may do but stay home: not asked.
            if options.is_empty() {
                self.next += 1;
                continue;
            }
            return Flow::ask(
                Frame::DeclareAttackers(self),
                ap,
                ChoiceKind::DeclareAttackers,
                Primitive::PickN {
                    min: usize::from(!none),
                    max: 1,
                },
                options,
            );
        }
        // CR 508.1c–d: legal by construction (every answer offered led to a legal
        // declaration). No banding (508.1e). Done once (`paid`), not again after the payment.
        if !self.paid {
            self.paid = true;
            let rules = attack_rules(st, ap, &self.candidates);
            let answers = self.answers(&rules);
            let mut total = 0u32;
            let mut phyrexian = Vec::new();
            for (c, a) in rules.creatures.iter().zip(&answers) {
                if let Some(k) = a {
                    // CR 508.1d. Count an applicable requirement even
                    // when obeying another one determined the destination.
                    if c.duties.iter().any(|d| {
                        matches!(
                            d,
                            Duty::AttacksIfAble { .. }
                                | Duty::Goaded { .. }
                                | Duty::AttacksPlayerIfAble { .. }
                                | Duty::AttacksHighestLifeOpponentIfAble { .. }
                                | Duty::AttacksOtherPlayerIfAble { .. }
                                | Duty::JoinAttack { .. }
                        )
                    }) {
                        self.required.push(c.creature);
                    }
                    total = total.saturating_add(c.choices[*k].cost);
                    phyrexian.extend_from_slice(&c.choices[*k].phyrexian);
                }
            }
            // CR 508.1f: tap the chosen creatures (CR 702.20b: unless they have vigilance) —
            // before the cost to attack is determined and paid.
            let objects: Vec<_> = self
                .chosen
                .iter()
                .map(|&(attacker, _)| attacker)
                .filter(|&id| !chars(st, id).has(Keyword::Vigilance))
                .collect();
            if !objects.is_empty() {
                execute(
                    st,
                    GameAction::TapTogether {
                        objects,
                        cause: crate::events::TapCause::Attack,
                    },
                );
            }
            // CR 508.1g. Only declarations have optional attack costs.
            let mut exert = Vec::new();
            for &(attacker, _) in &self.chosen {
                for (ability, def) in crate::layers::abilities(st, attacker) {
                    if let AbilityDef::Exert { first_only, .. } = def
                        && (!first_only
                            || !st
                                .players
                                .iter()
                                .any(|p| p.exerted_this_turn.contains(&attacker)))
                    {
                        exert.push((attacker, ability, false));
                    }
                }
            }
            if total > 0 || !phyrexian.is_empty() || !exert.is_empty() {
                self.payment = Some(alloc::boxed::Box::new(AttackPayment {
                    tax: total,
                    phyrexian,
                    exert,
                    next: 0,
                }));
            }
        }
        if let Some(payment) = &mut self.payment {
            if let Some(&(attacker, ability, _)) = payment.exert.get(payment.next) {
                return Flow::ask(
                    Frame::DeclareAttackers(self),
                    ap,
                    ChoiceKind::Exert { attacker, ability },
                    Primitive::PickN { min: 1, max: 1 },
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                );
            }
            // CR 508.1h: the total cost to attack is determined (each chosen attack's costs
            // added up) and locked in; CR 508.1i–j: the player may activate mana abilities
            // and pays it all, through the ordinary payment (D-099). Every answer offered kept
            // the total payable with the attackers tapped, so the payment can't fail.
            let total = core::mem::take(&mut payment.tax);
            let symbols = core::mem::take(&mut payment.phyrexian);
            if total > 0 || !symbols.is_empty() {
                let source = self.candidates[0];
                let cost = if symbols.is_empty() {
                    st.emit(Event::AttackCost { player: ap, total });
                    generic(total)
                } else {
                    let mana = crate::declaration::attack_price(total, &symbols);
                    st.emit(Event::AttackManaCost {
                        player: ap,
                        cost: mana.clone(),
                    });
                    card_model::Cost {
                        mana: Some(mana),
                        ..Default::default()
                    }
                };
                debug_assert!(super::cast::can_pay(st, ap, source, &cost));
                return Flow::Continue(vec![
                    Frame::DeclareAttackers(self),
                    Frame::cast(super::cast::CastFrame::payment(ap, source, cost, None)),
                ]);
            }
            for &(object, ability, chosen) in &payment.exert {
                if !chosen || !st.still_there(object) {
                    continue;
                }
                let AbilityDef::Exert { trigger, .. } = st.catalog.ability(ability) else {
                    unreachable!()
                };
                let linked =
                    trigger.map(|index| card_model::AbilityId::granted(ability.card, index));
                execute(
                    st,
                    GameAction::Exert {
                        player: ap,
                        object,
                        linked,
                    },
                );
            }
        }
        // CR 508.1k: they become attacking creatures once payment is complete.
        self.chosen.retain(|(id, _)| still_controlled(st, *id, ap));
        let attacks = self
            .chosen
            .iter()
            .map(|&(attacker, defender)| AttackInfo {
                battle: self
                    .battles
                    .iter()
                    .find(|(x, _)| *x == attacker)
                    .map(|x| x.1),
                destination_left: false,
                attacker,
                defender,
                blocked: false,
                blockers: Vec::new(),
                planeswalker: self
                    .planeswalkers
                    .iter()
                    .find(|(a, _)| *a == attacker)
                    .map(|(_, pw)| *pw),
            })
            .collect();
        // CR 508.1k–m. Snapshot prior declarations before adding
        // these creatures to the distinct attackers for this turn.
        let previous_power = st.turn.greatest_attack_power;
        let repeated: Vec<_> = self
            .chosen
            .iter()
            .filter_map(|(a, _)| {
                st.player(ap)
                    .attackers_declared_this_turn
                    .contains(a)
                    .then_some(*a)
            })
            .collect();
        execute(
            st,
            GameAction::DeclareAttackers {
                player: ap,
                attacks,
            },
        );
        if !self.required.is_empty() {
            execute(st, GameAction::NoteRequiredAttackers(self.required));
        }
        // CR 508.1m: abilities that trigger on attackers being declared trigger now.
        let attackers: Vec<ObjectId> = self.chosen.iter().map(|(a, _)| *a).collect();
        crate::triggers::detect_attacks(st, &attackers, &repeated, previous_power);
        Flow::done()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclareBlockersFrame {
    /// Defenders whose actions have not yet completed, in APNAP order.
    pub defenders: Vec<PlayerId>,
    /// Counts players who chose their blocks and await payment or commitment.
    pub defender_idx: usize,
    /// Potential blockers of the current defender.
    pub candidates: Vec<ObjectId>,
    pub next: usize,
    pub chosen: Vec<(ObjectId, ObjectId)>,
}

impl DeclareBlockersFrame {
    pub(crate) fn new(st: &GameState) -> Self {
        let attacked: Vec<PlayerId> = st
            .combat
            .as_ref()
            .map(|c| c.attackers.iter().map(|a| a.defender).collect())
            .unwrap_or_default();
        // CR 802.4: each defending player, in APNAP order, declares all their blocks.
        let defenders = st
            .apnap_order()
            .into_iter()
            .filter(|p| attacked.contains(p))
            .collect();
        DeclareBlockersFrame {
            defenders,
            defender_idx: 0,
            candidates: Vec::new(),
            next: 0,
            chosen: Vec::new(),
        }
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        let mut approved = false;
        if let Some(inp) = input {
            if matches!(inp.decision.kind, ChoiceKind::AcceptBlockCost { .. }) {
                if matches!(inp.picked_one(), Some(OptionDesc::Accept)) {
                    approved = true;
                } else {
                    // Repropose just this defender's blocks (CR 802.4).
                    self.chosen.clear();
                    self.next = 0;
                }
            } else if let Some(OptionDesc::Block { blocker, attacker }) = inp.picked_one().cloned()
            {
                self.chosen.push((blocker, attacker));
            } else {
                // No more attacks to block with this creature.
                self.next += 1;
            }
        }
        // Resume after payment. A pre-D940 saved game can also
        // have earlier defenders' blocks awaiting commitment.
        while self.defender_idx > 0 {
            self.finish_defender(st);
        }
        while let Some(&defender) = self.defenders.get(self.defender_idx) {
            if self.candidates.is_empty() {
                self.start_defender(st);
            }
            if let Some(&blocker) = self.candidates.get(self.next) {
                // A creature that can block nothing isn't asked (and isn't in the rules).
                let rules = block_rules(st, defender, &self.candidates);
                let answered = self.answers(&rules);
                let i = answered.len();
                if rules.creatures.get(i).is_none_or(|c| c.creature != blocker) {
                    self.next += 1;
                    continue;
                }
                // CR 509.1b–c. Each choice must leave a legal completion.
                // Declining ends every remaining slot for this blocker.
                let p = InProgress { answered, rules };
                let (options, none) = offered(&p, i);
                // Nothing it may block without breaking a rule (a lone blocker of a menace
                // attacker): not asked.
                if options.is_empty() {
                    self.next += 1;
                    continue;
                }
                return Flow::ask(
                    Frame::DeclareBlockers(self),
                    crate::players::chooses_blocks(st, defender),
                    ChoiceKind::DeclareBlockers,
                    Primitive::PickN {
                        min: usize::from(!none),
                        max: 1,
                    },
                    options,
                );
            }
            // CR 509.1d–f, 802.4. Lock and pay for just this defender.
            // Resume with the next player's then-current candidates.
            let total = if self.chosen.is_empty() {
                0
            } else {
                let price = block_cost(&combat_rules(st));
                if price == 0 {
                    0
                } else {
                    // CR 509.1d. Count creatures, not attacker/blocker pairs.
                    let n = self
                        .chosen
                        .iter()
                        .map(|&(b, _)| b)
                        .collect::<alloc::collections::BTreeSet<_>>()
                        .len();
                    price.saturating_mul(n as u32)
                }
            };
            if total > 0 && !approved && crate::players::chooses_blocks(st, defender) != defender {
                // The controller can decline even if they can pay. Only
                // that player sees whether payment is available.
                let mut options = vec![OptionDesc::Decline];
                if super::cast::can_pay(st, defender, self.chosen[0].0, &generic(total)) {
                    options.push(OptionDesc::Accept);
                }
                return Flow::ask_one(
                    Frame::DeclareBlockers(self),
                    defender,
                    ChoiceKind::AcceptBlockCost { generic: total },
                    options,
                );
            }
            self.candidates.clear();
            self.defender_idx += 1;
            self.next = 0;
            if total > 0 {
                let source = self.chosen[0].0;
                let cost = generic(total);
                debug_assert!(super::cast::can_pay(st, defender, source, &cost));
                st.emit(Event::BlockCost {
                    player: defender,
                    total,
                });
                return Flow::Continue(vec![
                    Frame::DeclareBlockers(self),
                    Frame::cast(super::cast::CastFrame::payment(
                        defender, source, cost, None,
                    )),
                ]);
            }
            self.finish_defender(st);
        }
        Flow::done()
    }

    fn finish_defender(&mut self, st: &mut GameState) {
        let player = self.defenders.remove(0);
        self.defender_idx -= 1;
        // CR 509.1g. A tapped blocker remains eligible, a sacrificed
        // blocker does not. The chosen attacker must still be attacking.
        let combat = st.combat.as_ref().expect("combat");
        let mut blocks = Vec::new();
        self.chosen.retain(|&(id, a)| {
            let Some(attack) = combat.attackers.iter().find(|attack| attack.attacker == a) else {
                return false;
            };
            if attack.defender != player {
                return true;
            }
            if still_controlled(st, id, player) {
                blocks.push((id, a));
            }
            false
        });
        execute(st, GameAction::DeclareDefenderBlocks { player, blocks });
    }

    /// One answer per slot. Only a finished blocker gets empty answers.
    fn answers(&self, rules: &Rules) -> Vec<Answer> {
        let asked = &self.candidates[..self.next.min(self.candidates.len())];
        let mut answers = Vec::new();
        for slots in rules.creatures.chunk_by(|a, b| a.creature == b.creature) {
            let blocker = slots[0].creature;
            let end = answers.len() + slots.len();
            for &(_, attacker) in self.chosen.iter().filter(|(b, _)| *b == blocker) {
                let picked = OptionDesc::Block { blocker, attacker };
                answers.push(answer_of(rules, answers.len(), Some(&picked)));
            }
            if !asked.contains(&blocker) {
                break;
            }
            answers.resize(end, None);
        }
        answers
    }

    fn start_defender(&mut self, st: &GameState) {
        self.next = 0;
        let rules = combat_rules(st);
        self.candidates = match self.defenders.get(self.defender_idx) {
            Some(&d) => creatures_controlled_by(st, d)
                .into_iter()
                .filter(|&id| !st.object(id).tapped && !cant_block(st, &rules, id))
                .collect(),
            None => Vec::new(),
        };
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatDamageFrame {
    pub started: bool,
    /// CR 510.4: the creatures that assign combat damage in this step.
    pub assigners: Vec<ObjectId>,
    /// A separate answer for each eligible attacker in this damage step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub as_unblocked: Vec<(ObjectId, bool)>,
    /// Next shared-blocker contribution, attacker, or unique blocker.
    pub next: usize,
    /// Trample: the amount the current attacker assigns to the player (chosen first).
    pub to_player: Option<u32>,
    pub assignments: Vec<(ObjectId, DamageTarget, u32)>,
}

impl CombatDamageFrame {
    /// CR 510.4 / 702.7b: who assigns damage in this combat damage step.
    fn choose_assigners(st: &mut GameState) -> Vec<ObjectId> {
        let combat = st.combat.as_ref().expect("combat");
        let mut all: Vec<ObjectId> = combat.attackers.iter().map(|a| a.attacker).collect();
        for a in &combat.attackers {
            for &id in &a.blockers {
                if !all.contains(&id) {
                    all.push(id);
                }
            }
        }
        all.extend(combat.blocking_without_attacker.iter().copied());
        let strikes = |st: &GameState, id: ObjectId, k: Keyword| chars(st, id).has(k);
        if combat.damage_step == 0 {
            let first: Vec<ObjectId> = all
                .iter()
                .copied()
                .filter(|&c| {
                    strikes(st, c, Keyword::FirstStrike) || strikes(st, c, Keyword::DoubleStrike)
                })
                .collect();
            if first.is_empty() {
                return all;
            }
            let c = st.combat.as_mut().expect("combat");
            c.first_strikers = first.clone();
            c.extra_damage_step = true;
            first
        } else {
            // The second step: creatures that had neither first nor double strike as the first
            // step began, plus those that currently have double strike.
            let had_first = combat.first_strikers.clone();
            all.into_iter()
                .filter(|&c| !had_first.contains(&c) || strikes(st, c, Keyword::DoubleStrike))
                .collect()
        }
    }

    /// Merge a shared contribution and a later assignment. One source
    /// dealing damage to one recipient is still one damage event.
    fn assign_to(&mut self, source: ObjectId, object: ObjectId, amount: u32) {
        if amount == 0 {
            return;
        }
        let target = DamageTarget::Object(object);
        if let Some((_, _, total)) = self
            .assignments
            .iter_mut()
            .find(|(s, t, _)| *s == source && *t == target)
        {
            *total += amount;
        } else {
            self.assignments.push((source, target, amount));
        }
    }

    fn assigned(&self, source: ObjectId) -> u32 {
        self.assignments
            .iter()
            .filter(|(s, _, _)| *s == source)
            .map(|(_, _, n)| *n)
            .sum()
    }

    /// CR 702.19b / 702.2c: damage that is lethal to `blocker` now, counting damage already
    /// marked and damage assigned to it earlier in this step.
    fn lethal(&self, st: &GameState, blocker: ObjectId, deathtouch: bool) -> u32 {
        let c = chars(st, blocker);
        let mut remaining = (c.toughness.unwrap_or(0).max(0) as u32)
            .saturating_sub(st.object(blocker).damage_marked);
        for &(source, target, n) in &self.assignments {
            if target == DamageTarget::Object(blocker) && n > 0 {
                if chars(st, source).has(Keyword::Deathtouch) {
                    return 0;
                }
                remaining = remaining.saturating_sub(n);
            }
        }
        if deathtouch {
            remaining.min(1)
        } else {
            remaining
        }
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        let ap = st.turn.active;
        if !self.started {
            self.started = true;
            self.assigners = Self::choose_assigners(st);
        }
        let mut attackers = st
            .combat
            .as_ref()
            .map(|c| c.attackers.clone())
            .unwrap_or_default();
        // CR 510.1d, 802.5. One assignment per blocking creature, in
        // turn order, even if the same creature blocks several attackers.
        let mut blockers: Vec<(ObjectId, PlayerId, Vec<ObjectId>)> = Vec::new();
        for a in &attackers {
            for &id in &a.blockers {
                if let Some((_, _, targets)) = blockers.iter_mut().find(|(b, _, _)| *b == id) {
                    targets.push(a.attacker);
                } else {
                    blockers.push((id, a.defender, vec![a.attacker]));
                }
            }
        }
        let rules = combat_rules(st);
        let assigns = |id, c: &crate::layers::Characteristics| {
            assignment_override(st, &rules, id, c)
                .unwrap_or_else(|| c.power.unwrap_or(0).max(0) as u32)
        };
        let mut input = input;
        // CR 609.4, 510.1e. Make all-or-nothing choices before any
        // trample contributions. Preserve the actual blocking relations.
        if rules
            .iter()
            .any(|r| matches!(r.rule, CombatRule::AsUnblocked { .. }))
        {
            for a in &attackers {
                let id = a.attacker;
                if !a.blocked
                    || !self.assigners.contains(&id)
                    || self.as_unblocked.iter().any(|(old, _)| *old == id)
                    || !rules.iter().any(|r| {
                        matches!(r.rule,CombatRule::AsUnblocked{while_attacking}
                        if (!while_attacking || attackers.iter().any(|b| b.attacker==r.who.source))
                        && rule_affects(st,r,id))
                    })
                    || assigns(id, &chars(st, id)) == 0
                {
                    continue;
                }
                if let Some(inp) = input.take() {
                    self.as_unblocked
                        .push((id, matches!(inp.picked_one(), Some(OptionDesc::Accept))));
                } else {
                    return Flow::ask_one(
                        Frame::CombatDamage(self),
                        ap,
                        ChoiceKind::AssignAsUnblocked {
                            attacker: id,
                            has_destination: a.has_destination(st),
                        },
                        vec![OptionDesc::Accept, OptionDesc::Decline],
                    );
                }
            }
        }
        let mut shared = Vec::new();
        if blockers.iter().any(|(_, _, ts)| ts.len() > 1) {
            let order = st.apnap_order();
            blockers.sort_by_key(|(_, p, _)| order.iter().position(|q| q == p));
            // CR 510.1e, 702.19b. Nontramplers can distribute first.
            // When two tramplers share a blocker, let the later one
            // contribute to lethal before the earlier one assigns.
            // Zero is always valid. All remaining damage is assigned
            // normally, so this still admits every legal division.
            let tramples = |id| {
                self.assigners.contains(&id)
                    && !self.as_unblocked.contains(&(id, true))
                    && chars(st, id).has(Keyword::Trample)
            };
            attackers.sort_by_key(|a| tramples(a.attacker));
            for &(b, _, ref targets) in &blockers {
                shared.extend(
                    targets
                        .iter()
                        .copied()
                        .filter(|&id| tramples(id))
                        .skip(1)
                        .map(|id| (id, b)),
                );
            }
        }
        while let Some(&(attacker, blocker)) = shared.get(self.next) {
            let c = chars(st, attacker);
            let max = assigns(attacker, &c)
                .saturating_sub(self.assigned(attacker))
                .min(self.lethal(st, blocker, c.has(Keyword::Deathtouch)));
            if let Some(inp) = input.take() {
                let Response::Number(n) = inp.response else {
                    unreachable!()
                };
                self.assign_to(attacker, blocker, n);
            } else if max > 0 {
                return Flow::ask(
                    Frame::CombatDamage(self),
                    ap,
                    ChoiceKind::AssignSharedDamage { attacker, blocker },
                    Primitive::PickNumber { min: 0, max },
                    Vec::new(),
                );
            }
            self.next += 1;
        }
        if let Some(inp) = input {
            match &inp.response {
                // Trample, part 1: how much goes to the player.
                Response::Number(n) => self.to_player = Some(*n),
                // CR 510.1c–d. Either side may be dividing damage.
                Response::Allocate(v) => {
                    let source = attackers.get(self.next - shared.len()).map_or_else(
                        || blockers[self.next - shared.len() - attackers.len()].0,
                        |a| a.attacker,
                    );
                    for (i, &amount) in v.iter().enumerate() {
                        let OptionDesc::DamageRecipient { object } = inp.decision.options[i] else {
                            unreachable!()
                        };
                        self.assign_to(source, object, amount);
                    }
                    self.finish_attacker(&attackers);
                }
                r => unreachable!("{r:?}"),
            }
        }
        // CR 510.1: first the active player assigns for each attacking creature…
        while let Some(a) = attackers.get(self.next - shared.len()) {
            let c = chars(st, a.attacker);
            let power = assigns(a.attacker, &c).saturating_sub(self.assigned(a.attacker));
            if power == 0 || !self.assigners.contains(&a.attacker) {
                // CR 510.1a / 510.4
                self.next += 1;
                continue;
            }
            let trample = c.has(Keyword::Trample);
            let deathtouch = c.has(Keyword::Deathtouch);
            // CR 510.1b: what it attacks — the player, or the planeswalker while that is
            // still in combat; attacking a planeswalker that has left combat, nothing
            // (CR 506.4c). CR 702.19b, 702.19f: trample's excess goes there too, never to
            // the planeswalker's controller.
            let player = match a.planeswalker.or(a.battle) {
                Some(_) => a.permanent_in_combat(st).map(DamageTarget::Object),
                None => st
                    .in_game(a.defender)
                    .then_some(DamageTarget::Player(a.defender)),
            };
            if !a.blocked
                || self.as_unblocked.contains(&(a.attacker, true))
                || (a.blockers.is_empty() && trample)
            {
                // CR 510.1b, 702.19d
                if let Some(t) = player {
                    self.assignments.push((a.attacker, t, power));
                }
                self.next += 1;
                continue;
            }
            if a.blockers.is_empty() {
                self.next += 1;
                continue;
            }
            let lethal: Vec<u32> = a
                .blockers
                .iter()
                .map(|&b| self.lethal(st, b, deathtouch))
                .collect();
            let to_player = if trample {
                // CR 702.19b: lethal to every blocker first; the excess may go to the player.
                let max = lethal.iter().fold(power, |left, n| left.saturating_sub(*n));
                match self.to_player {
                    Some(n) => n,
                    None if max > 0 && player.is_some() => {
                        return Flow::ask(
                            Frame::CombatDamage(self),
                            ap,
                            ChoiceKind::AssignCombatDamage,
                            Primitive::PickNumber { min: 0, max },
                            Vec::new(),
                        );
                    }
                    None => 0,
                }
            } else {
                0
            };
            if to_player > 0
                && let Some(t) = player
            {
                self.assignments.push((a.attacker, t, to_player));
            }
            let rest = power - to_player;
            match a.blockers.as_slice() {
                [b] => {
                    self.assign_to(a.attacker, *b, rest);
                    self.finish_attacker(&attackers);
                }
                many if rest > 0 => {
                    let n = many.len();
                    let per_min = if to_player > 0 { lethal } else { vec![0; n] };
                    let options = many
                        .iter()
                        .map(|&object| OptionDesc::DamageRecipient { object })
                        .collect();
                    return Flow::ask(
                        Frame::CombatDamage(self),
                        ap,
                        ChoiceKind::AssignCombatDamage,
                        Primitive::Allocate {
                            total: rest,
                            per_min,
                            per_max: vec![rest; n],
                        },
                        options,
                    );
                }
                _ => self.finish_attacker(&attackers),
            }
        }
        // CR 510.1d. Recompute from surviving pairs each damage step.
        while let Some(&(b, defender, ref targets)) =
            blockers.get(self.next - shared.len() - attackers.len())
        {
            if self.assigners.contains(&b) {
                let power = assigns(b, &chars(st, b));
                if power > 0 {
                    if targets.len() > 1 {
                        let options = targets
                            .iter()
                            .map(|&object| OptionDesc::DamageRecipient { object })
                            .collect();
                        return Flow::ask(
                            Frame::CombatDamage(self),
                            defender,
                            ChoiceKind::AssignCombatDamage,
                            Primitive::Allocate {
                                total: power,
                                per_min: vec![0; targets.len()],
                                per_max: vec![power; targets.len()],
                            },
                            options,
                        );
                    }
                    self.assignments
                        .push((b, DamageTarget::Object(targets[0]), power));
                }
            }
            self.next += 1;
        }
        // CR 510.2: all assigned combat damage is dealt simultaneously (as one batch through
        // the prevention/replacement pipeline).
        let events: Vec<Proposed> = core::mem::take(&mut self.assignments)
            .into_iter()
            .map(|(source, target, amount)| {
                let c = chars(st, source);
                Proposed::Damage {
                    source,
                    deathtouch: c.has(Keyword::Deathtouch),
                    lifelink: c.has(Keyword::Lifelink),
                    target,
                    amount,
                    combat: true,
                    traits: crate::replacement::DamageTraits::of(&c),
                    // Combat damage is dealt by creatures on the battlefield (CR 510.2).
                    source_lki: None,
                }
            })
            .collect();
        if events.is_empty() {
            return Flow::done();
        }
        Flow::then(Frame::Apply(ApplyFrame::new(st, events)))
    }

    fn finish_attacker(&mut self, _attackers: &[AttackInfo]) {
        self.to_player = None;
        self.next += 1;
    }
}
