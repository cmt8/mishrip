//! Targets (CR 115): who/what may be chosen, and whether a chosen target is still legal on
//! resolution (CR 608.2b). One function decides both, so choosing and checking can't drift.

use crate::ids::{ObjectId, PlayerId};
use crate::layers::chars;
use crate::stack::{StackKind, Target};
use crate::state::GameState;
use crate::zones::Zone;
use alloc::vec::Vec;
use card_model::{CardType, Keyword, TargetFilter};

/// CR 107.1b, 601.2b. With a nonnegative X, every negative
/// power qualifies even at X = 0. Use the same comparison on
/// an existing stack object and while pricing a tentative X.
pub(crate) fn target_x_floor(st: &GameState, filter: &TargetFilter, id: ObjectId) -> u32 {
    debug_assert!(filter.ceiling_x());
    let c = chars(st, id);
    if matches!(filter, TargetFilter::CreaturePowerAtMostX { .. }) {
        c.power.unwrap_or(0).max(0) as u32
    } else {
        c.mana_value()
    }
}

pub(crate) fn restrict_x(st: &GameState, filter: &TargetFilter, x: u32, choices: &mut Vec<Target>) {
    if filter.ceiling_x() {
        choices.retain(|t| matches!(t,Target::Object(id) if target_x_floor(st,filter,*id)<=x));
    } else if let Some(offset) = filter.mana_value_x_offset() {
        choices.retain(|t| matches!(t,Target::Object(id) if chars(st,*id).mana_value().checked_sub(offset)==Some(x)));
    }
}

pub(crate) fn target_controller(st: &GameState, t: Target) -> Option<PlayerId> {
    let Target::Object(id) = t else { return None };
    crate::layers::view(st).get(&id).map(|c| c.controller)
}

/// CR 201.2b, 712.8. Only creature cards qualify. The catalog's
/// split and Room cards cannot be creatures in the graveyard.
pub(crate) fn graveyard_name(st: &GameState, t: Target) -> Option<&str> {
    let Target::Object(id) = t else { return None };
    if st.objects.get(&id)?.zone != Zone::Graveyard {
        return None;
    }
    let name = st.card_def(id).name.as_str();
    (!name.is_empty()).then_some(name)
}

/// CR 115.7d–e. Reserve one distinct value per later legal target, but
/// allow a complete swap of names or controllers across the chosen slots.
/// Already illegal originals can stay. A completely unchanged set
/// remains an option even if control changes made it illegal.
pub(crate) fn distinct_target_choices<K: Copy + Ord>(
    key: impl Fn(Target) -> Option<K>,
    legal: &mut Vec<Target>,
    original: &[Target],
    others: &[Target],
    index: usize,
) -> bool {
    use alloc::collections::{BTreeMap, BTreeSet};
    let keys: BTreeMap<_, _> = legal.iter().filter_map(|&t| Some((t, key(t)?))).collect();
    let earlier = &others[..index];
    let mut used = BTreeSet::new();
    let repeated = earlier
        .iter()
        .filter_map(|t| keys.get(t))
        .any(|&p| !used.insert(p));
    let required = 1 + others[index..]
        .iter()
        .filter(|t| keys.contains_key(t))
        .count();
    legal.retain(|t| keys.get(t).is_some_and(|p| !used.contains(p)));
    if repeated || legal.iter().map(|t| keys[t]).collect::<BTreeSet<_>>().len() < required {
        legal.clear();
    }
    let current = original[index];
    earlier == &original[..index] || !keys.contains_key(&current) || legal.contains(&current)
}

/// D-1668. Only a legal creature's current toughness counts.
pub(crate) fn toughness(st: &GameState, t: Target) -> Option<i32> {
    let Target::Object(id) = t else { return None };
    let view = crate::layers::view(st);
    let c = view.get(&id)?;
    c.is(CardType::Creature).then_some(c.toughness.unwrap_or(0))
}

/// CR 608.2b. A lone surviving legal creature always satisfies the
/// equality. The caller separately handles the loss of all targets.
pub(crate) fn equal_toughness(
    st: &GameState,
    so: &crate::stack::StackObject,
    targets: impl Iterator<Item = Target>,
) -> bool {
    let mut values = targets
        .filter(|&t| {
            is_legal(
                st,
                &TargetFilter::Creature,
                t,
                so.controller,
                Some(so.id),
                None,
            )
        })
        .filter_map(|t| toughness(st, t));
    values.next().is_none_or(|first| values.all(|v| v == first))
}

/// CR 115.7d–e. The copy can switch to a different toughness if
/// enough distinct creatures exist for the final set. Individually
/// illegal originals can stay and do not constrain the others.
pub(crate) fn equal_toughness_choices(
    st: &GameState,
    legal: &mut Vec<Target>,
    original: &[Target],
    others: &[Target],
    index: usize,
) -> bool {
    use alloc::collections::BTreeMap;
    let earlier = &others[..index];
    let current = original[index];
    let values: BTreeMap<_, _> = legal
        .iter()
        .filter_map(|&t| Some((t, toughness(st, t)?)))
        .collect();
    let mut counts = BTreeMap::<i32, usize>::new();
    for &v in values.values() {
        *counts.entry(v).or_default() += 1;
    }
    let required = 1 + others.iter().filter(|t| values.contains_key(t)).count();
    let mut chosen = earlier.iter().filter_map(|t| values.get(t));
    let first = chosen.next();
    if chosen.any(|v| Some(v) != first) {
        // An unchanged group can already have become illegal.
        legal.clear();
    } else {
        legal.retain(|t| {
            values
                .get(t)
                .is_some_and(|v| first.is_none_or(|f| f == v) && counts[v] >= required)
        });
    }
    earlier == &original[..index] || !values.contains_key(&current) || legal.contains(&current)
}

/// D-844, D-846 and D-1778. A signed sum permits negative
/// powers. A group contains at most one target per object.
#[derive(Clone, Copy)]
pub(crate) enum GroupLimit {
    Mana(u32),
    Power(u32),
}

pub(crate) fn group_limit(
    bound: card_model::VariableTargets,
    trigger_amount: u32,
    x: u32,
) -> Option<GroupLimit> {
    if let card_model::VariableTargets::TotalPower(limit) = bound {
        Some(GroupLimit::Power(limit))
    } else {
        bound.mana_limit(trigger_amount, x).map(GroupLimit::Mana)
    }
}

impl GroupLimit {
    fn limit(self) -> i64 {
        match self {
            Self::Mana(n) | Self::Power(n) => i64::from(n),
        }
    }

    fn live(self, st: &GameState, t: Target) -> Option<i64> {
        let Target::Object(id) = t else { return None };
        let zone = st.objects.get(&id)?.zone;
        match self {
            Self::Mana(_) if matches!(zone, Zone::Battlefield | Zone::Graveyard) => {
                Some(i64::from(chars(st, id).mana_value()))
            }
            Self::Power(_) if zone == Zone::Graveyard => {
                Some(i64::from(chars(st, id).power.unwrap_or(0)))
            }
            _ => None,
        }
    }

    /// A missing graveyard card contributes nothing. A departed
    /// or phased-out permanent supplies its last mana value.
    fn value(self, st: &GameState, so: &crate::stack::StackObject, t: Target) -> i64 {
        if matches!(self, Self::Mana(_))
            && let Target::Object(id) = t
            && !st.still_there(id)
            && let Some((_, c)) = so.departed_targets.iter().find(|(old, _)| *old == id)
        {
            return i64::from(c.mana_value());
        }
        self.live(st, t).unwrap_or(0)
    }

    /// Return whether the chooser may finish here. For unbounded
    /// power groups a completion can use every remaining negative.
    pub(crate) fn constrain(
        self,
        st: &GameState,
        taken: &[Target],
        options: &mut Vec<Target>,
    ) -> bool {
        let room = self.limit() - taken.iter().filter_map(|&t| self.live(st, t)).sum::<i64>();
        let mut possible = room;
        if matches!(self, Self::Power(_)) {
            possible -= options
                .iter()
                .filter(|t| !taken.contains(t))
                .filter_map(|&t| self.live(st, t))
                .filter(|v| *v < 0)
                .sum::<i64>();
        }
        options.retain(|&t| self.live(st, t).is_some_and(|v| v <= possible));
        room >= 0
    }

    pub(crate) fn accepts(
        self,
        st: &GameState,
        so: &crate::stack::StackObject,
        targets: impl Iterator<Item = Target>,
    ) -> bool {
        targets.map(|t| self.value(st, so, t)).sum::<i64>() <= self.limit()
    }
}

/// CR 115.7d–e. Reserve the cheapest possible set of distinct
/// targets for later slots. An illegal original can stay in its
/// own slot. A candidate among the cheapest displaces one of
/// these, so also check that one more object fits the total.
pub(crate) fn total_targets(
    st: &GameState,
    so: &crate::stack::StackObject,
    legal: &mut Vec<Target>,
    original: &[Target],
    others: &[Target],
    index: usize,
    limit: GroupLimit,
) -> bool {
    let current = original[index];
    let old_illegal = !legal.contains(&current);
    let (earlier, later) = others.split_at(index);
    let room = limit.limit() - earlier.iter().map(|&t| limit.value(st, so, t)).sum::<i64>();
    let mut choices: Vec<_> = later
        .iter()
        .filter(|t| !legal.contains(t))
        .map(|&t| limit.value(st, so, t))
        .collect();
    legal.retain(|t| !earlier.contains(t));
    choices.extend(legal.iter().filter_map(|&t| limit.live(st, t)));
    choices.sort_unstable();
    let needed = later.len();
    let left = choices.get(..needed).map(|v| room - v.iter().sum::<i64>());
    let max = left.filter(|&n| choices.get(needed).is_some_and(|&next| next <= n));
    legal.retain(|&t| max.is_some_and(|n| limit.live(st, t).is_some_and(|v| v <= n)));
    // A copy may also keep the entire original set, even if
    // the sum of current values now exceeds the limit.
    earlier == &original[..index]
        || legal.contains(&current)
        || (old_illegal && left.is_some_and(|n| limit.value(st, so, current) <= n))
}

/// D-562. A departed card has no value for this target group.
pub(crate) fn graveyard_value(st: &GameState, t: Target, x: u32) -> Option<u32> {
    let Target::Object(id) = t else { return None };
    if st.objects.get(&id)?.zone != Zone::Graveyard {
        return None;
    }
    let value = chars(st, id).mana_value();
    (value <= x).then_some(value)
}

/// D-563. Even an illegal target may provide information to
/// decide whether its partner is legal. Use the departure snapshot
/// if it has left the battlefield or phased out.
pub(crate) fn paired(
    st: &GameState,
    relation: card_model::TargetRelation,
    a: Target,
    b: Target,
    so: Option<&crate::stack::StackObject>,
) -> bool {
    if a == b {
        return false;
    }
    let read = |t| {
        let Target::Object(id) = t else { return None };
        if st.still_there(id) {
            Some(chars(st, id))
        } else {
            so?.departed_targets
                .iter()
                .find_map(|(old, c)| (*old == id).then(|| c.clone()))
        }
    };
    let Some(a) = read(a) else {
        return false;
    };
    match relation {
        // D-810. A graveyard card belongs to its owner.
        // Only the permanent can supply a last controller.
        card_model::TargetRelation::ControllersGraveyard => {
            let Target::Object(card) = b else {
                return false;
            };
            st.objects
                .get(&card)
                .is_some_and(|o| o.zone == Zone::Graveyard && a.controller == o.owner)
        }
        card_model::TargetRelation::DifferentControllers => {
            read(b).is_some_and(|b| a.controller != b.controller)
        }
        card_model::TargetRelation::SharedCardType => {
            read(b).is_some_and(|b| a.shares_card_type(&b))
        }
        card_model::TargetRelation::SharedPermanentType => read(b).is_some_and(|b| {
            card_model::KeepByType::PERMANENT_TYPES
                .into_iter()
                .any(|t| a.is(t) && b.is(t))
        }),
        card_model::TargetRelation::SharedCreatureType => {
            read(b).is_some_and(|b| a.shares_creature_type(&b))
        }
    }
}

/// CR 601.2c. Each first pick must leave a possible partner.
pub(crate) fn pair_candidates(
    st: &GameState,
    relation: card_model::TargetRelation,
    legal: &mut Vec<Target>,
    taken: &[Target],
) {
    if let Some(&first) = taken.first() {
        legal.retain(|&t| paired(st, relation, first, t, None));
    } else {
        let all = legal.clone();
        legal.retain(|&t| all.iter().any(|&p| paired(st, relation, t, p, None)));
    }
}

/// D-552. A permanent belongs to the slot for its current
/// controller. A card in a graveyard belongs to its owner's slot.
/// A missing object cannot still belong to either one.
pub(crate) fn for_seat(st: &GameState, t: Target, slot: usize) -> bool {
    let Target::Object(id) = t else {
        return false;
    };
    let Some(o) = st.objects.get(&id) else {
        return false;
    };
    match o.zone {
        Zone::Battlefield => crate::layers::controller_of(st, id).index() == slot,
        Zone::Graveyard => o.owner.index() == slot,
        _ => false,
    }
}

/// D-163. Keep only graveyards that have enough legal candidates
/// for the entire group. Once a legal card has been chosen, all the
/// remaining cards must be in its owner's graveyard. An illegal target
/// that is left unchanged (CR 115.7d) doesn't constrain a new choice.
pub(crate) fn one_graveyard(
    st: &GameState,
    legal: &mut Vec<Target>,
    chosen: &[Target],
    required: usize,
) {
    let owner = |target: Target| match target {
        Target::Object(id) => st.object(id).owner,
        _ => unreachable!("only graveyard cards"),
    };
    let locked = chosen.iter().find(|t| legal.contains(t)).map(|t| owner(*t));
    let mut sizes = alloc::vec![0usize; st.num_players()];
    for &t in legal.iter() {
        sizes[owner(t).index()] += 1;
    }
    legal.retain(|&t| {
        let p = owner(t);
        locked.is_none_or(|q| p == q) && sizes[p.index()] >= required
    });
}

/// CR 115.9, 608.2h. Read a spell's current targets or its final
/// targets on the stack. The targets need to be present but not
/// necessarily legal for that spell. Each permanent is one choice.
pub(crate) fn other_spell_targets(
    st: &GameState,
    spell: Option<ObjectId>,
    source: ObjectId,
    controller: PlayerId,
) -> Vec<ObjectId> {
    let mut choices = Vec::new();
    if let Some((so, _)) = spell.and_then(|id| st.stack_with_lki(id)) {
        for target in so.all_targets() {
            if let Target::Object(id) = *target
                && id != source
                && st
                    .objects
                    .get(&id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                && crate::layers::controller_of(st, id) == controller
                && !choices.contains(&id)
            {
                choices.push(id);
            }
        }
    }
    choices
}

/// CR 115.9b–c. Look at the current targets, ignoring objects
/// no longer there. Target legality for the first spell or ability
/// is a different question. Shared with cast triggers (CR 601.2i).
pub(crate) fn targets_match(
    st: &GameState,
    stack_id: ObjectId,
    targets: &[card_model::CastTarget],
    only: bool,
    source: ObjectId,
    controller: PlayerId,
) -> bool {
    use card_model::CastTarget;

    st.stack_object(stack_id).is_some_and(|so| {
        // CR 115.9c: “targets only” counts distinct targets, including those that
        // have since left their zone. Check the remaining target under CR 115.9b.
        if only
            && let Some(first) = so.all_targets().next()
            && so.all_targets().any(|target| target != first)
        {
            return false;
        }
        so.all_targets().any(|target| {
            targets.iter().any(|filter| match (filter, *target) {
                (CastTarget::Player(who), Target::Player(p)) => {
                    st.in_game(p) && crate::triggers::who_matches(*who, p, controller)
                }
                (CastTarget::This, Target::Object(id)) => id == source && st.still_there(id),
                (CastTarget::Permanent(s), Target::Object(id)) => {
                    st.objects.get(&id).is_some_and(|o| {
                        o.zone == crate::zones::Zone::Battlefield
                            && crate::layers::matches(st, s, &chars(st, id), o, source, controller)
                    })
                }
                _ => false,
            })
        })
    })
}

/// Whether `t` is a legal target for `filter`, for a spell/ability controlled by
/// `controller` whose own stack object is `this` (CR 115.5: it can't target itself): it is
/// what the filter describes, and nothing stops it from being targeted. `source` is the
/// object an ability is on: what "another target …" is other than.
pub fn is_legal(
    st: &GameState,
    filter: &TargetFilter,
    t: Target,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
) -> bool {
    is_legal_at_x(st, filter, t, controller, this, source, None)
}

fn is_legal_at_x(
    st: &GameState,
    filter: &TargetFilter,
    t: Target,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
    spell_x: Option<u32>,
) -> bool {
    // CR 702.11d. Use the same source characteristics and last
    // known information as protection. Test the controller of the
    // spell or ability itself to establish the opponent restriction.
    let hexproof_from = |protected, qualities: &[card_model::Quality]| {
        if qualities.is_empty() {
            return false;
        }
        let c = crate::protection::targeting_source(st, this, source);
        crate::protection::from_any(
            st,
            qualities,
            crate::protection::Source {
                chars: c.as_ref(),
                controller: Some(controller),
            },
            protected,
        )
    };
    // CR 702.18a (shroud) and 702.11c (hexproof) on players.
    if let Target::Player(p) = t
        && (crate::players::has_shroud(st, p)
            || (p != controller
                && (crate::players::has_hexproof(st, p)
                    || hexproof_from(p, &crate::players::hexproof_from(st, p)))
                && !crate::players::ignores_hexproof(st, controller, p, None)))
    {
        return false;
    }
    // CR 702.18a (shroud) and 702.11b (hexproof): abilities of permanents.
    if let Target::Object(id) = t
        && let Some(o) = st.objects.get(&id)
        && o.zone == Zone::Battlefield
    {
        // CR 303.4e. This is a rule of the attached Aura. Its controller
        // may be an opponent of the creature's controller.
        if st.zones.battlefield.iter().any(|&aura| {
            if st.object(aura).attached_to != Some(id) {
                return false;
            }
            let c = chars(st, aura);
            c.controller != controller
                && c.abilities.iter().any(|&a| {
                    matches!(
                        st.catalog.ability(a),
                        card_model::AbilityDef::OpponentsCantTargetEnchanted
                    )
                })
        }) {
            return false;
        }
        // CR 611.2c. The controller of this lasting effect determines
        // whose spells and abilities are prohibited, even if the
        // permanent is controlled by one of their opponents.
        if crate::effects::lasting_abilities(st).any(|(effect, _, ability)| {
            effect.about == Some(id)
                && effect.controller != controller
                && matches!(ability, card_model::AbilityDef::OpponentsCantTarget)
        }) {
            return false;
        }
        let c = chars(st, id);
        if c.is(card_model::CardType::Creature)
            && crate::replacement::spell_color_restricted(st, c.controller, this, source)
        {
            return false;
        }
        if c.has(Keyword::Shroud) {
            return false;
        }
        if c.controller != controller
            && c.has(Keyword::Hexproof)
            && !crate::players::ignores_hexproof(
                st,
                controller,
                c.controller,
                Some(c.is(card_model::CardType::Creature)),
            )
        {
            if c.keywords.contains(&Keyword::Hexproof) {
                return false;
            }
            // CR 702.11. Before a stack object exists, the separate
            // source identifies an ability. A spell has no such source.
            if c.keywords.contains(&Keyword::HexproofFromAbilities)
                && this
                    .and_then(|id| st.stack_object(id))
                    .map_or(source.is_some(), |obj| obj.is_ability())
            {
                return false;
            }
            let qualities: Vec<_> = c
                .keywords
                .iter()
                .filter_map(|k| match k {
                    Keyword::HexproofFrom(q) => Some(*q),
                    _ => None,
                })
                .collect();
            if hexproof_from(c.controller, &qualities) {
                return false;
            }
        }
    }
    // CR 702.16b: protection — of permanents and players, from the spell, or from the
    // ability's source (by its last known information once it has left, CR 608.2b).
    if crate::protection::stops_targeting_at_x(st, t, controller, this, source, spell_x) {
        return false;
    }
    describes(st, filter, t, controller, this, source)
}

/// Whether `t` is what `filter` describes — without asking whether it can be targeted.
/// This is the test for what an Aura may stay attached to (CR 303.4c): hexproof and shroud
/// stop targeting, they don't make an Aura fall off.
pub fn describes(
    st: &GameState,
    filter: &TargetFilter,
    t: Target,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
) -> bool {
    match t {
        Target::Player(p) => {
            st.in_game(p)
                && match filter {
                    TargetFilter::AnyTarget
                    | TargetFilter::AnyExceptSource
                    | TargetFilter::AnyExceptHost
                    | TargetFilter::AnyExceptSubject
                    | TargetFilter::Player
                    | TargetFilter::PlayerOr(_) => true,
                    TargetFilter::DamagedThisTurn => st.player(p).damage_received_this_turn > 0,
                    TargetFilter::Opponent | TargetFilter::OpponentOr(_) => p != controller,
                    TargetFilter::PlayerHitBySource => {
                        crate::protection::targeting_source(st, this, source)
                            .and_then(|c| c.damage_history)
                            .is_some_and(|h| h.combat_players_this_turn.contains(&p))
                    }
                    TargetFilter::PlayerOtherThanCaster => this
                        .and_then(|id| st.stack_object(id))
                        .and_then(|so| so.facts.player)
                        .is_some_and(|caster| caster != p),
                    TargetFilter::Creature
                    | TargetFilter::CreaturePowerAtMostX { .. }
                    | TargetFilter::ReanimatedCreature
                    | TargetFilter::AttackingWithLesserPower
                    | TargetFilter::DefendersCreatureWithLesserPower
                    | TargetFilter::CreatureAtMostArmyPower { .. }
                    | TargetFilter::CreatureToughnessAtMostCount(_)
                    | TargetFilter::YourCreatureExceptSubject
                    | TargetFilter::Spell
                    | TargetFilter::OnStack { .. }
                    | TargetFilter::SingleTargetInstantOrSorcery
                    | TargetFilter::TargetsOnlyOneCreature
                    | TargetFilter::TargetsOnlyOnePermanentOrPlayer
                    | TargetFilter::StackAlternatives { .. }
                    | TargetFilter::WithTargets
                    | TargetFilter::InstantSorceryOrAbility
                    | TargetFilter::YourAbilityFromOtherLegendaryNoncommander
                    | TargetFilter::YourAbilityFromColorless
                    | TargetFilter::PlaneswalkerLoyalty
                    | TargetFilter::AbilityFromEitherType(_, _)
                    | TargetFilter::YourAbilityFrom(_)
                    | TargetFilter::AbilityOnStack { .. }
                    | TargetFilter::Targeting { .. }
                    | TargetFilter::SpellOrPermanent { .. }
                    | TargetFilter::SpellMatching(_)
                    | TargetFilter::Permanent(_)
                    | TargetFilter::PermanentChosenByDamagedPlayer(_)
                    | TargetFilter::EntrantsSharedTypeExchange
                    | TargetFilter::OtherCreatureSharingName
                    | TargetFilter::CreatureSharingName
                    | TargetFilter::UniqueName(_)
                    | TargetFilter::OpposingCreatureWithGreaterPower
                    | TargetFilter::AttachableInGraveyard
                    | TargetFilter::DamagedPlayersCard
                    | TargetFilter::EventPlayersGraveyard { .. }
                    | TargetFilter::TargetPlayersGraveyard
                    | TargetFilter::PermanentOrSuspended
                    | TargetFilter::SpellNonlandPermanentOrGraveyardCard
                    | TargetFilter::CreatureOrGraveyardCreature
                    | TargetFilter::OtherCreatureOrGraveyardCreature
                    | TargetFilter::DamagedPlayersCreature
                    | TargetFilter::DamagedPlayersArtifactOrEnchantment
                    | TargetFilter::DamagedPlayersPlaneswalkerOrCreature
                    | TargetFilter::AttackedPlayersCreature
                    | TargetFilter::NonlandOfCombatRecipient { .. }
                    | TargetFilter::Mutate
                    | TargetFilter::NontokenAttackingPlayer
                    | TargetFilter::LinkedExiledCreature
                    | TargetFilter::CreatureExiledThisWay
                    | TargetFilter::FaceUpExiledCard
                    | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
                    | TargetFilter::OtherGraveyardCreatureWithLesserToughness
                    | TargetFilter::GraveyardSpellOrExiledFlashback
                    | TargetFilter::LinkedExiledAtX
                    | TargetFilter::LinkedCreatureAtX
                    | TargetFilter::CardInGraveyard { .. } => false,
                }
        }
        Target::Object(id) => {
            if Some(id) == this {
                return false;
            }
            if let TargetFilter::SpellOrPermanent { spell, permanent } = filter {
                return describes(st, spell, t, controller, this, source)
                    || describes(st, permanent, t, controller, this, source);
            }
            if let TargetFilter::Targeting { base, targets } = filter {
                return describes(st, base, t, controller, this, source)
                    && targets_match(
                        st,
                        id,
                        targets,
                        false,
                        source.unwrap_or(ObjectId::NO_SOURCE),
                        controller,
                    );
            }
            // A spell or ability on the stack (abilities aren't objects of `st.objects`).
            if let TargetFilter::OnStack {
                abilities,
                single_target,
            } = filter
            {
                return st.stack_object(id).is_some_and(|s| {
                    (*abilities || s.kind == StackKind::Spell)
                        && (!*single_target || s.all_targets().count() == 1)
                });
            }
            // CR 113.7a, 608.2h, 707.10. Copies keep the kind of stack object.
            if matches!(filter, TargetFilter::SingleTargetInstantOrSorcery) {
                return st.stack_object(id).is_some_and(|s| {
                    s.kind == StackKind::Spell && s.all_targets().count() == 1 && {
                        let spell = chars(st, id);
                        spell.is(CardType::Instant) || spell.is(CardType::Sorcery)
                    }
                });
            }
            // CR 115.9c. Count distinct targets, including an illegal
            // target if it's still a player or the same permanent.
            if matches!(
                filter,
                TargetFilter::TargetsOnlyOneCreature
                    | TargetFilter::TargetsOnlyOnePermanentOrPlayer
            ) {
                let creature = matches!(filter, TargetFilter::TargetsOnlyOneCreature);
                return st.stack_object(id).is_some_and(|s| {
                    let mut targets = s.all_targets();
                    let Some(&one) = targets.next() else {
                        return false;
                    };
                    s.kind == StackKind::Spell
                        && targets.all(|t| *t == one)
                        && match one {
                            Target::Player(p) => !creature && st.in_game(p),
                            Target::Object(card) => {
                                st.still_there(card)
                                    && st.object(card).zone == Zone::Battlefield
                                    && (!creature || chars(st, card).is(CardType::Creature))
                            }
                        }
                });
            }
            if let TargetFilter::StackAlternatives {
                spells,
                activated,
                triggered,
                opposing,
            } = filter
            {
                use card_model::StackSpellKind::*;
                return st.stack_object(id).is_some_and(|s| match s.kind {
                    StackKind::Ability { triggered: t, .. } => {
                        (if t { *triggered } else { *activated })
                            && (!*opposing || s.controller != controller)
                    }
                    StackKind::Spell => spells.is_some_and(|kind| {
                        let c = chars(st, id);
                        match kind {
                            Legendary => c.supertypes.contains(&card_model::Supertype::Legendary),
                            NonCreature => !c.is(CardType::Creature),
                            Colorless => c.colors.is_empty(),
                            InstantOrSorcery => c.is(CardType::Instant) || c.is(CardType::Sorcery),
                        }
                    }),
                });
            }
            if matches!(filter, TargetFilter::WithTargets) {
                return st
                    .stack_object(id)
                    .is_some_and(|s| s.all_targets().next().is_some());
            }
            if matches!(filter, TargetFilter::InstantSorceryOrAbility) {
                return st.stack_object(id).is_some_and(|s| match s.kind {
                    StackKind::Ability { .. } => true,
                    StackKind::Spell => {
                        let spell = chars(st, id);
                        spell.is(CardType::Instant) || spell.is(CardType::Sorcery)
                    }
                });
            }
            if matches!(
                filter,
                TargetFilter::YourAbilityFrom(_)
                    | TargetFilter::YourAbilityFromOtherLegendaryNoncommander
                    | TargetFilter::YourAbilityFromColorless
                    | TargetFilter::PlaneswalkerLoyalty
                    | TargetFilter::AbilityFromEitherType(_, _)
            ) {
                return st.stack_object(id).is_some_and(|s| {
                    let copying_source = source;
                    let StackKind::Ability {
                        source,
                        ability,
                        triggered,
                        ..
                    } = s.kind
                    else {
                        return false;
                    };
                    if source == ObjectId::NO_SOURCE {
                        return false;
                    }
                    match filter {
                        TargetFilter::PlaneswalkerLoyalty => {
                            // CR 606.2. Copied loyalty abilities still have
                            // the original cost even if nobody paid again.
                            if triggered
                                || !matches!(
                                    st.catalog.ability(ability),
                                    card_model::AbilityDef::Activated {
                                        timing: card_model::Timing::Loyalty,
                                        ..
                                    }
                                )
                            {
                                return false;
                            }
                        }
                        TargetFilter::AbilityFromEitherType(_, _) => {}
                        _ if s.controller != controller => return false,
                        _ => {}
                    }
                    // CR 114.3. A command-zone emblem has no color
                    // or card types, regardless of its creating card.
                    if st.objects.get(&source).is_some_and(|o| o.emblem.is_some()) {
                        return matches!(filter, TargetFilter::YourAbilityFromColorless);
                    }
                    // CR 113.7a, 608.2b. The ability is the target.
                    let fits = |c: &crate::layers::Characteristics| match filter {
                        TargetFilter::YourAbilityFrom(kind) => c.is(*kind),
                        TargetFilter::YourAbilityFromColorless => c.colors.is_empty(),
                        // CR 113.7, 608.2h, 903.3 (2026-11-06). A discarded
                        // cycling card can be the legendary source, too.
                        TargetFilter::YourAbilityFromOtherLegendaryNoncommander => {
                            Some(source) != copying_source
                                && !c.is_commander
                                && c.supertypes.contains(&card_model::Supertype::Legendary)
                        }
                        TargetFilter::AbilityFromEitherType(a, b) => c.is(*a) || c.is(*b),
                        TargetFilter::PlaneswalkerLoyalty => c.is(CardType::Planeswalker),
                        _ => unreachable!(),
                    };
                    if st.still_there(source) {
                        fits(&chars(st, source))
                    } else {
                        s.source_lki.as_ref().is_some_and(fits)
                    }
                });
            }
            // "Target triggered ability you control".
            if let TargetFilter::AbilityOnStack {
                activated,
                triggered,
                yours,
                from_cards,
            } = filter
            {
                return st.stack_object(id).is_some_and(|s| match s.kind {
                    StackKind::Ability {
                        triggered: t,
                        source,
                        ..
                    } => {
                        (if t { *triggered } else { *activated })
                            && (!*yours || s.controller == controller)
                            // An emblem's ability is no card's.
                            && (!*from_cards
                                || (source != ObjectId::NO_SOURCE && st.objects.get(&source).is_none_or(|o| o.emblem.is_none())))
                    }
                    StackKind::Spell => false,
                });
            }
            // CR 400.7 / 608.2b: an object that changed zones is a new object, so a missing
            // id means the target left the zone it was in.
            let Some(o) = st.objects.get(&id) else {
                return false;
            };
            // CR 601.2b–c, 608.2b, 707.10. Preview candidates
            // before announcing X. Retarget and resolve with that X.
            if filter.ceiling_x()
                && this
                    .and_then(|i| st.stack_object(i))
                    .is_some_and(|so| !so.modes.is_empty() && target_x_floor(st, filter, id) > so.x)
            {
                return false;
            }
            match filter {
                // D-358. The one-shot delayed trigger carries the
                // link until this Aura leaves. A later incarnation
                // of either card is a different object (CR 400.7).
                TargetFilter::ReanimatedCreature => {
                    o.zone == Zone::Battlefield
                        && chars(st, id).is(CardType::Creature)
                        && st.delayed.iter().any(|d| {
                            Some(d.source) == this
                                && d.objects == [id]
                                && matches!(
                                    st.catalog.ability(d.ability),
                                    card_model::AbilityDef::Triggered {
                                        when: card_model::Trigger::Leaves(
                                            card_model::ObjFilter::This
                                        ),
                                        ..
                                    }
                                )
                        })
                }
                TargetFilter::YourCreatureExceptSubject => {
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let c = chars(st, id);
                    c.is(CardType::Creature)
                        && c.controller == controller
                        && this
                            .and_then(|stack| st.stack_object(stack))
                            .and_then(|so| so.subject)
                            .is_some_and(|original| original != id)
                }
                TargetFilter::CreatureToughnessAtMostCount(what) => {
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    // CR 608.2b. Recount now, even after the target or
                    // the permanent count changed in response.
                    let c = chars(st, id);
                    c.is(CardType::Creature)
                        && c.toughness.unwrap_or(0).max(0) as u32
                            <= crate::layers::count_matching(
                                st,
                                what,
                                source.unwrap_or(ObjectId::NO_SOURCE),
                                controller,
                                None,
                            )
                }
                TargetFilter::CreatureAtMostArmyPower {
                    nonlegendary,
                    opposing,
                } => {
                    // CR 608.2b, 608.2h. Recheck both powers, using
                    // last known information only for the Army.
                    let Some(so) = this.and_then(|stack| st.stack_object(stack)) else {
                        return false;
                    };
                    let Some(army) = so.subject else { return false };
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let target = chars(st, id);
                    let limit = if st
                        .objects
                        .get(&army)
                        .is_some_and(|x| x.zone == Zone::Battlefield)
                    {
                        chars(st, army).power
                    } else {
                        so.subject_lki.as_ref().and_then(|x| x.power)
                    };
                    target.is(CardType::Creature)
                        && (!*opposing || target.controller != controller)
                        && (!*nonlegendary
                            || !target
                                .supertypes
                                .contains(&card_model::Supertype::Legendary))
                        && target.power.unwrap_or(0) <= limit.unwrap_or(0)
                }
                TargetFilter::AttackingWithLesserPower
                | TargetFilter::DefendersCreatureWithLesserPower => {
                    // CR 508.5, 702.134, 608.2b. Current power at both
                    // checks, source LKI if it has since left.
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let target = chars(st, id);
                    let eligible = if matches!(filter, TargetFilter::AttackingWithLesserPower) {
                        crate::layers::combat_role(st, id).0
                    } else {
                        st.in_game(target.controller)
                            && this
                                .and_then(|stack| st.stack_object(stack))
                                .and_then(|so| so.facts.player)
                                == Some(target.controller)
                    };
                    eligible
                        && target.is(CardType::Creature)
                        && crate::protection::targeting_source(st, this, source)
                            .is_some_and(|from| target.power.unwrap_or(0) < from.power.unwrap_or(0))
                }
                TargetFilter::Creature
                | TargetFilter::CreaturePowerAtMostX {
                    your_graveyard: false,
                } => o.zone == Zone::Battlefield && chars(st, id).is(CardType::Creature),
                TargetFilter::CreaturePowerAtMostX {
                    your_graveyard: true,
                } => {
                    o.zone == Zone::Graveyard
                        && o.owner == controller
                        && !o.is_token
                        && chars(st, id).is(CardType::Creature)
                }
                TargetFilter::Mutate => {
                    // CR 702.140a. This works during planning (the card
                    // isn't on the stack yet), after casting, and on copies.
                    o.zone == Zone::Battlefield
                        && this
                            .and_then(|spell| st.objects.get(&spell))
                            .is_some_and(|spell| spell.owner == o.owner)
                        && {
                            let c = chars(st, id);
                            c.is(CardType::Creature) && !c.has_subtype("Human")
                        }
                }
                TargetFilter::NontokenAttackingPlayer => {
                    let Some(defender) = this
                        .and_then(|id| st.stack_object(id))
                        .and_then(|so| so.facts.attacked_opponent)
                    else {
                        return false;
                    };
                    o.zone == Zone::Battlefield
                        && !o.is_token
                        && chars(st, id).is(CardType::Creature)
                        && st.combat.as_ref().is_some_and(|combat| {
                            combat.attackers.iter().any(|a| {
                                a.attacker == id
                                    && a.defender == defender
                                    && a.attacks_player()
                                    && a.has_destination(st)
                            })
                        })
                }
                TargetFilter::NonlandOfCombatRecipient { kind, at_least } => {
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let c = chars(st, id);
                    !c.is(CardType::Land)
                        && st
                            .combat_damage_types_this_turn
                            .source_count(c.controller, *kind)
                            >= *at_least as usize
                }
                TargetFilter::DamagedPlayersCreature
                | TargetFilter::AttackedPlayersCreature
                | TargetFilter::DamagedPlayersArtifactOrEnchantment
                | TargetFilter::DamagedPlayersPlaneswalkerOrCreature => {
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let c = chars(st, id);
                    let eligible = match filter {
                        TargetFilter::DamagedPlayersArtifactOrEnchantment => {
                            c.is(CardType::Artifact) || c.is(CardType::Enchantment)
                        }
                        TargetFilter::DamagedPlayersPlaneswalkerOrCreature => {
                            c.is(CardType::Creature) || c.is(CardType::Planeswalker)
                        }
                        _ => c.is(CardType::Creature),
                    };
                    eligible
                        && this
                            .and_then(|stack| st.stack_object(stack))
                            .and_then(|so| {
                                if matches!(filter, TargetFilter::AttackedPlayersCreature) {
                                    so.facts.attacked_opponent
                                } else {
                                    so.facts.player
                                }
                            })
                            == Some(c.controller)
                }
                // CR 115.4: "any target" — a creature, player, planeswalker or battle.
                TargetFilter::AnyTarget
                | TargetFilter::DamagedThisTurn
                | TargetFilter::AnyExceptSource
                | TargetFilter::AnyExceptHost
                | TargetFilter::AnyExceptSubject => {
                    let c = chars(st, id);
                    o.zone == Zone::Battlefield
                        && c.card_types.iter().any(CardType::can_be_dealt_damage)
                        && (!matches!(filter, TargetFilter::DamagedThisTurn)
                            || o.damage_history
                                .as_ref()
                                .is_some_and(|h| h.received_this_turn))
                        && (!matches!(filter, TargetFilter::AnyExceptSource) || source != Some(id))
                        && (!matches!(filter, TargetFilter::AnyExceptSubject)
                            || this
                                .and_then(|i| st.stack_object(i))
                                .and_then(|so| so.subject)
                                .is_some_and(|hit| hit != id))
                        && (!matches!(filter, TargetFilter::AnyExceptHost)
                            || crate::protection::targeting_source(st, this, source)
                                .and_then(|s| s.attached_to)
                                != Some(id))
                }
                TargetFilter::Spell => st
                    .stack_object(id)
                    .is_some_and(|s| s.kind == StackKind::Spell),
                TargetFilter::SpellMatching(sel) => {
                    st.stack_object(id).is_some_and(|s| {
                        s.kind == StackKind::Spell
                            && crate::triggers::who_matches(
                                sel.controller,
                                s.controller,
                                controller,
                            )
                    }) && card_matches_for(
                        st,
                        id,
                        o.face,
                        &bind_target(st, sel, source),
                        controller,
                    ) && {
                        let c = chars(st, id);
                        // D-749. Count every permanent of the specified
                        // subtype, even a noncreature or token.
                        let within = match sel.mana_value_test.as_deref() {
                            // CR 601.2b–c, 707.10. A copy and any changed
                            // targets use the original announced value.
                            Some(card_model::ManaValueTest::Exactly(card_model::Amount::X)) => this
                                .and_then(|id| st.stack_object(id))
                                .is_none_or(|so| so.modes.is_empty() || so.x == c.mana_value()),
                            Some(card_model::ManaValueTest::AtMostControlledSubtype(kind)) => {
                                c.mana_value() as usize
                                    <= st
                                        .zones
                                        .battlefield
                                        .iter()
                                        .filter(|&&id| {
                                            let permanent = chars(st, id);
                                            permanent.controller == controller
                                                && permanent.has_subtype(kind)
                                        })
                                        .count()
                            }
                            _ => true,
                        };
                        within
                            && controller_graveyard(st, sel, &c)
                            && (sel.colors.is_empty()
                                || sel.colors.iter().any(|x| c.colors.contains(x)))
                    }
                }
                TargetFilter::OpposingCreatureWithGreaterPower => {
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let c = chars(st, id);
                    c.controller != controller
                        && st.in_game(c.controller)
                        && c.is(CardType::Creature)
                        && crate::protection::targeting_source(st, this, source)
                            .is_some_and(|from| c.power.unwrap_or(0) > from.power.unwrap_or(0))
                }
                TargetFilter::OtherCreatureSharingName | TargetFilter::CreatureSharingName => {
                    if o.zone != Zone::Battlefield
                        || matches!(filter, TargetFilter::OtherCreatureSharingName)
                            && source == Some(id)
                    {
                        return false;
                    }
                    // CR 201.2a, 608.2b. Compare current names, using LKI
                    // for a source no longer on the battlefield.
                    let c = chars(st, id);
                    c.is(CardType::Creature)
                        && crate::protection::targeting_source(st, this, source)
                            .is_some_and(|from| c.shares_name(&from))
                }
                TargetFilter::UniqueName(kind) => {
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    // CR 201.2. Use current names, including copy effects.
                    let c = chars(st, id);
                    c.controller == controller
                        && c.is(*kind)
                        && !st.zones.battlefield.iter().any(|&other| {
                            if other == id {
                                return false;
                            }
                            let other = chars(st, other);
                            other.controller == controller && c.shares_name(&other)
                        })
                }
                // CR 608.2b,h. The player referred to by "another"
                // is fixed. The shared type is checked again. A missing
                // entrant still supplies LKI, but cannot be exchanged.
                TargetFilter::EntrantsSharedTypeExchange => {
                    let Some(so) = this.and_then(|stack| st.stack_object(stack)) else {
                        return false;
                    };
                    let (Some(entrant), Some(chooser)) = (so.subject, so.facts.player) else {
                        return false;
                    };
                    if o.zone != Zone::Battlefield {
                        return false;
                    }
                    let c = chars(st, id);
                    c.controller != chooser
                        && if st.still_there(entrant) {
                            c.shares_card_type(&chars(st, entrant))
                        } else {
                            so.subject_lki
                                .as_ref()
                                .is_some_and(|was| c.shares_card_type(was))
                        }
                }
                TargetFilter::Permanent(selectors)
                | TargetFilter::PermanentChosenByDamagedPlayer(selectors)
                | TargetFilter::PlayerOr(selectors)
                | TargetFilter::OpponentOr(selectors) => {
                    // "Another target permanent": not the ability's source. (A spell
                    // can't target itself anyway, CR 115.5.)
                    let source = source.unwrap_or(ObjectId(u32::MAX));
                    o.zone == Zone::Battlefield && {
                        let c = chars(st, id);
                        let context = this
                            .and_then(|x| st.stack_object(x))
                            .map(|s| crate::layers::BattlefieldContext {
                                player: s.facts.player,
                                attacker: s.subject,
                                last_source: s.source_lki.as_ref(),
                            })
                            .unwrap_or_default();
                        selectors.iter().any(|s| {
                            let exact = matches!(
                                s.mana_value_test.as_deref(),
                                Some(card_model::ManaValueTest::Exactly(card_model::Amount::X))
                            );
                            (!exact
                                || this
                                    .and_then(|id| st.stack_object(id))
                                    .is_none_or(|so| so.modes.is_empty() || so.x == c.mana_value()))
                                && controller_graveyard(st, s, &c)
                                && event_mana_value(st, this, s, || c.mana_value())
                                && context.matches(st, s, &c, o, source, controller)
                        })
                    }
                }
                TargetFilter::AttachableInGraveyard => {
                    o.zone == Zone::Graveyard
                        && controller == o.owner
                        && crate::protection::targeting_source(st, this, source)
                            .and_then(|c| c.attached_to)
                            .is_some_and(|host| {
                                st.still_there(host) && crate::attach::may_attach(st, id, host)
                            })
                }
                // D-989. The owner depends on another slot. The
                // complete selection checks that relationship.
                TargetFilter::TargetPlayersGraveyard => o.zone == Zone::Graveyard && !o.is_token,
                TargetFilter::SpellNonlandPermanentOrGraveyardCard => match o.zone {
                    Zone::Stack => st
                        .stack_object(id)
                        .is_some_and(|s| s.kind == StackKind::Spell),
                    Zone::Battlefield => !chars(st, id).is(CardType::Land),
                    Zone::Graveyard => crate::copy::is_card(o),
                    _ => false,
                },
                TargetFilter::OtherCreatureOrGraveyardCreature
                | TargetFilter::CreatureOrGraveyardCreature => {
                    (matches!(filter, TargetFilter::CreatureOrGraveyardCreature)
                        || Some(id) != source)
                        && (o.zone == Zone::Battlefield
                            || (o.zone == Zone::Graveyard && crate::copy::is_card(o)))
                        && chars(st, id).is(CardType::Creature)
                }
                TargetFilter::PermanentOrSuspended => {
                    o.zone == Zone::Battlefield || crate::triggers::suspend_condition(st, id, false)
                }
                TargetFilter::EventPlayersGraveyard { cards, defender } => {
                    // CR 508.5, 508.7. A different creature can have
                    // supplied the attack. Its last defender can change
                    // while the trigger waits. A damage recipient cannot.
                    o.zone == Zone::Graveyard
                        && this
                            .and_then(|stack| st.stack_object(stack))
                            .and_then(|so| {
                                if *defender {
                                    so.subject
                                        .or(source)
                                        .and_then(|id| st.combat.as_ref()?.defending_player(id))
                                        .or(so.facts.player)
                                } else {
                                    so.facts.player
                                }
                            })
                            == Some(o.owner)
                        && card_matches(st, id, &bind_target(st, cards, source))
                        && !(cards.other && Some(id) == source)
                }
                TargetFilter::DamagedPlayersCard => {
                    if o.zone != Zone::Graveyard
                        || this
                            .and_then(|stack| st.stack_object(stack))
                            .and_then(|so| so.facts.player)
                            != Some(o.owner)
                    {
                        return false;
                    }
                    let c = chars(st, id);
                    c.is_permanent_type() && !c.is(CardType::Land)
                }
                TargetFilter::OtherGraveyardCreatureWithLesserToughness
                | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. } => {
                    // CR 400.7, 603.6c, 608.2b. Exclude this death's
                    // new objects, including any separated components.
                    let Some(so) = this.and_then(|stack| st.stack_object(stack)) else {
                        return false;
                    };
                    let Some(was) = &so.subject_lki else {
                        return false;
                    };
                    if o.zone != Zone::Graveyard
                        || o.owner != controller
                        || so.facts.moved == Some(id)
                        || so.remembered.contains(&id)
                    {
                        return false;
                    }
                    let now = chars(st, id);
                    if !now.is(CardType::Creature) {
                        return false;
                    }
                    if let TargetFilter::OtherGraveyardCreatureAtMostDyingPower { excluded } =
                        filter
                    {
                        crate::copy::is_card(o)
                            && !now.has_subtype(excluded.name())
                            && now.power.unwrap_or(0) <= was.power.unwrap_or(0)
                    } else {
                        now.toughness.unwrap_or(0) < was.toughness.unwrap_or(0)
                    }
                }
                TargetFilter::GraveyardSpellOrExiledFlashback => {
                    if o.owner != controller || !crate::copy::is_face_up_card(o) {
                        return false;
                    }
                    match o.zone {
                        Zone::Graveyard => {
                            let c = chars(st, id);
                            c.is(CardType::Instant) || c.is(CardType::Sorcery)
                        }
                        // CR 702.34a. Check the ability on this object in exile.
                        // Graveyard casting permissions do not count.
                        Zone::Exile => chars(st, id).abilities.iter().any(|&a| {
                            use card_model::{AbilityDef, AltCost, AltKind};
                            matches!(
                                st.catalog.ability(a),
                                AbilityDef::AlternativeCost(AltCost {
                                    kind: AltKind::Flashback | AltKind::CommanderReducedFlashback,
                                    ..
                                })
                            )
                        }),
                        _ => false,
                    }
                }
                TargetFilter::FaceUpExiledCard => {
                    o.zone == Zone::Exile && crate::copy::is_face_up_card(o)
                }
                // CR 400.7, 603.12. Membership is local to the
                // trigger on the stack, not a property of the card.
                TargetFilter::CreatureExiledThisWay => {
                    o.zone == Zone::Exile
                        && crate::copy::is_face_up_card(o)
                        && this
                            .and_then(|object| st.stack_object(object))
                            .is_some_and(|stack| stack.remembered.contains(&id))
                        && chars(st, id).is(CardType::Creature)
                }
                TargetFilter::LinkedExiledCreature
                | TargetFilter::LinkedExiledAtX
                | TargetFilter::LinkedCreatureAtX => {
                    let Some(crate::objects::SpecialExile::Linked {
                        source: exiler,
                        ability,
                    }) = o.special_exile
                    else {
                        return false;
                    };
                    if o.zone != Zone::Exile
                        || !crate::copy::is_face_up_card(o)
                        || Some(exiler) != source
                        || ability.granted
                        || ability.gained_from.is_some()
                        || (matches!(
                            filter,
                            TargetFilter::LinkedExiledCreature | TargetFilter::LinkedCreatureAtX
                        ) && !chars(st, id).is(CardType::Creature))
                    {
                        return false;
                    }
                    // During the activation preview use the source's
                    // current ability. On the stack that ability retains
                    // its link even if the source has since left.
                    if let Some(stack) = this.and_then(|object| st.stack_object(object)) {
                        if matches!(
                            filter,
                            TargetFilter::LinkedExiledAtX | TargetFilter::LinkedCreatureAtX
                        ) && !stack.modes.is_empty()
                            && stack.x != chars(st, id).mana_value()
                        {
                            return false;
                        }
                        matches!(stack.kind,StackKind::Ability{ability:a,..} if a.card==ability.card && a.gained_from.is_none() && !a.granted)
                    } else {
                        st.objects.contains_key(&exiler)
                            && crate::layers::abilities(st, exiler)
                                .iter()
                                .any(|(id, def)| {
                                    st.catalog.printed_text(id.card)
                                        == st.catalog.printed_text(ability.card)
                                        && !id.granted
                                        && id.gained_from.is_none()
                                        && matches!(def, card_model::AbilityDef::Activated { .. })
                                })
                    }
                }
                TargetFilter::CardInGraveyard { cards, whose } => {
                    // D-788, D-1876. Before X is announced, each
                    // eligible target supplies a possible value. Keep
                    // that X if the target changes or disappears.
                    if let Some(offset) = filter.mana_value_x_offset() {
                        let Some(x) = chars(st, id).mana_value().checked_sub(offset) else {
                            return false;
                        };
                        if this
                            .and_then(|i| st.stack_object(i))
                            .is_some_and(|so| !so.modes.is_empty() && so.x != x)
                        {
                            return false;
                        }
                    }
                    if !event_mana_value(st, this, cards, || chars(st, id).mana_value()) {
                        return false;
                    }
                    // D-2182, CR 603.12. Use the parent payment, including
                    // zero, at target selection and again on resolution.
                    if matches!(
                        cards.mana_value_test.as_deref(),
                        Some(card_model::ManaValueTest::Exactly(
                            card_model::Amount::TriggeringAmount
                        ))
                    ) && this
                        .and_then(|id| st.stack_object(id))
                        .is_none_or(|so| so.facts.amount != chars(st, id).mana_value())
                    {
                        return false;
                    }
                    // D-748. Keep the comparison signed. A negative
                    // power excludes even a card of mana value zero.
                    match cards.mana_value_test.as_deref() {
                        Some(
                            test @ (card_model::ManaValueTest::AtMostSourcePower
                            | card_model::ManaValueTest::BelowSourcePower),
                        ) if crate::protection::targeting_source(st, this, source).is_none_or(
                            |from| {
                                let mv = i64::from(chars(st, id).mana_value());
                                let power = i64::from(from.power.unwrap_or(0));
                                mv > power
                                    || (mv == power
                                        && matches!(
                                            test,
                                            card_model::ManaValueTest::BelowSourcePower
                                        ))
                            },
                        ) =>
                        {
                            return false;
                        }
                        // CR 110.4a, 601.2c, 608.2b. Include the
                        // subject itself and lands in the count.
                        Some(card_model::ManaValueTest::AtMostGraveyardPermanents) => {
                            let needed = chars(st, id).mana_value() as usize;
                            let grave = &st.zones.graveyards[controller.index()];
                            if needed > grave.len()
                                || grave
                                    .iter()
                                    .filter(|&&card| {
                                        crate::copy::is_card(st.object(card))
                                            && chars(st, card).is_permanent_type()
                                    })
                                    .take(needed)
                                    .count()
                                    < needed
                            {
                                return false;
                            }
                        }
                        Some(card_model::ManaValueTest::AtMostLifeLost)
                            if chars(st, id).mana_value()
                                > st.player(controller).life_lost_this_turn =>
                        {
                            return false;
                        }
                        Some(card_model::ManaValueTest::AtMostLifeGained)
                            if chars(st, id).mana_value()
                                > st.player(controller).life_gained_this_turn =>
                        {
                            return false;
                        }
                        _ => {}
                    }
                    // CR 603.3d, 608.2b,h. The same stack object's
                    // last known subject sets the limit at announcement,
                    // while changing targets and again on resolution.
                    use card_model::ManaValueTest::{LessThanDeparted, LessThanDepartedOther};
                    if let Some(test @ (LessThanDeparted | LessThanDepartedOther)) =
                        cards.mana_value_test.as_deref()
                    {
                        let Some(so) = this.and_then(|id| st.stack_object(id)) else {
                            return false;
                        };
                        // CR 400.7e. A copy can become a cheaper card.
                        // Exclude only this death's new graveyard object.
                        if (matches!(test, LessThanDepartedOther) && so.facts.moved == Some(id))
                            || so
                                .subject_lki
                                .as_ref()
                                .is_none_or(|was| chars(st, id).mana_value() >= was.mana_value())
                        {
                            return false;
                        }
                    }
                    o.zone == Zone::Graveyard
                        && match whose {
                            card_model::Who::Any => true,
                            card_model::Who::You => o.owner == controller,
                            card_model::Who::Opponent => o.owner != controller,
                        }
                        && card_matches(st, id, &bind_target(st, cards, source))
                        // CR 400.7e. "Another" also excludes the
                        // object this source became in the graveyard
                        // on its own death. Other copies are legal.
                        && !(cards.other && (Some(id) == source || this
                            .and_then(|stack|st.stack_object(stack))
                            .is_some_and(|so|source.is_some() && so.subject==source && so.facts.moved==Some(id))))
                }
                TargetFilter::Player
                | TargetFilter::PlayerHitBySource
                | TargetFilter::PlayerOtherThanCaster
                | TargetFilter::Opponent
                | TargetFilter::OnStack { .. }
                | TargetFilter::Targeting { .. }
                | TargetFilter::SpellOrPermanent { .. }
                | TargetFilter::SingleTargetInstantOrSorcery
                | TargetFilter::TargetsOnlyOneCreature
                | TargetFilter::TargetsOnlyOnePermanentOrPlayer
                | TargetFilter::StackAlternatives { .. }
                | TargetFilter::WithTargets
                | TargetFilter::InstantSorceryOrAbility
                | TargetFilter::YourAbilityFromOtherLegendaryNoncommander
                | TargetFilter::YourAbilityFromColorless
                | TargetFilter::PlaneswalkerLoyalty
                | TargetFilter::AbilityFromEitherType(_, _)
                | TargetFilter::YourAbilityFrom(_)
                | TargetFilter::AbilityOnStack { .. } => false,
            }
        }
    }
}

/// "Target creature card of the chosen type": the choice of the ability's source (CR
/// 607.2d).
fn bind_target<'a>(
    st: &GameState,
    sel: &'a card_model::Selector,
    source: Option<ObjectId>,
) -> alloc::borrow::Cow<'a, card_model::Selector> {
    match source {
        Some(source) => crate::chosen::bind_for(st, sel, source),
        None => alloc::borrow::Cow::Borrowed(sel),
    }
}

/// Is the card `id` (in a graveyard, hand, library…) one of the cards `sel` names? What
/// a card has wherever it is (CR 109.2) is compared: its types, colors, mana value, name,
/// power and toughness… Whose card it is isn't asked here (`controller` and `other` are
/// the caller's business).
pub fn card_matches(st: &GameState, id: ObjectId, sel: &card_model::Selector) -> bool {
    card_matches_as(st, id, st.object(id).face, sel)
}

/// [`card_matches`] for the card with face `face` up: what a rule that lets a player play
/// or cast "a land card" / "creature spells" from a zone looks at for the face they would
/// play or cast (CR 601.3e, 712.8c, 712.9).
pub fn card_matches_as(st: &GameState, id: ObjectId, face: u8, sel: &card_model::Selector) -> bool {
    card_characteristics_match(st, id, face, sel, None)
}

/// D-659. When the listener or targeting ability supplies a point
/// of view, compare ownership to that player (CR 108.3, 109.5).
/// "From your graveyard" likewise refers to that player even if
/// the spell belongs to another player.
pub(crate) fn card_matches_for(
    st: &GameState,
    id: ObjectId,
    face: u8,
    sel: &card_model::Selector,
    you: PlayerId,
) -> bool {
    card_characteristics_match(st, id, face, sel, Some(you))
}

fn card_characteristics_match(
    st: &GameState,
    id: ObjectId,
    face: u8,
    sel: &card_model::Selector,
    viewer: Option<PlayerId>,
) -> bool {
    let c = crate::layers::chars_as(st, id, face);
    let o = st.object(id);
    let you = viewer.unwrap_or(o.owner);
    let mana_test = if sel.mana_test == Some(card_model::ManaTest::HasActivatedAbility) {
        if !crate::layers::has_activated_ability(st, &c) {
            return false;
        }
        None
    } else {
        sel.mana_test
    };
    let what = card_model::Selector {
        mana_test,
        controller: card_model::Who::Any,
        owner: if viewer.is_some() {
            sel.owner
        } else {
            card_model::Who::Any
        },
        other: false,
        ..sel.clone()
    };
    crate::layers::matches_parts(
        &what,
        &c,
        crate::layers::Facts {
            id,
            controller: o.owner,
            owner: o.owner,
            is_token: o.is_token,
            tapped: false,
            attacking: false,
            blocking: false,
            arrival: crate::layers::Arrival::of(st, o.arrived),
        },
        id,
        you,
    )
}

/// CR 202.3e, 603.3d, 608.2b,h (2026-11-06). The entering
/// permanent, which can differ from the ability's source, may
/// have copied something or left since targets were chosen.
fn event_mana_value(
    st: &GameState,
    this: Option<ObjectId>,
    selector: &card_model::Selector,
    value: impl FnOnce() -> u32,
) -> bool {
    use card_model::{Amount, ManaValueTest};
    let ability = || this.and_then(|id| st.stack_object(id));
    // D-2199. CR 120.4b, 400.7d. A combat hit carries the
    // post-prevention damage. An entrant keeps its casting payment
    // even when the ability has to use the source's last known state.
    match selector.mana_value_at_most.as_deref() {
        Some(Amount::TriggeringAmount) => {
            return ability().is_some_and(|so| value() <= so.facts.amount);
        }
        Some(a @ Amount::CastTotalManaSpent) => {
            return ability().is_some_and(|so| {
                let StackKind::Ability { source, .. } = so.kind else {
                    return false;
                };
                value()
                    <= crate::layers::count_amount_from(
                        st,
                        a,
                        source,
                        so.controller,
                        so.source_lki.as_ref(),
                    )
            });
        }
        _ => {}
    }
    match selector.mana_value_test.as_deref() {
        Some(ManaValueTest::LessThan(Amount::EnteringManaValue)) => ability().is_some_and(|so| {
            let bound = so
                .subject
                .filter(|id| {
                    st.objects
                        .get(id)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                })
                .map(|id| chars(st, id).mana_value())
                .or_else(|| so.subject_lki.as_ref().map(|c| c.mana_value()));
            bound.is_some_and(|limit| value() < limit)
        }),
        Some(ManaValueTest::Exactly(Amount::TriggeringSpellManaValue)) => {
            ability().is_some_and(|so| value() == so.facts.spell_value(st, so.subject))
        }
        Some(ManaValueTest::AtMostTriggeringSpellManaValue) => {
            ability().is_some_and(|so| value() <= so.facts.spell_value(st, so.subject))
        }
        _ => true,
    }
}

/// CR 608.2b, 202.3e. Use the actual spell or permanent,
/// including X on the stack, and its current controller.
fn controller_graveyard(
    st: &GameState,
    s: &card_model::Selector,
    c: &crate::layers::Characteristics,
) -> bool {
    !matches!(
        s.mana_value_test.as_deref(),
        Some(card_model::ManaValueTest::AtMostControllerGraveyard)
    ) || c.mana_value() as usize <= st.zones.graveyards[c.controller.index()].len()
}

/// Every legal choice for `filter`, in stable order: objects by stack/battlefield order
/// (timestamp order), then players by seat (CLAUDE.md invariant 5).
pub fn candidates(
    st: &GameState,
    filter: &TargetFilter,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
) -> Vec<Target> {
    candidates_at_x(st, filter, controller, this, source, None)
}

pub(crate) fn candidates_at_x(
    st: &GameState,
    filter: &TargetFilter,
    controller: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
    spell_x: Option<u32>,
) -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    match filter {
        TargetFilter::SpellOrPermanent { .. } => {
            out.extend(st.stack.iter().map(|s| Target::Object(s.id)));
            out.extend(st.zones.battlefield.iter().copied().map(Target::Object));
        }
        TargetFilter::Spell
        | TargetFilter::SpellMatching(_)
        | TargetFilter::OnStack { .. }
        | TargetFilter::Targeting { .. }
        | TargetFilter::SingleTargetInstantOrSorcery
        | TargetFilter::TargetsOnlyOneCreature
        | TargetFilter::TargetsOnlyOnePermanentOrPlayer
        | TargetFilter::StackAlternatives { .. }
        | TargetFilter::WithTargets
        | TargetFilter::InstantSorceryOrAbility
        | TargetFilter::YourAbilityFromOtherLegendaryNoncommander
        | TargetFilter::YourAbilityFromColorless
        | TargetFilter::PlaneswalkerLoyalty
        | TargetFilter::AbilityFromEitherType(_, _)
        | TargetFilter::YourAbilityFrom(_)
        | TargetFilter::AbilityOnStack { .. } => {
            out.extend(st.stack.iter().map(|s| Target::Object(s.id)))
        }
        TargetFilter::AnyTarget
        | TargetFilter::DamagedThisTurn
        | TargetFilter::AnyExceptSource
        | TargetFilter::AnyExceptHost
        | TargetFilter::AnyExceptSubject
        | TargetFilter::ReanimatedCreature
        | TargetFilter::AttackingWithLesserPower
        | TargetFilter::DefendersCreatureWithLesserPower
        | TargetFilter::CreatureAtMostArmyPower { .. }
        | TargetFilter::YourCreatureExceptSubject
        | TargetFilter::CreatureToughnessAtMostCount(_)
        | TargetFilter::DamagedPlayersCreature
        | TargetFilter::DamagedPlayersArtifactOrEnchantment
        | TargetFilter::DamagedPlayersPlaneswalkerOrCreature
        | TargetFilter::AttackedPlayersCreature
        | TargetFilter::NonlandOfCombatRecipient { .. }
        | TargetFilter::NontokenAttackingPlayer
        | TargetFilter::Mutate
        | TargetFilter::Creature
        | TargetFilter::CreaturePowerAtMostX {
            your_graveyard: false,
        }
        | TargetFilter::Permanent(_)
        | TargetFilter::PermanentChosenByDamagedPlayer(_)
        | TargetFilter::EntrantsSharedTypeExchange
        | TargetFilter::OtherCreatureSharingName
        | TargetFilter::CreatureSharingName
        | TargetFilter::UniqueName(_)
        | TargetFilter::OpposingCreatureWithGreaterPower
        | TargetFilter::PlayerOr(_)
        | TargetFilter::OpponentOr(_) => {
            out.extend(st.zones.battlefield.iter().map(|&id| Target::Object(id)));
        }
        TargetFilter::PermanentOrSuspended => {
            out.extend(
                st.zones
                    .battlefield
                    .iter()
                    .chain(&st.zones.exile)
                    .copied()
                    .map(Target::Object),
            );
        }
        TargetFilter::LinkedExiledCreature
        | TargetFilter::LinkedExiledAtX
        | TargetFilter::CreatureExiledThisWay
        | TargetFilter::FaceUpExiledCard
        | TargetFilter::LinkedCreatureAtX => {
            out.extend(st.zones.exile.iter().copied().map(Target::Object));
        }
        TargetFilter::AttachableInGraveyard
        | TargetFilter::DamagedPlayersCard
        | TargetFilter::EventPlayersGraveyard { .. }
        | TargetFilter::TargetPlayersGraveyard
        | TargetFilter::CreaturePowerAtMostX {
            your_graveyard: true,
        }
        | TargetFilter::CardInGraveyard { .. }
        | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
        | TargetFilter::OtherGraveyardCreatureWithLesserToughness
        | TargetFilter::GraveyardSpellOrExiledFlashback
        | TargetFilter::SpellNonlandPermanentOrGraveyardCard
        | TargetFilter::CreatureOrGraveyardCreature
        | TargetFilter::OtherCreatureOrGraveyardCreature => {
            if matches!(filter, TargetFilter::SpellNonlandPermanentOrGraveyardCard) {
                out.extend(st.stack.iter().map(|s| Target::Object(s.id)));
            }
            if matches!(
                filter,
                TargetFilter::OtherCreatureOrGraveyardCreature
                    | TargetFilter::CreatureOrGraveyardCreature
                    | TargetFilter::SpellNonlandPermanentOrGraveyardCard
            ) {
                out.extend(st.zones.battlefield.iter().copied().map(Target::Object));
            }
            if matches!(filter, TargetFilter::GraveyardSpellOrExiledFlashback) {
                out.extend(st.zones.exile.iter().copied().map(Target::Object));
            }
            // Graveyards in seat order, each from the bottom up.
            for p in 0..st.num_players() {
                let cards = st.zones.list(Zone::Graveyard, PlayerId(p as u8));
                out.extend(cards.iter().map(|&id| Target::Object(id)));
            }
        }
        TargetFilter::PlayerHitBySource
        | TargetFilter::Player
        | TargetFilter::Opponent
        | TargetFilter::PlayerOtherThanCaster => {}
    }
    if filter.allows_players() {
        out.extend((0..st.num_players()).map(|i| Target::Player(PlayerId(i as u8))));
    }
    out.retain(|t| is_legal_at_x(st, filter, *t, controller, this, source, spell_x));
    out
}
