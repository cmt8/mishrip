//! Mana abilities (CR 605) beyond "{T}: Add one mana" (D-066): the ways a player can make
//! mana now, whether a cost can be paid with them (the planner), what to offer while
//! paying, and activating one. Text: docs/rules-notes/605-mana-abilities-costs-and-yields.md.
//!
//! **The planner** answers "can `p` pay this cost, with what is in their pool and the mana
//! abilities they could activate?" (D-019: nothing is offered that can't be completed).
//! It works on a snapshot of the mana abilities ([`ManaWay`]) and is exact for the ways
//! the engine knows, under one conservative rule (D-066): the mana *cost* of a mana
//! ability (a Signet's `{1}`) is paid from the pool or from abilities that cost no mana —
//! never from the mana another mana-costing ability makes (a chain of Signets each paying
//! for the next is not found). Everything is one bipartite matching between units of mana
//! wanted (each symbol of the cost, each symbol of the chosen abilities' costs) and units
//! of mana that could be had; which mana-costing or sacrificing abilities to use is
//! enumerated around it.
//!
//! **Offering choices.** While paying, an activation (and each choice inside one: what to
//! sacrifice, which floating mana pays its own cost, the type of each mana it makes) is
//! offered only if the cost stays payable afterwards. For a plain tap the planner's
//! snapshot is updated directly; for anything that sacrifices, costs mana or life, or makes
//! mana of several types, the activation is tried on a copy of the game and the snapshot
//! is rebuilt from it — exactly what the next step will see.

mod counter_sacrifices;
use super::cast::{
    Payee, PoolKind, SpendOn, activation_groups, can_tap_for_ability, identity_mask, may_spend,
    nongeneric_pool, restriction, sacrifice_candidates, spend_is_a_choice, tap_candidates,
    usable_pool,
};
use super::resolve::ResolveFrame;
use super::{ApplyFrame, Flow, Frame, Input};
use crate::actions::{GameAction, execute, move_object};
use crate::decision::{ChoiceKind, OptionDesc, Primitive};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{abilities, chars, controller_of};
use crate::mana::{ManaMask, ManaPool, ManaRequirement, ManaType, mask_of, types_in};
use crate::replacement::{MoveCause, Proposed};
use crate::state::GameState;
use crate::triggers;
use crate::zones::{LibraryPosition, Zone};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AbilityId, CardType, Cost, CostChoice, CounterKind, Effect, ManaProduce,
};
use counter_sacrifices::CounterSacrifices;
use serde::{Deserialize, Serialize};

/// CR 107.14, 122.1. None identifies the activating player, whose
/// energy is shared by all their sources. The available amount excludes
/// energy already reserved by the announced spell or ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CounterPayment {
    object: Option<ObjectId>,
    kind: CounterKind,
    n: u32,
    available: u32,
    /// D-1159. A single tap can remove any number up to n.
    variable: bool,
    /// D-1374. Optional availability, mandatory effect. Forecast
    /// depletion for an outer payment but never charge upfront.
    after_mana: bool,
}

impl CounterPayment {
    /// For a variable tap the planner tries quantities, not activations.
    fn spent(self, uses: u32) -> u32 {
        if self.variable { uses } else { self.n * uses }
    }

    fn pay(self, st: &mut GameState, player: PlayerId) {
        let Self {
            object, kind, n, ..
        } = self;
        if n == 0 {
            return;
        }
        let action = match object {
            None => GameAction::RemovePlayerCounters { player, kind, n },
            Some(object) => GameAction::RemoveCounters { object, kind, n },
        };
        execute(st, action);
    }
}

impl PayGoal {
    fn graveyard_minimum(&self) -> Option<u32> {
        self.evidence.or(self.historic_minimum)
    }

    fn spend_on(&self) -> Option<SpendOn> {
        self.payee.map(|payee| SpendOn {
            payee,
            contains_x: self.contains_x,
            priced_x: self.priced_x,
            outer: true,
            class_level_up: self.class_level_up,
            equip: self.equip,
        })
    }
}

/// Every mana type.
const ALL: ManaMask = 0b11_1111;
/// A unit that pays only generic mana: a creature or artifact tapped for convoke or
/// improvise pays `{1}` (or a mana of its color), never `{C}` (CR 702.51a, 702.126a).
/// Every generic unit wanted accepts it.
const GENERIC: ManaMask = 1 << 6;
/// CR 601.2h. This is a means of payment that only a
/// black symbol accepts. Generic mana can never use it.
const BLACK_LIFE: ManaMask = 1 << 7;
const BLACK: ManaMask = 1 << (ManaType::Black as usize);

fn has_black(req: &ManaRequirement) -> bool {
    req.specific[ManaType::Black.index()] > 0
        || crate::mana::HYBRID_PAIRS
            .into_iter()
            .zip(req.hybrid)
            .any(|((a, b), count)| count > 0 && [a, b].contains(&ManaType::Black.index()))
}

/// D-458. Each applicable life-loss replacement doubles the
/// amount. The payer only needs the printed life price now.
/// Leave enough for later payments after these earlier losses.
fn loss_factor(st: &GameState, player: PlayerId) -> i64 {
    let pending = crate::replacement::Pending {
        event: Proposed::LoseLife { player, amount: 1 },
        applied: Vec::new(),
    };
    crate::replacement::applicable(st, &pending)
        .iter()
        .fold(1i64, |n, _| n.saturating_mul(2))
}

/// What one activation makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Yield {
    /// `count` mana, all of ONE type chosen from `mask`.
    One { mask: ManaMask, count: u32 },
    /// One mana per entry, each of a type chosen from its own mask ("{U}{B}", "two mana
    /// in any combination of colors").
    Units(Vec<ManaMask>),
}

impl Yield {
    fn count(&self) -> u32 {
        match self {
            Yield::One { count, .. } => *count,
            Yield::Units(v) => v.len() as u32,
        }
    }

    /// The choices for the first mana it makes (what `OptionDesc::TapForMana::mana` says).
    fn first(&self) -> ManaMask {
        match self {
            Yield::One { mask, .. } => *mask,
            Yield::Units(v) => v.first().copied().unwrap_or(0),
        }
    }
}

/// CR 106.6: what a unit can pay within this plan. In particular, a
/// Powerstone can pay for a filter's activation while casting a spell
/// it couldn't pay for directly (CR 111.10h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ManaUse {
    Both,
    GoalOnly,
    ActivationOnly,
    /// D-1230. A colored or required colorless slot in either cost.
    NonGeneric,
    /// CR 701.67b. A direct payment limited to the waterbend component.
    Waterbend,
}

impl ManaUse {
    /// Where a restricted unit, whether already floating or just
    /// proposed, could be spent within this payment.
    fn restricted(
        st: &GameState,
        p: PlayerId,
        r: &card_model::ManaRestriction,
        chosen: &[card_model::Chosen],
        payee: Option<SpendOn>,
    ) -> Option<Self> {
        if r.cant_pay_generic {
            return Some(Self::NonGeneric);
        }
        let goal = payee.is_some_and(|what| may_spend(st, p, r, chosen, what));
        match (goal, r.cant_cast_nonartifact) {
            (true, true) => Some(Self::Both),
            (true, false) => Some(Self::GoalOnly),
            (false, true) => Some(Self::ActivationOnly),
            (false, false) => None,
        }
    }

    fn unit(self, mask: ManaMask) -> Have {
        match self {
            Self::Both => Have::both(mask),
            Self::GoalOnly => Have::new(mask, 0),
            Self::ActivationOnly => Have::new(0, mask),
            Self::NonGeneric => Have {
                nongeneric: true,
                ..Have::both(mask)
            },
            // The activation channel never pays generic with a tap.
            // Use its spare bit to preserve a waterbend alternative
            // when merging all uses of a single permanent.
            Self::Waterbend => Have::new(0, GENERIC),
        }
    }

    fn add(self, plan: &mut PlanInput, mana: ManaType, count: u32) {
        match self {
            Self::Both => plan.pool.add(mana, count),
            Self::GoalOnly => plan.restricted.add(mana, count),
            Self::ActivationOnly | Self::NonGeneric => {
                plan.add_bundle(self.unit(1 << mana.index()), count)
            }
            Self::Waterbend => unreachable!("waterbend never produces mana"),
        }
    }
}

/// One way to make mana now: one mana ability of one permanent. A permanent's plain
/// "{T}: Add one mana" abilities (including what its basic land types give it) are merged
/// into one way with `ability: None`; ways with the same `id` follow each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManaWay {
    pub id: ObjectId,
    pub ability: Option<AbilityId>,
    /// `{T}` in its cost: tapping the permanent for one way excludes the others.
    pub tap: bool,
    /// D-2106. How many {Q} activations this tapped permanent
    /// can fund before it would need to be tapped again.
    untap: Option<u32>,
    /// "Sacrifice this" in the cost or after production
    /// when removing the last counter (D-535).
    pub sac_self: bool,
    /// CR 602.2a. Consume the card itself from hand. No tap.
    exile_hand: bool,
    /// The mana in its cost (a Signet's `{1}`).
    pub cost: ManaRequirement,
    /// D-1333. Some(0) still consumes the discount. Other payments,
    /// including convoke with an artifact, leave it available.
    first_artifact: Option<u32>,
    /// D-252b. A repeatable payment of mana for one mana, including
    /// when a discount brings the actual cost to zero.
    filter: bool,
    /// CR 701.10f. Determine output after payment, not at announcement.
    double_pool: bool,
    /// CR 608.2d. No color is announced by the activator.
    recipient_chooses: bool,
    /// D-403. Once per turn without tapping or sacrificing.
    limited: bool,
    /// D-252. A repeatable removal or a tap plus energy.
    counters: Option<CounterPayment>,
    /// Life paid as part of its cost (CR 119.4).
    pub life: u32,
    /// Damage and life loss its effect does to its controller (a pain land's 1 damage).
    pub risk: u32,
    /// Objects to move as a cost. D-523 uses hand cards
    /// for a discard, otherwise sacrifice permanents.
    pub sac: Option<(u32, Vec<ObjectId>)>,
    discard: bool,
    exile_creature: bool,
    /// D-239. A set of permanents to tap, separate from a tap symbol.
    taps: Option<(u32, Vec<ObjectId>)>,
    /// D-1304. A single activation tapping an announced number of tokens.
    tap_x: bool,
    /// D-1307. The sacrifice slot can instead use three graveyard cards.
    forage: bool,
    /// D-1660. Cards exiled from the graveyard, mandatory except
    /// when a forage activation chooses the Food alternative.
    grave_cards: usize,
    pub yields: Yield,
    /// D-407. Only affects the original output. A sacrifice
    /// during activation can remove a multiplier before production.
    scales: Vec<(ObjectId, u32)>,
    /// D-1436. Keep the ability's original output for choices
    /// and the replacement event. Project the final output to pay.
    reducers: Vec<ObjectId>,
    /// Where this ability's own mana is usable in this plan.
    usage: ManaUse,
    /// Whether it can be activated, or how much it makes, depends on other permanents
    /// ("activate only if", "for each", "could produce").
    pub dependent: bool,
    /// Nothing but `{T}` (and maybe "sacrifice this") for mana of one chosen type: done
    /// in one step (`tap_for_mana`), as before D-066.
    pub simple: bool,
    /// Not a mana ability: tapping the creature or artifact pays one mana of the spell's
    /// cost itself (convoke, improvise: CR 702.51a, 702.126a). Offered as
    /// `OptionDesc::TapToPay`.
    pub pays: bool,
    /// D-415. If a permanent supplies this payment method,
    /// it must remain until mana activations have ended.
    grant: Option<ObjectId>,
    /// CR 605.1b, 106.12a (D-102): mana triggered mana abilities add for this player when
    /// it is tapped for mana — one unit each, of a type from its mask.
    /// A D-413 bonus requires its ability to remain on
    /// its source until the land has actually added mana.
    pub extra: Vec<(Option<ObjectId>, ManaMask)>,
    /// … and how many add "one mana of any type that [it] produced".
    pub same: u32,
    /// Its mana carries what its ability says about it (CR 106.6, D-110): a restriction
    /// and/or riders. Added with `GameAction::AddCarriedMana`; never merged
    /// into a permanent's plain way.
    pub carries: bool,
}

impl ManaWay {
    /// D-1455. The mana value in the chosen sacrifice's last
    /// battlefield characteristics fixes the number of units.
    fn counts_sacrifice(&self, st: &GameState) -> bool {
        self.sac.is_some() && self.ability.is_some_and(|a|
            matches!(st.catalog.ability(a),AbilityDef::Mana{produce,..} if produce.counts_sacrificed_value()))
    }

    fn exiles_graveyard(&self, chosen: usize) -> bool {
        self.grave_cards > 0 && chosen == self.grave_cards
    }

    /// D-993. A stat counter payment uses the per-turn activation
    /// allowance even when the source is already tapped.
    fn placement(&self, st: &GameState) -> Option<(CounterKind, u32)> {
        if self.limited
            && let AbilityDef::Mana { cost, .. } = st.catalog.ability(self.ability?)
        {
            return cost.add_counters;
        }
        None
    }

    fn restore_artifact_price(&mut self) {
        if let Some(cut) = self.first_artifact.take() {
            self.cost.generic += cut;
        }
    }

    fn first_discount(&self) -> bool {
        self.first_artifact.is_some_and(|n| n > 0)
    }

    fn variable_max(&self) -> Option<u32> {
        if self.tap_x {
            return Some(self.taps.as_ref().expect("token tap").1.len() as u32);
        }
        self.counters.filter(|c| c.variable).map(|p| p.available)
    }

    /// D-1159, D-1304. Bind the variable cost and output together.
    fn with_x(&self, x: u32) -> Self {
        let mut way = self.clone();
        debug_assert!(self.variable_max().is_some_and(|max| x <= max));
        if way.tap_x {
            way.taps.as_mut().expect("token tap").0 = x;
        } else {
            way.counters.as_mut().expect("variable counter payment").n = x;
        }
        if x == 0 {
            way.yields = Yield::One { mask: 0, count: 0 };
            way.extra.clear();
            way.same = 0;
        } else {
            match &mut way.yields {
                Yield::One { count, .. } => *count = x,
                Yield::Units(types) => types.truncate(x as usize),
            }
        }
        way
    }

    fn colorless(&self) -> Option<u32> {
        crate::replacement::colorless_output(
            self.yields.count(),
            self.reducers.len(),
            self.scales.iter().map(|&(_, n)| n),
        )
    }

    fn factor(&self) -> u32 {
        self.colorless()
            .unwrap_or_else(|| self.scales.iter().fold(1, |a, &(_, n)| a.saturating_mul(n)))
    }

    fn projected(&self) -> Option<Yield> {
        self.colorless().map(|_| Yield::One {
            mask: colorless(),
            count: 1,
        })
    }

    fn own_units(&self) -> u32 {
        self.projected().as_ref().unwrap_or(&self.yields).count()
    }

    fn plan_count(&self) -> u32 {
        self.plan_yield()
            .count()
            .saturating_add(self.own_units().saturating_mul(self.factor() - 1))
    }

    /// CR 106.12b. One type choice per original unit. Its
    /// additional copies share that type and restrictions.
    /// Triggered extras are never multiplied.
    fn planned_output(
        &self,
        unit: impl Fn(u32, ManaMask) -> Have,
        have: &mut Vec<Bundle>,
        choose: &mut Vec<Bundle>,
    ) {
        let factor = self.factor();
        let own = self.own_units();
        let mut put = |i, mask: ManaMask, n| {
            let count = if i < own { factor.saturating_mul(n) } else { n };
            let bundle = (unit(i, mask), count);
            if count > 1 && mask.count_ones() > 1 {
                choose.push(bundle);
            } else if count > 0 {
                have.push(bundle);
            }
        };
        match self.plan_yield() {
            Yield::One { mask, count } => {
                put(0, mask, own);
                if count > own {
                    // The original and bonus share a choice. Mana
                    // triggers with a flexible first type were split
                    // into separate ways during enumeration.
                    debug_assert_eq!(mask.count_ones(), 1);
                    put(own, mask, count - own);
                }
            }
            Yield::Units(masks) => {
                for (i, m) in masks.into_iter().enumerate() {
                    put(i as u32, m, 1);
                }
            }
        }
    }

    fn option(&self, mana: ManaType) -> OptionDesc {
        if self.double_pool || self.recipient_chooses {
            OptionDesc::ActivateAbility {
                source: self.id,
                ability: self.ability.expect("named mana ability"),
            }
        } else if self.exile_hand {
            OptionDesc::ExileForMana {
                source: self.id,
                mana,
                ability: self.ability.expect("a printed hand ability"),
            }
        } else {
            OptionDesc::TapForMana {
                source: self.id,
                mana,
                ability: self.ability,
            }
        }
    }

    /// CR 605.4a. Extra units supplied by a triggered mana ability follow
    /// this ability's own units and don't share its spending restriction.
    fn unit(&self, i: u32, mask: ManaMask) -> Have {
        let mut unit = if i < self.own_units() {
            self.usage.unit(mask)
        } else {
            Have::both(mask)
        };
        unit.artifact = self.first_artifact.is_some();
        unit
    }

    /// What the planner counts this way as making: its own mana and what triggered mana
    /// abilities add (D-102). Exact when the result can be said as one of the two kinds of
    /// [`Yield`]: extra mana of a fixed or chosen type is a unit of its own when the ability
    /// itself makes one mana or one type; "of any type it produced" is one more of the
    /// type when it makes one type, or a unit of any of them when it makes fixed types.
    /// In the two cases that can't be said this way (several mana of one chosen type with
    /// extra mana of another type; mana of chosen types with "of any type it produced") the
    /// extra is left uncounted — never more than it really gives.
    fn plan_yield(&self) -> Yield {
        let projected = self.projected();
        let yields = projected.as_ref().unwrap_or(&self.yields);
        if self.extra.is_empty() && self.same == 0 {
            return yields.clone();
        }
        match yields {
            Yield::One { mask, count } => {
                let count = count + self.same;
                if self.extra.is_empty() {
                    Yield::One { mask: *mask, count }
                } else if count == 1 || mask.count_ones() == 1 {
                    let mut units = vec![*mask; count as usize];
                    units.extend(self.extra.iter().map(|&(_, m)| m));
                    Yield::Units(units)
                } else {
                    Yield::One { mask: *mask, count }
                }
            }
            Yield::Units(v) => {
                let mut units = v.clone();
                if self.same > 0 && v.iter().all(|m| m.count_ones() == 1) {
                    let any = v.iter().fold(0, |a, m| a | m);
                    units.extend((0..self.same).map(|_| any));
                }
                units.extend(self.extra.iter().map(|&(_, m)| m));
                Yield::Units(units)
            }
        }
    }

    /// CR 119.4, 605.3. D-522 powers an unrestricted
    /// single unit solely with life. No tap or other resource.
    fn only_life(&self) -> bool {
        self.life > 0
            && !self.exile_hand
            && !self.filter
            && !self.tap
            && !self.sac_self
            && self.sac.is_none()
            && self.taps.is_none()
            && self.counters.is_none()
            && self.cost.total() == 0
            && !self.limited
    }

    /// It costs mana or a chosen sacrifice: one of the abilities the planner chooses
    /// whether to use.
    fn complex(&self) -> bool {
        self.filter
            || self.limited
            || self.cost.total() > 0
            || self.sac.is_some()
            || self.grave_cards > 0
            || self.taps.is_some()
            || self.counters.is_some()
    }

    /// CR 605.3b. D-535 sacrifices after adding mana, so
    /// the source can still modify its own production.
    fn sacrificed_as_cost(&self) -> bool {
        self.sac_self && self.counters.is_none()
    }

    /// The most activations of it that could be used in one payment.
    fn max_uses(&self, filters: u32) -> u32 {
        if self.limited {
            return 1;
        }
        if self.filter {
            return filters.min(self.untap.unwrap_or(u32::MAX));
        }
        if let Some(pay) = self.counters
            && !self.tap
        {
            return pay.available / pay.n;
        }
        match self.sac.as_ref().or(self.taps.as_ref()) {
            Some((n, cands)) if !self.tap && !self.sac_self => (cands.len() as u32) / (*n).max(1),
            _ => 1,
        }
    }
}

/// The plain part of a permanent's mana: what each basic land type and each "{T}: Add one
/// mana" ability gives it.
fn plain_mask(c: &crate::layers::Characteristics) -> ManaMask {
    let mut plain: ManaMask = 0;
    if c.is(CardType::Land) && !c.land_abilities_lost {
        // CR 305.6: each basic land type grants "{T}: Add [mana]".
        for t in &c.land_types {
            plain |= 1 << ManaType::from_color(t.produces()).index();
        }
    }
    plain
}

/// CR 106.7: the types of mana the permanents matching `from` (for `p`) could produce.
/// Abilities that themselves reflect are followed, each permanent once.
fn reflected_mask(
    st: &GameState,
    p: PlayerId,
    from: &card_model::Selector,
    source: ObjectId,
    seen: &mut BTreeSet<ObjectId>,
    departing: Option<ObjectId>,
) -> ManaMask {
    reflected_sources(
        st,
        p,
        &crate::layers::matching(st, from, source, p),
        seen,
        departing,
    )
}

/// CR 106.7, 601.2f. Test each opposing land independently. A
/// tapped land counts, and two lands reflecting one another need
/// an actual source of the requested mana type to qualify.
pub(super) fn opposing_lands_producing(st: &GameState, p: PlayerId, kind: ManaType) -> u32 {
    let bit = 1 << kind.index();
    st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            let c = chars(st, id);
            c.controller != p
                && c.is(CardType::Land)
                && reflected_sources(st, c.controller, &[id], &mut BTreeSet::new(), None) & bit != 0
        })
        .count() as u32
}

/// CR 106.7. The same reflection walk can start with exactly
/// the land that would be sacrificed (D-1721).
fn reflected_sources(
    st: &GameState,
    p: PlayerId,
    ids: &[ObjectId],
    seen: &mut BTreeSet<ObjectId>,
    departing: Option<ObjectId>,
) -> ManaMask {
    let mut mask: ManaMask = 0;
    let cap = !crate::replacement::land_reducers(st).is_empty();
    for &id in ids {
        if !seen.insert(id) {
            continue;
        }
        let source_chars = chars(st, id);
        let controller = controller_of(st, id);
        let land = cap && source_chars.is(CardType::Land);
        let scaled = land
            && production_scales(st, controller)
                .iter()
                .any(|&(_, only, _)| !only || is_basic_land(&source_chars));
        let after = |types: ManaMask, count: u32| {
            if types == 0 || count == 0 {
                0
            } else if land && (count > 1 || scaled) {
                colorless()
            } else {
                types
            }
        };
        mask |= after(plain_mask(&source_chars), 1);
        for (ability, a) in abilities(st, id) {
            if departing.is_some_and(|d| ability.gained_from == Some(d.0)) {
                continue;
            }
            if let AbilityDef::Mana { produce, cost, .. } = a {
                let raw = match produce {
                    ManaProduce::Devotion => {
                        for y in devotion_yields(st, controller, id).filter(|y| y.count() > 0) {
                            mask |= if cost.tap {
                                after(y.first(), y.count())
                            } else {
                                y.first()
                            };
                        }
                        continue;
                    }
                    ManaProduce::LandPlayed { .. }
                    | ManaProduce::StoredType
                    | ManaProduce::AnyColorIfCounter(_)
                    | ManaProduce::SourceColor
                    | ManaProduce::GraveyardColor { .. } => {
                        yields_now(st, controller, id, ability, produce, None, departing).first()
                    }
                    ManaProduce::CounterThenMana(kind) => {
                        // CR 106.7. Consider possible replacement choices
                        // and ignore whether the activation cost can be paid.
                        if counter_total(st, controller, id, *kind, false, true) > 0 {
                            ALL & !colorless()
                        } else {
                            0
                        }
                    }
                    ManaProduce::RevealForColorless { kind, .. } => {
                        // Never inspect another player's private hand for an option.
                        if controller == p && !reveal_choices(st, p, *kind, departing).is_empty() {
                            colorless()
                        } else {
                            0
                        }
                    }
                    ManaProduce::DoublePool => {
                        let pool = full_pool(st, controller);
                        ManaType::ALL
                            .into_iter()
                            .filter(|t| pool.amounts[t.index()] > 0)
                            .fold(0, |mask, t| mask | (1 << t.index()))
                    }
                    ManaProduce::CommanderIdentity => identity_mask(st, controller),
                    ManaProduce::ExiledColors | ManaProduce::ImprintedColor => {
                        imprinted_colors(st, id, ability, departing)
                    }
                    ManaProduce::ReflectedCounted { amount, .. }
                        if mana_amount(st, amount, id, controller) == 0 =>
                    {
                        0
                    }
                    ManaProduce::SacrificedLand => {
                        // Keep the cost's filter but ignore restrictions
                        // on actual payment, as for tap and counter costs.
                        let lands = super::cast::permanent_candidates(
                            st,
                            controller,
                            cost.sacrifice.as_ref().expect("sacrificed land"),
                            id,
                            None,
                        );
                        reflected_sources(st, controller, &lands, seen, departing)
                    }
                    ManaProduce::Reflected { from, types }
                    | ManaProduce::ReflectedCounted { from, types, .. } => {
                        reflected_mask(st, controller, from, id, seen, departing)
                            & if *types { ALL } else { ALL & !colorless() }
                    }
                    ManaProduce::Counted { of, amount }
                    | ManaProduce::CombinationCounted { of, amount } => {
                        // CR 106.7. Ignore the availability of counters
                        // when asking what this ability could produce.
                        if *amount == card_model::Amount::X
                            || mana_amount(st, amount, id, controller) > 0
                        {
                            mask_of(of)
                        } else {
                            0
                        }
                    }
                    ManaProduce::Chosen { also, .. } => {
                        chosen_mask(st, id, ability.gained_from.is_none(), also)
                    }
                    ManaProduce::ColorAmong { from } | ManaProduce::EachColorAmong { from } => {
                        colors_among(st, from, id, controller)
                    }
                    other => mask_of(&other.options()),
                };
                if !land || !cost.tap || raw == 0 {
                    mask |= raw;
                    continue;
                }
                // CR 106.7. Consider replacements on each ability's
                // entire production, before combining possible types.
                let count = match produce {
                    ManaProduce::Times { count, .. }
                    | ManaProduce::Combination { count, .. }
                    | ManaProduce::Chosen { count, .. } => *count,
                    ManaProduce::Fixed(v) => v.len() as u32,
                    ManaProduce::DifferentPair => 2,
                    ManaProduce::EachColorAmong { .. } => raw.count_ones(),
                    ManaProduce::Counted { amount, .. }
                    | ManaProduce::CombinationCounted { amount, .. } => {
                        if *amount == card_model::Amount::X {
                            // X can be one or more, independent of
                            // whether the activation cost is payable.
                            mask |= colorless();
                            1
                        } else {
                            mana_amount(st, amount, id, controller)
                        }
                    }
                    ManaProduce::ReflectedCounted { amount, .. } => {
                        mana_amount(st, amount, id, controller)
                    }
                    ManaProduce::DoublePool => full_pool(st, controller).total(),
                    ManaProduce::IfLinked { .. } => {
                        yields_now(st, controller, id, ability, produce, None, departing).count()
                    }
                    ManaProduce::CounterThenMana(kind) => {
                        counter_total(st, controller, id, *kind, false, true)
                    }
                    _ => 1,
                };
                mask |= after(raw, count);
            }
        }
    }
    mask
}

/// CR 106.6, 701.10f. The origin and rider lists are already
/// represented in the plain pool. Only restricted mana is separate.
fn full_pool(st: &GameState, p: PlayerId) -> ManaPool {
    let mut all = st.player(p).mana_pool;
    for r in &st.player(p).restricted_mana {
        all.add(r.mana, r.amount);
    }
    all
}

/// D-1141. An announced spell has already left its owner's hand.
fn reveal_choices(
    st: &GameState,
    p: PlayerId,
    kind: CardType,
    departing: Option<ObjectId>,
) -> Vec<ObjectId> {
    st.zones
        .list(Zone::Hand, p)
        .iter()
        .copied()
        .filter(|&card| Some(card) != departing && chars(st, card).is(kind))
        .collect()
}

/// A mana ability's counted amount, as it resolves (CR 605.3b): as a static ability counts,
/// and "equal to this creature's power / toughness" — the source's (D-102).
fn mana_amount(st: &GameState, amount: &card_model::Amount, id: ObjectId, p: PlayerId) -> u32 {
    use card_model::Amount;
    match amount {
        // D-1455. Identify the color before a candidate is chosen.
        // Plan with exact amounts and resolve using the cost's snapshot.
        Amount::PaidSacrifice(card_model::SacrificeMeasure::ManaValue) => 1,
        Amount::SourcePower => chars(st, id).power.unwrap_or(0).max(0) as u32,
        Amount::SourceToughness => chars(st, id).toughness.unwrap_or(0).max(0) as u32,
        Amount::Calc(base, card_model::Calc::Remainder(_))
            if matches!(base.as_ref(), Amount::AllCountersOnThis) =>
        {
            crate::layers::count_amount(st, amount, id, p)
        }
        Amount::Calc(base, op) => op.apply(mana_amount(st, base, id, p)),
        Amount::IfAtLeast {
            test,
            at_least,
            then,
            otherwise,
        } => {
            if mana_amount(st, test, id, p) >= *at_least {
                *then
            } else {
                *otherwise
            }
        }
        other => crate::layers::count_amount(st, other, id, p),
    }
}

/// CR 607.2a, 607.3. Copies of the trigger can link several cards.
/// Use their current colors, never color identity or the ability source's colors.
fn imprinted_colors(
    st: &GameState,
    id: ObjectId,
    ability: AbilityId,
    departing: Option<ObjectId>,
) -> ManaMask {
    // CR 607.5. Acquiring a mana ability alone doesn't give it
    // access to another ability's linked cards.
    if ability.gained_from.is_some() {
        return 0;
    }
    st.linked_exile(id, ability.card)
        .filter(|&card| Some(card) != departing)
        .flat_map(|o| chars(st, o).colors)
        .fold(0, |m, c| m | 1 << ManaType::from_color(c).index())
}

/// The colors among the permanents matching `from` (for `p`, the ability on `id`), as mana.
fn colors_among(
    st: &GameState,
    from: &card_model::Selector,
    id: ObjectId,
    p: PlayerId,
) -> ManaMask {
    crate::layers::matching(st, from, id, p)
        .into_iter()
        .flat_map(|x| chars(st, x).colors)
        .fold(0, |m, c| m | 1 << ManaType::from_color(c).index())
}

/// `also`, and the color chosen for `id` as it entered, if one was (CR 607.2d, 607.5a).
fn chosen_mask(st: &GameState, id: ObjectId, linked: bool, also: &[ManaType]) -> ManaMask {
    if !linked {
        return mask_of(also);
    }
    let chosen = st
        .objects
        .get(&id)
        .and_then(|o| o.chosen(card_model::ChoiceOf::Color))
        .map_or(0, |c| match c {
            card_model::Chosen::Color(c) => 1 << ManaType::from_color(c).index(),
            card_model::Chosen::CreatureType(_)
            | card_model::Chosen::CardType(_)
            | card_model::Chosen::NontraditionalType(_)
            | card_model::Chosen::Number(_)
            | card_model::Chosen::BasicLand(_)
            | card_model::Chosen::Player(_)
            | card_model::Chosen::TwoPlayers(_)
            | card_model::Chosen::CardName { .. }
            | card_model::Chosen::KeywordPair(_)
            | card_model::Chosen::Word(_) => 0,
        });
    mask_of(also) | chosen
}

/// CR 700.5, 605.3b. A different amount for each single color.
/// Distinct alternatives of one tap, never a mix of several colors.
fn devotion_yields(st: &GameState, p: PlayerId, id: ObjectId) -> impl Iterator<Item = Yield> + '_ {
    card_model::Color::ALL
        .into_iter()
        .map(move |color| Yield::One {
            mask: 1 << ManaType::from_color(color).index(),
            count: mana_amount(st, &card_model::Amount::Devotion(vec![color]), id, p),
        })
}

/// CR 109.2, 608.2h. Read before the creature leaves
/// the battlefield, including when it is a copied permanent.
fn exile_amount(st: &GameState, id: ObjectId) -> u32 {
    chars(st, id).mana_value().saturating_add(1)
}

/// CR 106.1a. The first unit fixes a color, so every
/// branch leaves the other four as the second choice.
fn different_pair(first: ManaType) -> Yield {
    let color = 1 << first.index();
    Yield::Units(vec![color, ALL & !colorless() & !color])
}

fn colorless() -> ManaMask {
    1 << ManaType::Colorless.index()
}

/// D-1144. The counter is an effect of the resolving ability.
fn charge_event(player: PlayerId, object: ObjectId, kind: CounterKind) -> Proposed {
    Proposed::PutCounters {
        object,
        kind,
        count: 1,
        by: Some(player),
        from_effect: true,
    }
}

/// CR 616.1. The player can order mandatory scaling effects at
/// resolution. A payment plan may count only the minimum result,
/// while a possible-output check needs any nonzero result.
fn counter_total(
    st: &GameState,
    p: PlayerId,
    id: ObjectId,
    kind: CounterKind,
    tap: bool,
    possible: bool,
) -> u32 {
    use crate::replacement::{Pending, applicable, apply};

    fn project(sim: &mut GameState, pending: Pending, possible: bool, budget: &mut u32) -> u32 {
        let Proposed::PutCounters { count, .. } = pending.event else {
            return 0;
        };
        if count == 0 {
            return 0;
        }
        let choices = applicable(sim, &pending);
        if choices.is_empty() {
            return count;
        }
        if *budget == 0 || pending.applied.len() >= 8 {
            // A conservative forecast only. Actual placement always
            // uses the ordinary, unbounded replacement procedure.
            return u32::from(possible);
        }
        *budget -= 1;
        let mut result = if possible { 0 } else { u32::MAX };
        for key in choices {
            // Supported counter replacements only change the event.
            let n = if let Some(event) = apply(sim, key, pending.event.clone()) {
                let mut applied = pending.applied.clone();
                applied.push(key);
                project(sim, Pending { event, applied }, possible, budget)
            } else {
                0
            };
            if possible && n > 0 {
                return n;
            }
            result = if possible {
                result.max(n)
            } else {
                result.min(n)
            };
        }
        result
    }

    let mut sim = st.clone();
    if tap && !sim.object(id).tapped {
        execute(
            &mut sim,
            GameAction::Tap {
                object: id,
                cause: crate::events::TapCause::Mana,
            },
        );
    }
    let existing = st.object(id).counters_of(kind);
    if !super::apply::can_place_counter(&sim, id, kind) {
        return existing;
    }
    let pending = Pending {
        event: charge_event(p, id, kind),
        applied: Vec::new(),
    };
    let mut budget = COMBINATIONS;
    existing.saturating_add(project(&mut sim, pending, possible, &mut budget))
}

/// What `produce` of ability on `id` makes now, for `p`.
pub(crate) fn yields_now(
    st: &GameState,
    p: PlayerId,
    id: ObjectId,
    ability: AbilityId,
    produce: &ManaProduce,
    choice: Option<ManaType>,
    departing: Option<ObjectId>,
) -> Yield {
    match produce {
        ManaProduce::DifferentPair => different_pair(choice.expect("first color selected")),
        ManaProduce::Devotion => devotion_yields(st, p, id)
            .find(|y| choice.is_some_and(|t| y.first() & (1 << t.index()) != 0))
            .expect("one color selected for devotion"),
        // CR 106.7, 605.3b. Only the live branch is a possible yield.
        ManaProduce::LandPlayed { before, after } => {
            let t = if st.player(p).lands_played_this_turn == 0 {
                before
            } else {
                after
            };
            Yield::One {
                mask: 1 << t.index(),
                count: 1,
            }
        }
        ManaProduce::IfLinked {
            mana,
            with,
            without,
        } => {
            let linked = ability.gained_from.is_none()
                && !ability.granted
                && st
                    .linked_exile(id, ability.card)
                    .any(|o| Some(o) != departing);
            Yield::One {
                mask: 1 << mana.index(),
                count: u32::from(if linked { *with } else { *without }),
            }
        }
        ManaProduce::CounterThenMana(kind) => Yield::One {
            mask: ALL & !colorless(),
            count: st.object(id).counters_of(*kind),
        },
        ManaProduce::RevealForColorless { kind, each } => Yield::One {
            mask: colorless(),
            count: (reveal_choices(st, p, *kind, departing).len() as u32)
                .saturating_mul(u32::from(*each)),
        },
        ManaProduce::StoredType => Yield::One {
            mask: st
                .object(id)
                .noted_mana
                .iter()
                .find_map(|(a, t)| {
                    (st.catalog.printed_text(a.card) == st.catalog.printed_text(ability.card)
                        && a.gained_from == ability.gained_from
                        && a.granted == ability.granted)
                        .then_some(1 << t.index())
                })
                .unwrap_or(0),
            count: 1,
        },
        ManaProduce::AnyColorIfCounter(kind) => Yield::One {
            mask: if st.object(id).counters_of(*kind) == 0 {
                colorless()
            } else {
                ALL & !colorless()
            },
            count: 1,
        },
        // D-524. The chosen permanent fixes the quantity.
        // Before that choice this only identifies possible colors.
        ManaProduce::ExiledCreaturePlusOne => Yield::One {
            mask: ALL & !colorless(),
            count: 1,
        },
        ManaProduce::CommanderIdentity => Yield::One {
            mask: identity_mask(st, p),
            count: 1,
        },
        ManaProduce::Fixed(v) => Yield::Units(v.iter().map(|t| 1 << t.index()).collect()),
        ManaProduce::Combination { of, count } => Yield::Units(vec![mask_of(of); *count as usize]),
        ManaProduce::Counted { of, amount } => Yield::One {
            mask: mask_of(of),
            count: mana_amount(st, amount, id, p),
        },
        // CR 605.3b: counted as it resolves — what paying can't change (D-102).
        ManaProduce::CombinationCounted { of, amount } => {
            Yield::Units(vec![mask_of(of); mana_amount(st, amount, id, p) as usize])
        }
        // CR 105.2–3. Colors are read from the current objects,
        // including the bearer of a granted mana ability.
        ManaProduce::SourceColor => Yield::One {
            mask: chars(st, id)
                .colors
                .into_iter()
                .fold(0, |m, c| m | 1 << ManaType::from_color(c).index()),
            count: 1,
        },
        ManaProduce::GraveyardColor { from } => Yield::One {
            mask: st
                .zones
                .list(Zone::Graveyard, p)
                .iter()
                .copied()
                .filter(|&card| {
                    Some(card) != departing
                        && !st.object(card).is_token
                        && crate::targeting::card_matches(st, card, from)
                })
                .flat_map(|card| chars(st, card).colors)
                .fold(0, |m, c| m | 1 << ManaType::from_color(c).index()),
            count: 1,
        },
        ManaProduce::ExiledColors | ManaProduce::ImprintedColor => Yield::One {
            mask: imprinted_colors(st, id, ability, departing),
            count: 1,
        },
        ManaProduce::ColorAmong { from } => Yield::One {
            mask: colors_among(st, from, id, p),
            count: 1,
        },
        // One of each of those colors (D-110), as it resolves (CR 605.3b): fixed types.
        ManaProduce::EachColorAmong { from } => Yield::Units(
            types_in(colors_among(st, from, id, p))
                .into_iter()
                .map(|t| 1 << t.index())
                .collect(),
        ),
        // CR 607.2d: the color chosen as it entered (none chosen: only `also`).
        ManaProduce::Chosen { also, count } => Yield::One {
            mask: chosen_mask(st, id, ability.gained_from.is_none(), also),
            count: *count,
        },
        ManaProduce::Reflected { from, types }
        | ManaProduce::ReflectedCounted { from, types, .. } => {
            let mut seen = BTreeSet::new();
            seen.insert(id);
            let mask = reflected_mask(st, p, from, id, &mut seen, departing);
            Yield::One {
                mask: if *types { mask } else { mask & !colorless() },
                count: match produce {
                    ManaProduce::ReflectedCounted { amount, .. } => mana_amount(st, amount, id, p),
                    _ => 1,
                },
            }
        }
        other => Yield::One {
            mask: mask_of(&other.options()),
            count: other.count(),
        },
    }
}

/// The damage and life loss to its controller that a mana ability's effect does.
fn risk_of(e: &Effect, blessed: bool) -> u32 {
    use card_model::{Amount, PlayerRef, TargetRef};
    match e {
        Effect::Seq(v) => v.iter().map(|e| risk_of(e, blessed)).sum(),
        Effect::DealDamage {
            to: TargetRef::Players(PlayerRef::You),
            amount: Amount::Fixed(n),
            ..
        }
        | Effect::LoseLife {
            who: PlayerRef::You | PlayerRef::Each,
            amount: Amount::Fixed(n),
        } => *n,
        // CR 702.131c. Once obtained, the blessing stays for the
        // game. Otherwise reserve the full loss until resolution.
        Effect::LoseLife {
            who: PlayerRef::You,
            amount:
                Amount::IfAtLeast {
                    test,
                    at_least: 1,
                    then: 0,
                    otherwise: 1,
                },
        } if **test == Amount::CitysBlessing => u32::from(!blessed),
        _ => 0,
    }
}

/// D-899. Two ordinary mana creatures can be interchanged for payment
/// if their planner ways agree. Also distinguish membership in every
/// tap or sacrifice cost, including abilities of other permanents.
pub(super) fn attack_groups(
    st: &GameState,
    p: PlayerId,
    attackers: &[crate::declaration::Creature],
) -> Vec<Option<usize>> {
    let ways = mana_ways(st, p, None, Some(SpendOn::FIXED));
    let mut groups = Vec::new();
    attackers
        .iter()
        .map(|creature| {
            let id = creature.creature;
            if crate::layers::chars(st, id).has(card_model::Keyword::Vigilance) {
                return None;
            }
            let mut own = Vec::new();
            let mut members = Vec::new();
            let mut matters = false;
            for (i, w) in ways.iter().enumerate() {
                if w.id == id {
                    matters |= w.tap;
                    let mut way = w.clone();
                    way.id = ObjectId::NO_SOURCE;
                    own.push(way);
                }
                let tap = w.taps.as_ref().is_some_and(|(_, v)| v.contains(&id));
                let sacrifice = w.sac.as_ref().is_some_and(|(_, v)| v.contains(&id));
                if tap || sacrifice {
                    matters |= tap;
                    members.push((i, tap, sacrifice));
                }
            }
            if !matters {
                return None;
            }
            let key = (own, members);
            let group = groups
                .iter()
                .position(|other| other == &key)
                .unwrap_or_else(|| {
                    groups.push(key);
                    groups.len() - 1
                });
            Some(group)
        })
        .collect()
}

/// The mana abilities `p` could activate now, in battlefield order (CR 605.3a): the
/// permanent can be tapped if the ability taps it, "activate only if" holds, life and
/// sacrifices can be paid. (Whether its mana cost can be paid is the planner's question.)
/// With a `payee`, abilities whose mana couldn't be spent on it (CR 106.6) are left out.
/// `exclude` is a permanent that is tapped for the cost being paid.
pub(crate) fn mana_ways(
    st: &GameState,
    p: PlayerId,
    exclude: Option<ObjectId>,
    payee: Option<SpendOn>,
) -> Vec<ManaWay> {
    activation_ways(st, p, exclude, payee, false)
}

fn is_basic_land(c: &crate::layers::Characteristics) -> bool {
    c.is(CardType::Land) && c.supertypes.contains(&card_model::Supertype::Basic)
}

fn production_scales(st: &GameState, p: PlayerId) -> Vec<(ObjectId, bool, u32)> {
    let mut out = Vec::new();
    let view = crate::layers::view(st);
    for &id in &st.zones.battlefield {
        if view[&id].controller != p {
            continue;
        }
        for &a in &view[&id].abilities {
            if let AbilityDef::Replacement {
                replaces: card_model::Replaces::ProduceMana { basic_land_only },
                with: card_model::ReplaceWith::Scale(card_model::Calc::Times(n)),
            } = st.catalog.ability(a)
            {
                out.push((id, *basic_land_only, *n));
            }
        }
    }
    out
}

fn activation_ways(
    st: &GameState,
    p: PlayerId,
    exclude: Option<ObjectId>,
    payee: Option<SpendOn>,
    priority: bool,
) -> Vec<ManaWay> {
    let mut out = Vec::new();
    // CR 119.8 (D-111): no life can be paid while losing life can't happen.
    let life = if crate::players::allows_action_life(st, p, true) {
        st.player(p).life
    } else {
        0
    };
    // CR 602.5, 605.3 (D-109): a mana ability a rule forbids `p` to activate is no way to
    // pay — not even its land's intrinsic one (CR 305.6) — so a payment never counts on it.
    let activation_rules = crate::players::activation_rules(st, p);
    // CR 601.2a,g. The spell being cast will have left its
    // starting zone by payment, including as an ability donor.
    let allow_first = !st.player(p).activated_artifact_this_turn
        && !matches!(payee.map(|s| s.payee), Some(Payee::Ability(id) | Payee::GainedAnyColor(id))
            if super::cast::battlefield_artifact(st, id));
    let departing = match payee.map(|payment| payment.payee) {
        Some(Payee::Spell(id) | Payee::SpellFace(id, _)) => Some(id),
        _ => None,
    };
    for &id in &st.zones.battlefield {
        if controller_of(st, id) != p {
            continue;
        }
        if !activation_rules.is_empty()
            && crate::players::forbids_activation(
                st,
                &activation_rules,
                id,
                crate::players::ActivationKind::Mana,
            )
        {
            continue;
        }
        let can_tap = Some(id) != exclude && can_tap_for_ability(st, id, &activation_rules);
        let start = out.len();
        let current = chars(st, id);
        let artifact = allow_first && current.is(CardType::Artifact);
        let tax = current.mana_life_tax(st);
        if tax > 0 && i64::from(tax) > i64::from(life) {
            continue;
        }
        let mut plain = if can_tap { plain_mask(&current) } else { 0 };
        for (index, a) in abilities(st, id) {
            if departing.is_some_and(|d| index.gained_from == Some(d.0)) {
                continue;
            }
            let AbilityDef::Mana {
                cost,
                produce,
                instant_speed,
                once_each_turn,
                only_if,
                spend,
                then,
                riders,
            } = a
            else {
                continue;
            };
            // CR 602.5e. Activations inside a payment do not use priority.
            if *instant_speed && !priority {
                continue;
            }
            // Reserve the outer tap symbol without suppressing a
            // repeatable ability of that same permanent (D-239).
            let activation_life = cost.life.saturating_add(tax);
            let limited = *once_each_turn || st.object(id).craft_grant(index);
            let untap = if cost.untap == Some(card_model::UntapCost::Symbol) {
                let object = st.object(id);
                if !object.tapped || !super::cast::can_use_symbol(st, id, &activation_rules) {
                    continue;
                }
                let stun = object.counters_of(CounterKind::STUN);
                Some(
                    if stun > 0 && !crate::layers::can_remove_counters(st, id, CounterKind::STUN) {
                        u32::MAX
                    } else {
                        stun.saturating_add(1)
                    },
                )
            } else {
                None
            };
            let filter =
                (cost.only_mana() || cost.colored_mana_and_life() || untap.is_some()) && !limited;
            if cost
                .add_counters
                .is_some_and(|(kind, _)| !crate::layers::can_put_counters(st, id, kind))
            {
                continue;
            }
            if limited
                && !super::cast::within_limit(
                    st,
                    id,
                    index,
                    Some(card_model::ActivationLimit {
                        times: 1,
                        each_turn: true,
                        boast: false,
                        exhaust: false,
                    }),
                )
            {
                continue;
            }
            if (Some(id) == exclude
                && !filter
                && !cost.only_life()
                && cost.discard.is_none()
                && cost.exile_permanents.is_none()
                && !limited
                && cost.tap_others.is_none()
                && cost.remove_counters.is_none()
                && cost.energy == 0)
                || (cost.tap && !can_tap)
                || i64::from(activation_life) > i64::from(life)
            {
                continue;
            }
            if cost.sacrifice_self
                && (!crate::layers::can_sacrifice(st, id)
                    || !crate::players::allows_action_sacrifice(st, p, id))
            {
                continue;
            }
            // "Activate only if …" (CR 602.5b).
            if !triggers::condition_holds(st, only_if.as_ref(), p, id) {
                continue;
            }
            let usage = if let Some(r) = spend
                && (payee.is_some() || r.cant_pay_generic)
            {
                let chosen = if index.gained_from.is_none() {
                    st.object(id).chosen.as_slice()
                } else {
                    &[]
                };
                let Some(usage) = ManaUse::restricted(st, p, r, chosen, payee) else {
                    continue;
                };
                usage
            } else {
                ManaUse::Both
            };
            let grave_cards = match &cost.exile_from_graveyard {
                Some(card_model::GraveyardExile::Cards(ch)) => ch.count as usize,
                _ if cost.forage => 3,
                _ => 0,
            };
            // During another payment an earlier mana activation may
            // still supply a card. Check those paths in the planner.
            if priority
                && grave_cards > 0
                && !cost.forage
                && super::cast::graveyard_cost_cards(st, p, None).len() < grave_cards
            {
                continue;
            }
            let sac = match cost.sacrifice.as_ref().or(cost.exile_permanents.as_ref()) {
                Some(ch) => {
                    let cands = if cost.exile_permanents.is_some() {
                        super::cast::permanent_candidates(st, p, ch, id, None)
                    } else {
                        sacrifice_candidates(st, p, ch, id, None, true)
                    };
                    if cands.len() < ch.count as usize {
                        continue;
                    }
                    Some((ch.count, cands))
                }
                None if cost.forage => {
                    let foods =
                        sacrifice_candidates(st, p, &super::cast::forage_food(), id, None, true);
                    if priority
                        && foods.is_empty()
                        && super::cast::graveyard_cost_cards(st, p, None).len() < grave_cards
                    {
                        continue;
                    }
                    Some((1, foods))
                }
                None if cost.discard.is_some() => {
                    let hand = &st.zones.hands[p.index()];
                    if hand.is_empty() {
                        continue;
                    }
                    Some((1, hand.clone()))
                }
                None => None,
            };
            let variable = match cost.choice_x.as_deref() {
                Some(card_model::ActivationChoice::Tap(what)) => Some(CostChoice {
                    count: 1,
                    what: what.clone(),
                }),
                _ => None,
            };
            let tap_x = variable.is_some();
            let taps = match cost.tap_others.as_ref().or(variable.as_ref()) {
                Some(ch) => {
                    // CR 302.6, 118.3. Only the tap symbol needs haste.
                    // A source without that symbol may pay for itself.
                    let mut cands = tap_candidates(st, p, ch, id, exclude);
                    if cost.tap {
                        cands.retain(|&candidate| candidate != id);
                    }
                    if cands.len() < ch.count as usize && !(priority && tap_x) {
                        continue;
                    }
                    Some((ch.count, cands))
                }
                None => None,
            };
            let counters = if cost.energy > 0 {
                Some(CounterPayment {
                    object: None,
                    kind: CounterKind::ENERGY,
                    after_mana: false,
                    n: cost.energy,
                    variable: false,
                    available: st.player(p).counters_of(CounterKind::ENERGY),
                })
            } else if let Some(Effect::RemoveCounters {
                kind: Some(kind),
                count: Some(card_model::Amount::Fixed(n)),
                ..
            }) = then
            {
                let available = st.object(id).counters_of(*kind);
                (available > 0 && crate::layers::can_remove_counters(st, id, *kind)).then_some(
                    CounterPayment {
                        object: Some(id),
                        kind: *kind,
                        n: available.min(*n),
                        available,
                        variable: false,
                        after_mana: true,
                    },
                )
            } else {
                cost.remove_counters
                    .or_else(|| cost.remove_x_counters.map(|kind| (kind, 0)))
                    .map(|(kind, n)| {
                        let available = if crate::layers::can_remove_counters(st, id, kind) {
                            st.object(id).counters_of(kind)
                        } else {
                            0
                        };
                        let variable = cost.remove_x_counters.is_some();
                        CounterPayment {
                            object: Some(id),
                            kind,
                            n: if variable { available } else { n },
                            after_mana: false,
                            available,
                            variable,
                        }
                    })
            };
            if counters.is_some_and(|pay| {
                pay.n > pay.available || pay.n == 0 && !(priority && pay.variable)
            }) {
                continue;
            }
            let devotion = matches!(produce, ManaProduce::Devotion);
            // CR 605.2. Zero devotion is a legal choice with priority,
            // but contributes nothing to paying an outstanding cost.
            let pair = matches!(produce, ManaProduce::DifferentPair);
            let mut colors = card_model::Color::ALL
                .into_iter()
                .map(|color| {
                    yields_now(
                        st,
                        p,
                        id,
                        index,
                        produce,
                        Some(ManaType::from_color(color)),
                        departing,
                    )
                })
                .filter(|y| priority || y.count() != 0);
            let yields = if matches!(produce, ManaProduce::DoublePool) {
                // The option has no color choice. Materialize the types
                // after the activation cost is paid (CR 701.10f).
                Yield::One {
                    mask: colorless(),
                    count: 0,
                }
            } else if devotion || pair {
                let Some(y) = colors.next() else {
                    continue;
                };
                y
            } else {
                let y = if tap_x {
                    let ManaProduce::CombinationCounted { of, .. } = produce else {
                        unreachable!("validated token tap price")
                    };
                    Yield::Units(vec![mask_of(of); taps.as_ref().expect("tokens").1.len()])
                } else if let Some(pay) = counters.filter(|c| c.variable) {
                    // D-1159. The planner considers a single tap with
                    // any affordable X up to this maximum.
                    match produce {
                        ManaProduce::Counted { of, .. } => Yield::One {
                            mask: mask_of(of),
                            count: pay.n,
                        },
                        ManaProduce::CombinationCounted { of, .. } => {
                            Yield::Units(vec![mask_of(of); pay.n as usize])
                        }
                        _ => unreachable!("validated variable counter price"),
                    }
                } else if let ManaProduce::CounterThenMana(kind) = produce {
                    Yield::One {
                        mask: ALL & !colorless(),
                        count: counter_total(st, p, id, *kind, true, priority),
                    }
                } else {
                    yields_now(st, p, id, index, produce, None, departing)
                };
                if priority
                    && (limited
                        || tap_x
                        || cost.remove_x_counters.is_some()
                        || (tax == 0
                            && then.is_none()
                            && *cost
                                == Cost {
                                    tap: true,
                                    ..Cost::default()
                                }
                            && matches!(
                                produce,
                                ManaProduce::Counted { .. }
                                    | ManaProduce::CombinationCounted { .. }
                            ))
                        || matches!(
                            produce,
                            ManaProduce::ExiledColors
                                | ManaProduce::ImprintedColor
                                | ManaProduce::StoredType
                                | ManaProduce::RevealForColorless { .. }
                                | ManaProduce::CounterThenMana(_)
                                | ManaProduce::ReflectedCounted { .. }
                                | ManaProduce::SourceColor
                                | ManaProduce::GraveyardColor { .. }
                        )
                        || (index.gained_from.is_some()
                            && matches!(produce, ManaProduce::Chosen { .. })))
                    && (y.first() == 0 || y.count() == 0)
                {
                    // CR 605.2. Activating for no mana is legal. This
                    // way is never included in payment planning.
                    Yield::One { mask: 0, count: 0 }
                } else if y.first() == 0 || y.count() == 0 {
                    continue;
                } else {
                    y
                }
            };
            let mut cost_mana = cost
                .mana
                .as_ref()
                .map(|m| ManaRequirement::from_cost(m, 0))
                .unwrap_or_default();
            let (discounted, cut) =
                super::cast::discount_mana_ability(st, p, id, a, &mut cost_mana, artifact);
            // CR 602.5c. A limited tap must retain its own ID through
            // payment, including when several instances make the same
            // color. The grouped fast path cannot record a use.
            let simple = cost.tap
                && !limited
                && !instant_speed
                && !cost.discard_hand
                && !cost.exert_self
                && !devotion
                && counters.is_none()
                && !discounted
                && cost_mana.total() == 0
                && cost.life == 0
                && sac.is_none()
                && grave_cards == 0
                && taps.is_none()
                && then.is_none()
                && !matches!(
                    produce,
                    ManaProduce::ForPlayer(_)
                        | ManaProduce::AnyForPlayer
                        | ManaProduce::RevealForColorless { .. }
                        | ManaProduce::CounterThenMana(_)
                        | ManaProduce::DoublePool
                )
                && matches!(yields, Yield::One { .. });
            if simple
                && !cost.sacrifice_self
                && spend.is_none()
                && riders.is_none()
                // (Whether it can be activated depends on other permanents: a way of its
                // own, `dependent`, so the planner sees the condition fail. D-110.)
                && only_if.is_none()
                && matches!(yields, Yield::One { count: 1, .. })
                && matches!(
                    produce,
                    ManaProduce::One(_)
                        | ManaProduce::AnyColor
                        | ManaProduce::OneOf(_)
                        | ManaProduce::CommanderIdentity
                )
            {
                plain |= yields.first();
                continue;
            }
            let way = ManaWay {
                id,
                first_artifact: artifact.then_some(cut),
                scales: Vec::new(),
                reducers: Vec::new(),
                ability: Some(index),
                tap: cost.tap,
                untap,
                sac_self: cost.sacrifice_self
                    || counters.is_some_and(|c| c.n == c.available)
                        && crate::layers::can_sacrifice(st, id)
                        && then
                            .as_ref()
                            .is_some_and(|e| cost.sacrifice_after_last_counter(e)),
                exile_hand: false,
                counters,
                cost: cost_mana,
                filter,
                double_pool: matches!(produce, ManaProduce::DoublePool),
                recipient_chooses: matches!(produce, ManaProduce::AnyForPlayer),
                limited,
                life: activation_life,
                risk: then
                    .as_ref()
                    .map_or(0, |e| risk_of(e, st.player(p).citys_blessing)),
                sac,
                discard: cost.discard.is_some(),
                exile_creature: cost.exile_permanents.is_some(),
                taps,
                tap_x,
                forage: cost.forage,
                grave_cards,
                yields,
                usage,
                dependent: discounted
                    || devotion
                    || only_if.is_some()
                    || matches!(
                        produce,
                        ManaProduce::Counted { .. }
                            | ManaProduce::RevealForColorless { .. }
                            | ManaProduce::CounterThenMana(_)
                            | ManaProduce::CombinationCounted { .. }
                            | ManaProduce::ColorAmong { .. }
                            | ManaProduce::EachColorAmong { .. }
                            | ManaProduce::ExiledColors
                            | ManaProduce::ImprintedColor
                            | ManaProduce::IfLinked { .. }
                            | ManaProduce::SourceColor
                            | ManaProduce::GraveyardColor { .. }
                            | ManaProduce::SacrificedLand
                            | ManaProduce::Reflected { .. }
                            | ManaProduce::ReflectedCounted { .. }
                            | ManaProduce::AnyColorIfCounter(_)
                    ),
                simple: simple && tax == 0,
                pays: false,
                grant: None,
                carries: spend.is_some() || !riders.is_none(),
                extra: Vec::new(),
                same: 0,
            };
            if matches!(produce, ManaProduce::SacrificedLand) {
                // CR 106.7, 608.2h. Group equivalent payments by
                // their complete set of types for the planner, and
                // by the actual chosen type for a concrete activation.
                // Distinct types never spend the same land twice.
                let mut groups = alloc::collections::BTreeMap::<ManaMask, Vec<ObjectId>>::new();
                for &land in &way.sac.as_ref().expect("sacrificed land").1 {
                    let mask = reflected_sources(st, p, &[land], &mut BTreeSet::new(), departing);
                    if priority && mask != 0 {
                        for mana in types_in(mask) {
                            groups.entry(1 << mana.index()).or_default().push(land);
                        }
                    } else if mask != 0 || priority {
                        groups.entry(mask).or_default().push(land);
                    }
                }
                for (mask, lands) in groups {
                    out.push(ManaWay {
                        sac: Some((1, lands)),
                        yields: Yield::One {
                            mask,
                            count: u32::from(mask != 0),
                        },
                        ..way.clone()
                    });
                }
            } else if !priority && (way.exile_creature || produce.counts_sacrificed_value()) {
                // D-524, D-1455. Activations producing the same quantity
                // are interchangeable. A single permanent can
                // participate in only one payment.
                let mut groups = alloc::collections::BTreeMap::<u32, Vec<ObjectId>>::new();
                for &candidate in &way.sac.as_ref().expect("chosen cost").1 {
                    let count = if way.exile_creature {
                        exile_amount(st, candidate)
                    } else {
                        chars(st, candidate).mana_value()
                    };
                    if count == 0 {
                        continue;
                    }
                    groups.entry(count).or_default().push(candidate);
                }
                for (count, candidates) in groups {
                    out.push(ManaWay {
                        sac: Some((1, candidates)),
                        yields: Yield::One {
                            mask: way.yields.first(),
                            count,
                        },
                        ..way.clone()
                    });
                }
            } else if devotion || pair {
                let template = way.clone();
                out.push(way);
                out.extend(colors.map(|yields| ManaWay {
                    yields,
                    ..template.clone()
                }));
            } else {
                out.push(way);
            }
        }
        if plain != 0 {
            out.insert(
                start,
                ManaWay {
                    id,
                    first_artifact: artifact.then_some(0),
                    scales: Vec::new(),
                    reducers: Vec::new(),
                    ability: None,
                    tap: true,
                    untap: None,
                    sac_self: false,
                    exile_hand: false,
                    cost: ManaRequirement::default(),
                    double_pool: false,
                    recipient_chooses: false,
                    filter: false,
                    limited: false,
                    counters: None,
                    life: tax,
                    risk: 0,
                    sac: None,
                    discard: false,
                    exile_creature: false,
                    taps: None,
                    tap_x: false,
                    forage: false,
                    grave_cards: 0,
                    yields: Yield::One {
                        mask: plain,
                        count: 1,
                    },
                    usage: ManaUse::Both,
                    dependent: false,
                    simple: tax == 0,
                    pays: false,
                    grant: None,
                    carries: false,
                    extra: Vec::new(),
                    same: 0,
                },
            );
        }
    }
    // CR 602.2a, 605.3. Only the owner can use a hand ability.
    // Check the printed card before doing a layer walk for it.
    for &id in &st.zones.hands[p.index()] {
        if !st
            .card_def(id)
            .abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::ExileHandForMana(_)))
            || crate::players::forbids_activation(
                st,
                &activation_rules,
                id,
                crate::players::ActivationKind::Mana,
            )
        {
            continue;
        }
        let tax = chars(st, id).mana_life_tax(st);
        if tax > 0 && i64::from(tax) > i64::from(life) {
            continue;
        }
        for (ability, a) in abilities(st, id) {
            let AbilityDef::ExileHandForMana(mana) = a else {
                continue;
            };
            out.push(ManaWay {
                first_artifact: None,
                scales: Vec::new(),
                reducers: Vec::new(),
                id,
                ability: Some(ability),
                tap: false,
                untap: None,
                sac_self: false,
                exile_hand: true,
                cost: ManaRequirement::default(),
                double_pool: false,
                recipient_chooses: false,
                filter: false,
                limited: false,
                counters: None,
                life: tax,
                risk: 0,
                sac: None,
                discard: false,
                exile_creature: false,
                taps: None,
                tap_x: false,
                forage: false,
                grave_cards: 0,
                yields: Yield::One {
                    mask: 1 << mana.index(),
                    count: 1,
                },
                usage: ManaUse::Both,
                dependent: false,
                simple: false,
                pays: false,
                grant: None,
                carries: false,
                extra: Vec::new(),
                same: 0,
            });
        }
    }
    // CR 106.12b. Each qualifying source modifies production once,
    // even if the source of the mana is sacrificed as a cost.
    let multipliers = production_scales(st, p);
    let reducers = crate::replacement::land_reducers(st);
    for w in out
        .iter_mut()
        .filter(|w| w.tap && !w.pays && !(multipliers.is_empty() && reducers.is_empty()))
    {
        let c = chars(st, w.id);
        let basic = is_basic_land(&c);
        let sacrificed = w.sacrificed_as_cost();
        w.scales
            .extend(multipliers.iter().filter_map(|&(id, only, n)| {
                ((!only || basic) && !(sacrificed && w.id == id)).then_some((id, n))
            }));
        if c.is(CardType::Land) {
            w.reducers.extend(
                reducers
                    .iter()
                    .copied()
                    .filter(|&id| !sacrificed || id != w.id),
            );
            // Resolve activation costs before determining which
            // modifiers are still present (CR 605.3b).
            if !w.reducers.is_empty() && (w.sac_self || w.life > 0) {
                w.simple = false;
            }
        }
        w.dependent |= !w.scales.is_empty() || !w.reducers.is_empty();
    }
    // CR 605.3b. A chosen sacrifice can remove the cap or
    // a multiplier. Keep the projected production paired with
    // its actual sacrifice cost when planning a payment.
    if !priority && !reducers.is_empty() {
        for i in (0..out.len()).rev() {
            let w = &out[i];
            if w.reducers.is_empty() {
                continue;
            }
            let Some((1, candidates)) = &w.sac else {
                continue;
            };
            let mut ordinary = Vec::new();
            let mut variants = Vec::new();
            for &id in candidates {
                if !w.reducers.contains(&id) && !w.scales.iter().any(|&(s, _)| s == id) {
                    ordinary.push(id);
                    continue;
                }
                let mut option = w.clone();
                option.sac = Some((1, vec![id]));
                option.reducers.retain(|&s| s != id);
                option.scales.retain(|&(s, _)| s != id);
                variants.push(option);
            }
            if !variants.is_empty() {
                if !ordinary.is_empty() {
                    let mut option = w.clone();
                    option.sac = Some((1, ordinary));
                    variants.push(option);
                }
                out.splice(i..=i, variants);
            }
        }
    }
    // CR 605.1b, 106.12a. One family requires a tap,
    // another requires a land's ability to actually add mana.
    let bonuses = land_bonuses(st, p);
    for i in (0..out.len()).rev() {
        if out[i].pays || out[i].yields.count() == 0 {
            continue;
        }
        let extras = if out[i].tap {
            tap_extras(st, p, out[i].id)
        } else {
            Vec::new()
        };
        let land =
            !bonuses.is_empty() && !out[i].exile_hand && chars(st, out[i].id).is(CardType::Land);
        if extras.is_empty() && !land {
            continue;
        }
        // CR 106.12a. Split a choice of first type before the planner
        // counts a bonus conditional on making a particular type.
        // Keep the alternatives adjacent since they share the tap.
        let first = out[i].yields.first();
        let split = out[i].colorless().is_none()
            && first.count_ones() > 1
            && ((land && bonuses.iter().any(|&(_, m)| m & first != 0))
                || extras.iter().any(|u| {
                    u.to == p
                        && (u.matching && u.mask.is_some_and(|m| m & first != 0)
                            || u.mask.is_none()
                            || out[i].factor() > 1)
                }));
        let n = if split {
            let mut copies = Vec::new();
            for t in types_in(first) {
                let mut w = out[i].clone();
                let mask = 1 << t.index();
                match &mut w.yields {
                    Yield::One { mask: m, .. } => *m = mask,
                    Yield::Units(v) => v[0] = mask,
                }
                copies.push(w);
            }
            let n = copies.len();
            out.splice(i..=i, copies);
            n
        } else {
            1
        };
        for w in &mut out[i..i + n] {
            let projected = w.projected();
            let yields = projected.as_ref().unwrap_or(&w.yields);
            let fixed = match yields {
                Yield::One { mask, .. } => *mask,
                Yield::Units(v) => v
                    .iter()
                    .filter(|m| m.count_ones() == 1)
                    .fold(0, |a, m| a | m),
            };
            let exact = match yields {
                Yield::One { mask, .. } => mask.count_ones() == 1,
                Yield::Units(v) => v.iter().all(|m| m.count_ones() == 1),
            };
            for (source, mask) in plan_bonuses(st, &bonuses, p, land, fixed, exact, &extras) {
                if !(w.sacrificed_as_cost() && source == w.id) {
                    w.extra.push((Some(source), mask));
                    w.dependent = true;
                }
            }
            for u in extras.iter().filter(|u| u.to == p) {
                match u.mask {
                    Some(m) if u.matching && m & fixed == 0 => {}
                    Some(m) => {
                        for source in u.contributors(st) {
                            if !(w.sacrificed_as_cost() && source == Some(w.id)) {
                                w.extra.push((source, m));
                                w.dependent |= source.is_some();
                            }
                        }
                    }
                    None => w.same += 1,
                }
            }
        }
    }
    out
}

/// One mana a triggered mana ability adds as a permanent is tapped for mana (D-102): whose
/// ability it is, who gets it, and its type — `None`: "one mana of any type that [it]
/// produced" (CR 106.12a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraMana {
    pub source: ObjectId,
    /// CR 106.3. Last known types of the triggered ability's source.
    #[serde(default, skip_serializing_if = "crate::mana::ManaOrigin::is_empty")]
    origin: crate::mana::ManaOrigin,
    pub to: PlayerId,
    pub mask: Option<ManaMask>,
    /// D-405. Only if the mana ability itself made this type.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub matching: bool,
    /// D-2180. Keep the count symbolic until the triggering mana
    /// ability has finished, including its activation costs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    per_subtype: Option<card_model::CreatureType>,
    /// CR 608.2h, 603.2c. If the source left, use its
    /// previous type. Keep each multi-unit instruction together.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    was_land: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    more: bool,
}

impl ExtraMana {
    // Each projected mana unit in the payment planner depends on
    // one specific permanent surviving any simultaneous sacrifice cost.
    fn contributors(&self, st: &GameState) -> impl Iterator<Item = Option<ObjectId>> {
        let kind = self.per_subtype;
        kind.is_none()
            .then_some(None)
            .into_iter()
            .chain(kind.into_iter().flat_map(move |kind| {
                st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(move |&id| chars(st, id).has_subtype(kind.name()))
                    .map(Some)
            }))
    }
}
fn land_source(st: &GameState, id: ObjectId, was_land: bool) -> bool {
    if st.still_there(id) {
        st.object(id).zone == Zone::Battlefield && chars(st, id).is(CardType::Land)
    } else {
        was_land
    }
}

/// CR 607.2d. Re-read live abilities at production, not
/// when the player announced the activation or tapped the land.
fn land_bonuses(st: &GameState, p: PlayerId) -> Vec<(ObjectId, ManaMask)> {
    let mut out = Vec::new();
    for &id in &st.zones.battlefield {
        let mask = chosen_mask(st, id, true, &[]);
        if mask == 0 || controller_of(st, id) != p {
            continue;
        }
        for (_, ability) in abilities(st, id) {
            if matches!(ability, AbilityDef::LandManaBonus) {
                out.push((id, mask));
            }
        }
    }
    out
}

/// CR 605.4a. Count each matching production once, including
/// separate productions by triggered mana abilities on lands.
/// As for D-405, leave out choices not guaranteed to match.
fn plan_bonuses(
    st: &GameState,
    bonuses: &[(ObjectId, ManaMask)],
    p: PlayerId,
    land: bool,
    fixed: ManaMask,
    exact: bool,
    extras: &[ExtraMana],
) -> Vec<(ObjectId, ManaMask)> {
    let mut out = Vec::new();
    if bonuses.is_empty() {
        return out;
    }
    let mut count = |mask| out.extend(bonuses.iter().copied().filter(|&(_, m)| m & mask != 0));
    if land {
        count(fixed);
    }
    let mut group = 0;
    for u in extras {
        if u.to != p || !u.was_land || u.contributors(st).next().is_none() {
            continue;
        }
        let m = u.mask.unwrap_or(if exact { fixed } else { 0 });
        if m.count_ones() == 1 && (!u.matching || m & fixed != 0) {
            group |= m;
        }
        if !u.more {
            count(group);
            group = 0;
        }
    }
    out
}

/// CR 605.1b, 605.4a, 603.2c. One mandatory unrestricted unit
/// for each matching ability. This addition is itself a new
/// event, even if the triggering ability didn't require a tap.
pub(super) fn land_mana_added(st: &mut GameState, p: PlayerId, produced: ManaMask) {
    if produced == 0 {
        return;
    }
    for (source, m) in land_bonuses(st, p) {
        if m & produced == 0 {
            continue;
        }
        let mana = types_in(m)[0];
        execute(
            st,
            GameAction::AddMana {
                origin: crate::mana::ManaOrigin::at(st, source, None),
                amount: 1,
                player: p,
                mana,
                source: Some(source),
            },
        );
        crate::triggers::mana_resolved(st, source, 1);
        // CR 104.4b, 733.4. Only a live land can repeat this
        // same bonus. It just added its own chosen type to its
        // controller's pool. This unconditional instruction has
        // no choices, costs or intervening priority. Only the
        // pool changes, and no condition reads that pool.
        if land_source(st, source, false) && land_bonuses(st, p).contains(&(source, m)) {
            crate::sba::finish(st, None);
            return;
        }
    }
}

/// CR 605.1b, 106.12a (D-102): the mana that triggered mana abilities on the battlefield add
/// when `p` taps `id` for mana, in battlefield order (each ability's units in order).
pub(crate) fn tap_extras(st: &GameState, p: PlayerId, id: ObjectId) -> Vec<ExtraMana> {
    use card_model::{Affected, ManaExtra, ManaTo, Who};
    let mut out = Vec::new();
    let active = st
        .zones
        .battlefield
        .iter()
        .map(|&id| (id, controller_of(st, id), abilities(st, id), None));
    // CR 603.7b,d–e. Each delayed trigger remains independent
    // and keeps its own controller and source identity.
    let delayed = st
        .delayed
        .iter()
        .filter(|d| {
            d.every_time
                && d.from_turn <= st.turn.turn_number
                && st.in_game(d.controller)
                && st.catalog.ability(d.ability).supports_delayed_mana()
        })
        .map(|d| {
            (
                d.source,
                d.controller,
                vec![(d.ability, st.catalog.ability(d.ability))],
                d.source_lki.as_ref(),
            )
        });
    for (src, controller, list, old) in active.chain(delayed) {
        for (ability, a) in list {
            let AbilityDef::ManaTrigger {
                tapped,
                by,
                adds,
                to,
                monarch,
            } = a
            else {
                continue;
            };
            if let Some(who) = monarch
                && !st
                    .monarch
                    .is_some_and(|m| crate::triggers::who_matches(*who, m, controller))
            {
                continue;
            }
            let about = match tapped {
                Affected::This => src == id,
                Affected::Pair => st
                    .paired_with(src)
                    .is_some_and(|other| id == src || id == other),
                Affected::Enchanted => st.objects.get(&src).and_then(|o| o.attached_to) == Some(id),
                Affected::All(sel) => crate::layers::matches(
                    st,
                    &crate::chosen::bind(
                        sel,
                        st.objects.get(&src).map_or(&[], |o| o.chosen.as_slice()),
                    ),
                    &chars(st, id),
                    st.object(id),
                    src,
                    controller,
                ),
                Affected::Remembered | Affected::InZones { .. } | Affected::Qualified { .. } => {
                    false
                }
            };
            let by_ok = match by {
                Who::Any => true,
                Who::You => p == controller,
                Who::Opponent => p != controller,
            };
            if !about || !by_ok {
                continue;
            }
            let to = match to {
                ManaTo::You => controller,
                ManaTo::TappedController => controller_of(st, id),
                ManaTo::Activator => p,
            };
            let colors: ManaMask = ALL & !(1 << ManaType::Colorless.index());
            let was_land = land_source(st, src, old.is_some_and(|c| c.is(CardType::Land)));
            let origin = crate::mana::ManaOrigin::at(st, src, old);
            let start = out.len();
            let mut unit = |mask: Option<ManaMask>| {
                out.push(ExtraMana {
                    origin,
                    source: src,
                    to,
                    mask,
                    was_land,
                    more: false,
                    matching: matches!(adds, ManaExtra::Matching(_) | ManaExtra::MatchingChosen),
                    per_subtype: if let ManaExtra::PerSubtype { kind, .. } = adds {
                        Some(*kind)
                    } else {
                        None
                    },
                })
            };
            match adds {
                ManaExtra::Types(v) => v.iter().for_each(|t| unit(Some(1 << t.index()))),
                ManaExtra::AnyColor => unit(Some(colors)),
                ManaExtra::Combination(n) => (0..*n).for_each(|_| unit(Some(colors))),
                ManaExtra::Matching(t) | ManaExtra::PerSubtype { mana: t, .. } => {
                    unit(Some(1 << t.index()))
                }
                ManaExtra::Chosen | ManaExtra::MatchingChosen => {
                    // CR 607.5a: nothing chosen, nothing added.
                    let m = chosen_mask(st, src, true, &[]);
                    if m != 0 {
                        unit(Some(m));
                    }
                }
                ManaExtra::SameType => unit(None),
                ManaExtra::SameTypeIfLinkedName => {
                    // CR 201.2a, 607.2a, 607.3. Check current names of
                    // the land and the linked cards still in exile.
                    let name = chars(st, id).name;
                    if !ability.granted
                        && ability.gained_from.is_none()
                        && !name.is_empty()
                        && st
                            .linked_exile(src, ability.card)
                            .any(|card| chars(st, card).name == name)
                    {
                        unit(None);
                    }
                }
            }
            if let Some((_, rest)) = out[start..].split_last_mut() {
                for u in rest {
                    u.more = true;
                }
            }
        }
    }
    out
}

/// CR 605.4a (D-102): right after a mana ability with {T} of `id` made `made`, the
/// triggered mana abilities it triggered add their mana: at once where its type is fixed,
/// otherwise in a [`ManaExtrasFrame`] that asks (returned).
fn add_extras(
    p: PlayerId,
    extras: Vec<ExtraMana>,
    made: &[ManaType],
    goal: Option<PayGoal>,
    simple_land: bool,
) -> Option<Frame> {
    if made.is_empty() {
        return None;
    }
    let produced: ManaMask = made.iter().fold(0, |a, t| a | 1 << t.index());
    let mut ask = Vec::new();
    for u in extras {
        let mask = u.mask.unwrap_or(produced);
        if u.matching && mask & produced == 0 {
            continue;
        }
        if mask != 0 {
            ask.push(ExtraMana {
                mask: Some(mask),
                ..u
            });
        }
    }
    // D-407. The fixed extras also wait until the mana-producing
    // event and its replacements have finished. Keep their order.
    ask.sort_by_key(|u| u.mask.is_some_and(|m| m.count_ones() > 1));
    if ask.is_empty() && !simple_land {
        return None;
    }
    Some(Frame::ManaExtras(ManaExtrasFrame {
        player: p,
        primary: simple_land.then_some(produced),
        group: None,
        group_size: None,
        pending: ask,
        goal,
    }))
}

/// CR 605.4a (D-102): the types of extra mana triggered mana abilities add, chosen by the
/// player who gets each — while paying, only types that keep the cost payable (D-019).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaExtrasFrame {
    /// Who tapped the permanent (and is paying, if `goal`).
    pub player: PlayerId,
    pub pending: Vec<ExtraMana>,
    pub goal: Option<PayGoal>,
    /// D-413. For a simple tap, check land bonuses after
    /// the sacrifice and production finish in Apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    primary: Option<ManaMask>,
    /// Types produced so far by the current triggered ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<ManaMask>,
    /// D-2035. Count units even when the types are identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group_size: Option<u32>,
}

impl ManaExtrasFrame {
    fn add(&mut self, st: &mut GameState, mana: ManaType) {
        let u = self.pending.remove(0);
        let amount = u.contributors(st).count() as u32;
        if amount == 0 {
            crate::triggers::mana_resolved(st, u.source, 0);
            return;
        }
        execute(
            st,
            GameAction::AddMana {
                origin: if st.still_there(u.source) {
                    crate::mana::ManaOrigin::at(st, u.source, None)
                } else {
                    u.origin
                },
                amount,
                player: u.to,
                mana,
                source: Some(u.source),
            },
        );
        let group = self.group.take().unwrap_or(0) | (1 << mana.index());
        let size = self.group_size.take().unwrap_or(0).saturating_add(amount);
        if u.more {
            self.group = Some(group);
            self.group_size = Some(size);
        } else {
            crate::triggers::mana_resolved(st, u.source, size);
            if land_source(st, u.source, u.was_land) {
                land_mana_added(st, u.to, group);
            }
        }
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        if let Some(mask) = self.primary.take() {
            land_mana_added(st, self.player, mask);
        }
        if let Some(inp) = input {
            let Some(OptionDesc::Mana { mana }) = inp.picked_one().cloned() else {
                unreachable!("a mana type")
            };
            self.add(st, mana);
        }
        while let Some(u) = self.pending.first().cloned() {
            if st.result.is_some() {
                return Flow::done();
            }
            let mask = u.mask.unwrap_or(ALL);
            let next: Vec<ManaType> = types_in(mask)
                .into_iter()
                .filter(|&t| match &self.goal {
                    Some(g) if u.to == self.player && mask.count_ones() > 1 => {
                        let mut inp = plan_input(st, self.player, g);
                        inp.pool.add(t, 1);
                        inp.floating.extend(
                            self.pending[1..]
                                .iter()
                                .filter(|x| x.to == self.player)
                                .map(|x| {
                                    let m = x.mask.unwrap_or(ALL);
                                    Have::both(m)
                                }),
                        );
                        plan(&inp)
                    }
                    _ => true,
                })
                .collect();
            match next.as_slice() {
                [] => unreachable!("no type keeps the cost payable"),
                [only] => {
                    self.add(st, *only);
                }
                _ => {
                    let options = next
                        .into_iter()
                        .map(|mana| OptionDesc::Mana { mana })
                        .collect();
                    let to = u.to;
                    return Flow::ask(
                        Frame::ManaExtras(self),
                        to,
                        ChoiceKind::ChooseColor,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    );
                }
            }
        }
        Flow::done()
    }
}

// ---------------------------------------------------------------------- the planner

/// Everything the planner needs: the cost and what could pay it.
#[derive(Clone, Debug)]
pub(crate) struct PlanInput {
    /// CR 701.59b. No subset of the available cards meets the threshold.
    threshold_missing: bool,
    /// Remaining generic mana eligible for waterbend.
    waterbend: u32,
    spend_as: Conversions,
    /// Only this particular permanent's mana activations can use
    /// its own conversion. No other cost can reserve that permission.
    source_costs: BTreeMap<ObjectId, Convert>,
    creature_ways: BTreeSet<ObjectId>,
    /// CR 601.2b,f. Available only while testing remaining
    /// color announcements, before any mana abilities.
    pub(super) colored_cut: [u32; 5],
    /// D-970. Excess after known colors. Each unit may reduce
    /// one matching hybrid symbol or one generic mana.
    pub(super) flexible_cut: [u32; 5],
    /// D-519. Permanents eligible for a separate sacrifice.
    additional_sacrifice: Option<Vec<ObjectId>>,
    /// D-2374. Reserve the full group before any other zone changes.
    casualties: Option<(usize, Vec<ObjectId>)>,
    keep_for_exile: bool,
    sacrifice_names: Option<SacrificeNames>,
    /// D-534, D-1005, D-1255. A payment needs these
    /// permanents to stay in play through mana production.
    keep: Option<(usize, Vec<ObjectId>)>,
    /// D-534. A permanent promised to an outer untap payment
    /// must still be tapped at the end of mana production.
    keep_tapped: bool,
    permissions: Vec<(ObjectId, Conversions)>,
    /// The mana to pay.
    pub req: ManaRequirement,
    /// D-252b. Used to find an automatic choice that makes progress.
    filter_limit: u32,
    /// Floating mana usable on both this goal and mana abilities.
    pub pool: ManaPool,
    /// D-1142. Original units omitted from the unrestricted pool.
    /// Their additional units are unrestricted even if the originals
    /// cannot be used toward either cost.
    other_types: ManaPool,
    /// Restricted mana in the pool that may pay `req` (and nothing else here).
    pub restricted: ManaPool,
    /// Individual units, including mana whose type is yet to be chosen
    /// and mana usable only on another mana ability.
    floating: Vec<Have>,
    bundles: Vec<Bundle>,
    /// D-522. Each unit can choose its type independently.
    repeated: Vec<Bundle>,
    /// Cards on the battlefield that would reach this payer's graveyard
    /// if sacrificed for mana (not for the spell's own additional cost).
    pub delve_sacs: BTreeSet<ObjectId>,
    /// CR 601.2g–h, 702.138. How many cards still have to reach
    /// the graveyard during mana production before we may spend any
    /// extras on generic mana (and whether we can spend them).
    escape_shortfall: usize,
    /// CR 701.61a. Either reserve a Food or reach three graveyard cards.
    forage: bool,
    /// D-1307. Available graveyard cards, outer reserve and delve units.
    grave_mana: Option<(usize, usize, usize)>,
    craft: bool,
    delve: bool,
    pub ways: Vec<ManaWay>,
    pub life: i64,
    loss_factor: i64,
    life_sources: Vec<ObjectId>,
    /// D-1805. A life substitution can be permitted on the outer
    /// price, on intervening mana activations, on both or on neither.
    direct_life: bool,
    nested_life: bool,
    spend_chosen: bool,
    /// Life the cost itself asks for.
    pub life_cost: u32,
    /// "Sacrifice N [permanents]" in the cost itself: how many, and the candidates.
    pub sac: Option<(u32, Vec<ObjectId>)>,
    /// "Tap N untapped [permanents] you control" in the cost itself: how many, and the
    /// candidates (none of them can be tapped for mana as well).
    pub tap: Option<(u32, Vec<ObjectId>)>,
    /// Unchosen part of a mana ability's payment during a choice (D-239).
    remaining_taps: Option<(u32, Vec<ObjectId>)>,
    /// Eligible hand cards that must survive all mana activations.
    hand: Option<(u32, Vec<ObjectId>)>,
    retrace: Option<Vec<ObjectId>>,
    counters: Option<CounterReserve>,
}

/// CR 609.4b. Conversion is available at payment only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Convert {
    #[default]
    Normal,
    SourceAsColor(ManaType),
    AnyColor,
    AnyType,
}
impl Convert {
    fn source_activation(method: card_model::ActivationMana) -> Self {
        use card_model::ActivationMana;
        match method {
            ActivationMana::FromColor(c) => Self::SourceAsColor(ManaType::from_color(c)),
            ActivationMana::AnyColor => Self::AnyColor,
            ActivationMana::AnyType => Self::AnyType,
        }
    }
    fn substitutes(self, mask: ManaMask) -> ManaMask {
        match self {
            Self::SourceAsColor(t) if Self::AnyColor.covers(mask) => 1 << t.index(),
            mode if mode.covers(mask) => ALL,
            _ => 0,
        }
    }
    fn covers(self, mask: ManaMask) -> bool {
        match self {
            Self::Normal | Self::SourceAsColor(_) => false,
            Self::AnyColor => mask & 0b11111 != 0,
            Self::AnyType => mask & ALL != 0,
        }
    }
    /// After announcements and direct payments the flexible
    /// symbols can be satisfied by any actual pool units.
    fn pool_price(self, mut req: ManaRequirement) -> ManaRequirement {
        if matches!(self, Self::AnyColor | Self::AnyType) {
            // Also allow a pool-only availability check before
            // announcing the individual hybrid symbols.
            req.generic = req.generic.saturating_add(req.hybrid_units());
            req.hybrid = Default::default();
        }
        for (i, n) in req.specific.iter_mut().enumerate() {
            if self.covers(1 << i) {
                req.generic = req.generic.saturating_add(core::mem::take(n));
            }
        }
        req
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Conversions {
    goal: Convert,
    activation: Convert,
    creature_costs: bool,
}
impl Conversions {
    fn with(self, other: Self) -> Self {
        Self {
            goal: self.goal.max(other.goal),
            activation: self.activation.max(other.activation),
            // Any global ability permission already covers these.
            creature_costs: (self.creature_costs || other.creature_costs)
                && self.activation.max(other.activation) == Convert::Normal,
        }
    }
}

fn creature_way(st: &GameState, p: PlayerId, id: ObjectId) -> bool {
    st.objects
        .get(&id)
        .is_some_and(|o| o.zone == Zone::Battlefield)
        && {
            let c = chars(st, id);
            c.controller == p && c.is(CardType::Creature)
        }
}

fn permissions(st: &GameState, p: PlayerId, payee: Option<Payee>) -> Vec<(ObjectId, Conversions)> {
    // D-481, D-837. The permission follows the card onto the stack
    // for this spell only. It never applies to mana activations.
    let grant = match payee {
        Some(Payee::Spell(id) | Payee::SpellFace(id, _))
            if st.objects.get(&id).is_some_and(|o| {
                o.special_exile == Some(crate::objects::SpecialExile::SearchGrant { player: p })
                    || o.special_exile
                        == Some(crate::objects::SpecialExile::CastAnyColor { player: p })
                    || crate::players::permission_any_color(st, p, id)
            }) =>
        {
            Some((
                id,
                Conversions {
                    goal: Convert::AnyColor,
                    ..Default::default()
                },
            ))
        }
        Some(Payee::Spell(id) | Payee::SpellFace(id, _))
            if crate::players::exile_colorless_as_color(st, p, id) =>
        {
            Some((
                id,
                Conversions {
                    goal: Convert::SourceAsColor(ManaType::Colorless),
                    ..Default::default()
                },
            ))
        }
        _ => None,
    };
    let mut rules:Vec<_>=crate::players::spend_as(st, p)
        .filter_map(|(id, rule)| {
            let (any_type,spell_type)=match rule{
                card_model::PlayerRule::SpendManaAs{any_type,creature_spells}=>(*any_type,creature_spells.then_some(CardType::Creature)),
                card_model::PlayerRule::PlaneswalkerSpellMana=>(false,Some(CardType::Planeswalker)),
                card_model::PlayerRule::SourceActivationMana(method)=>{
                    if !matches!(payee,Some(Payee::Ability(source)|Payee::GainedAnyColor(source)) if source==id){return None;}
                    return Some((id,Conversions{goal:Convert::source_activation(*method),..Default::default()}));
                }
                card_model::PlayerRule::CreatureActivationMana=>{
                    let goal=if matches!(payee,Some(Payee::Ability(source)|Payee::GainedAnyColor(source)) if creature_way(st,p,source)){Convert::AnyColor}else{Convert::Normal};
                    return Some((id,Conversions{goal,creature_costs:true,..Default::default()}));
                }
                _=>return None,
            };
            let mode = if any_type {
                Convert::AnyType
            } else {
                Convert::AnyColor
            };
            // D-1536. Inspect the proposed face during planning and
            // the spell on the stack for the payment itself.
            let activation = if let Some(needed) = spell_type {
                let c = match payee {
                    Some(Payee::Spell(id)) => chars(st, id),
                    Some(Payee::SpellFace(id, f)) => crate::layers::chars_as(st, id, f),
                    _ => return None,
                };
                if !c.is(needed) {
                    return None;
                }
                Convert::Normal
            } else {
                mode
            };
            Some((
                id,
                Conversions {
                    goal: mode,
                    activation,
                    creature_costs:false,
                },
            ))
        })
        .chain(grant)
        .collect();
    // CR 611.3b. The grant remains on the recipient
    // through payment. D-501 reserves it in the planner.
    if let Some(Payee::GainedAnyColor(id))=payee
        && st.objects.get(&id).is_some_and(|o|o.zone==Zone::Battlefield)
        && controller_of(st,id)==p
        && abilities(st,id).into_iter().any(|(_,a)|matches!(a,AbilityDef::Static{effects,..}
            if effects.iter().any(|e|matches!(e,card_model::ContinuousEffect::GainActivated{any_color:true,..})))) {
            rules.push((id,Conversions{goal:Convert::AnyColor,..Default::default()}));
    }
    rules
}

fn eligible(req: &ManaRequirement) -> bool {
    req.hybrid_units() > 0 || req.specific.iter().any(|n| *n != 0)
}

/// CR 609.4b. The mana ability pays its own price. A
/// permission to cast an outer spell does not apply here.
fn for_activation(st: &GameState, p: PlayerId, w: &ManaWay) -> Convert {
    if !eligible(&w.cost) {
        return Convert::Normal;
    }
    let payee = if w.ability.is_some_and(|a| a.gained_any_color) {
        Payee::GainedAnyColor(w.id)
    } else {
        Payee::Ability(w.id)
    };
    permissions(st, p, Some(payee))
        .into_iter()
        .map(|(_, a)| a.goal)
        .max()
        .unwrap_or_default()
}

pub(super) fn pool_price(
    st: &GameState,
    p: PlayerId,
    payee: Option<Payee>,
    req: ManaRequirement,
    any_type: bool,
) -> ManaRequirement {
    price_and_source(st, p, payee, req, any_type).0
}

/// CR 609.4b. A single-type substitute needs an actual assignment
/// at payment. Only broader permissions can ignore the symbol's color.
pub(super) fn price_and_source(
    st: &GameState,
    p: PlayerId,
    payee: Option<Payee>,
    req: ManaRequirement,
    any_type: bool,
) -> (ManaRequirement, Option<ManaType>) {
    if !eligible(&req) {
        return (req, None);
    }
    let mode = if any_type {
        Convert::AnyType
    } else {
        permissions(st, p, payee)
            .into_iter()
            .map(|(_, a)| a.goal)
            .max()
            .unwrap_or_default()
    };
    let source = if let Convert::SourceAsColor(t) = mode {
        Some(t)
    } else {
        None
    };
    (mode.pool_price(req), source)
}

/// A discounted first activation can use floating mana or a
/// nonartifact producer. An earlier artifact tap would use up
/// the discount before this activation could begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Demand {
    Outer,
    Activation,
    FirstArtifact,
}
type Want = (ManaMask, Demand, u32);
/// A unit of mana that could be had: the types it can be when paying the cost, and when
/// paying a mana ability's cost.
#[derive(Clone, Copy, Debug)]
struct Have {
    goal: ManaMask,
    activation: ManaMask,
    // CR 609.4b. A conversion can widen the acceptable types
    // without changing a specific requirement to a generic one.
    nongeneric: bool,
    artifact: bool,
}
impl Have {
    fn new(goal: ManaMask, activation: ManaMask) -> Self {
        Self {
            goal,
            activation,
            nongeneric: false,
            artifact: false,
        }
    }
    fn both(mask: ManaMask) -> Self {
        Self::new(mask, mask)
    }
}
/// Multiple units sharing a single choice of type and use.
type Bundle = (Have, u32);
impl PlanInput {
    fn consume_artifact_discount(&mut self) {
        for w in &mut self.ways {
            w.restore_artifact_price();
        }
    }

    fn add_bundle(&mut self, unit: Have, count: u32) {
        if count > 1 {
            self.bundles.push((unit, count));
        } else if count == 1 {
            self.floating.push(unit);
        }
    }
}

/// CR 106.6, 106.12b. Bipartite matching with capacities.
/// A source that makes thousands of identical units has one
/// capacity. Reroute previously assigned units along augmenting
/// paths, always in source order.
fn matching(want: &[Want], have: &[Bundle], spend_as: Conversions, cuts: usize) -> bool {
    if want.is_empty() {
        return true;
    }
    if have.iter().map(|b| u64::from(b.1)).sum::<u64>()
        < want.iter().map(|w| u64::from(w.2)).sum::<u64>()
    {
        return false;
    }
    let fits = |i: usize, j: usize| {
        let (mask, purpose, _) = want[i];
        let cost = purpose != Demand::Outer;
        let Have {
            goal,
            activation: ability,
            nongeneric,
            artifact,
        } = have[j].0;
        if artifact && purpose == Demand::FirstArtifact {
            return false;
        }
        if nongeneric && mask & GENERIC != 0 {
            return false;
        }
        if j < cuts {
            return !cost
                && if mask & GENERIC != 0 {
                    goal & GENERIC != 0
                } else {
                    mask & goal != 0
                };
        }
        // CR 701.67b. Only these generic slots can be paid
        // with a waterbend tap. Actual mana and other direct
        // payments can cover either kind of generic slot.
        if !cost && mask == GENERIC {
            return ability & GENERIC != 0 || goal & (ALL | GENERIC) != 0;
        }
        let (unit, mode) = if cost {
            (ability & !GENERIC, spend_as.activation)
        } else {
            (goal, spend_as.goal)
        };
        mask & unit != 0
            || (unit & ALL != 0
                && unit & (BLACK_LIFE | GENERIC) == 0
                && unit & mode.substitutes(mask) != 0)
    };
    if want.len() == 1 {
        return have
            .iter()
            .enumerate()
            .filter(|(j, _)| fits(0, *j))
            .map(|(_, b)| u64::from(b.1))
            .sum::<u64>()
            >= u64::from(want[0].2);
    }
    struct Matching<'a> {
        edges: Vec<Vec<usize>>,
        free: Vec<u32>,
        assigned: Vec<Vec<u32>>,
        seen: &'a mut [bool],
    }
    impl Matching<'_> {
        fn augment(&mut self, i: usize, n: u32) -> u32 {
            for k in 0..self.edges[i].len() {
                let j = self.edges[i][k];
                if self.seen[j] {
                    continue;
                }
                self.seen[j] = true;
                if self.free[j] > 0 {
                    let take = self.free[j].min(n);
                    self.free[j] -= take;
                    self.assigned[i][j] += take;
                    return take;
                }
                for prev in 0..self.assigned.len() {
                    let held = self.assigned[prev][j];
                    if i != prev && held > 0 {
                        let take = self.augment(prev, n.min(held));
                        if take > 0 {
                            self.assigned[prev][j] -= take;
                            self.assigned[i][j] += take;
                            return take;
                        }
                    }
                }
            }
            0
        }
    }
    let mut seen = vec![false; have.len()];
    let mut flow = Matching {
        edges: (0..want.len())
            .map(|i| (0..have.len()).filter(|&j| fits(i, j)).collect())
            .collect(),
        free: have.iter().map(|b| b.1).collect(),
        assigned: vec![vec![0; have.len()]; want.len()],
        seen: &mut seen,
    };
    let mut order: Vec<usize> = (0..want.len()).collect();
    order.sort_by_key(|&u| (want[u].0.count_ones(), u));
    for i in order {
        let mut need = want[i].2;
        while need > 0 {
            flow.seen.fill(false);
            let paid = flow.augment(i, need);
            if paid == 0 {
                return false;
            }
            need -= paid;
        }
    }
    true
}

fn wants(
    req: &ManaRequirement,
    for_cost: Demand,
    times: u32,
    out: &mut Vec<Want>,
    source_cost: Convert,
    waterbend: u32,
) {
    if times == 0 {
        return;
    }
    let mut add = |mask: ManaMask, n: u32| {
        let mask = if mask & BLACK != 0 && mask & GENERIC == 0 {
            mask | BLACK_LIFE
        } else {
            mask
        };
        // CR 609.4b. Widen only this activation’s eligible
        // mana types. Only printed black can be paid with life.
        let mask = mask | source_cost.substitutes(mask);
        let count = n.saturating_mul(times);
        if count == 0 {
            return;
        }
        if let Some(w) = out.iter_mut().find(|w| w.0 == mask && w.1 == for_cost) {
            w.2 = w.2.saturating_add(count);
        } else {
            out.push((mask, for_cost, count));
        }
    };
    for (t, &n) in req.specific.iter().enumerate() {
        add(1 << t, n);
    }
    for m in req.hybrid_masks() {
        add(m, 1);
    }
    let direct = req.generic.min(waterbend);
    add(GENERIC, direct);
    add(ALL | GENERIC, req.generic - direct);
}

/// How many multi-mana ways with a real choice of ONE type are tried with each type
/// (D-049); beyond that each counts as a single mana, which can only under-estimate.
const BRANCHING: usize = 4;
/// How many combinations of mana-costing and sacrificing abilities are tried.
const COMBINATIONS: u32 = 4096;

/// Two mana sources are interchangeable only when they both fit the
/// same outstanding costs as well as making the same mana (D-239).
struct Kind {
    makes: Vec<(Yield, u32, ManaUse, u32)>,
    outer: bool,
    taps: Vec<bool>,
    members: Vec<usize>,
}

/// Distinct untapped objects needed by the chosen mana abilities. Keep
/// equal lists together, both for repeated activations and for large
/// groups of tokens. Only expand to slots for an overlapping matching.
#[derive(Default)]
struct TapNeeds {
    sets: Vec<(usize, Vec<ObjectId>)>,
    /// The first slots discard hand cards for mana.
    discards: usize,
    // When the outer cost taps something too, it has to survive any
    // earlier sacrifices. Reserve those slots in the same matching.
    sacrifices: Vec<Vec<ObjectId>>,
    // CR 701.20. Exile competes with sacrificing and
    // tapping to pay the outer cost, but cannot pay delve.
    exiles: Vec<Vec<ObjectId>>,
    /// Newly available graveyard cards from sacrifices already assigned.
    new_cards: usize,
}

impl TapNeeds {
    fn require(&mut self, count: u32, ids: &[ObjectId], gone: &[ObjectId]) -> bool {
        let ids: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| !gone.contains(id))
            .collect();
        if let Some((n, _)) = self.sets.iter_mut().find(|(_, c)| *c == ids) {
            *n += count as usize;
            return *n <= ids.len();
        }
        if ids.len() < count as usize {
            return false;
        }
        self.sets.push((count as usize, ids));
        true
    }

    fn available(&self, used: &BTreeSet<ObjectId>, delve: &BTreeSet<ObjectId>) -> Option<usize> {
        if self.sacrifices.is_empty()
            && self.exiles.is_empty()
            && self.discards == 0
            && let [(count, ids)] = self.sets.as_slice()
        {
            return (ids.iter().filter(|id| !used.contains(id)).count() >= *count).then_some(0);
        }
        let mut slots = self.sacrifices.clone();
        for (n, ids) in &self.sets {
            let remaining: Vec<_> = ids
                .iter()
                .copied()
                .filter(|id| !used.contains(id))
                .collect();
            if remaining.len() < *n {
                return None;
            }
            slots.extend(core::iter::repeat_n(remaining, *n));
        }
        slots.extend(self.exiles.iter().cloned());
        assign(&slots, self.sacrifices.len() + self.discards, delve)
    }
}

/// The alternatives of one permanent's ways that cost nothing but tapping it (or
/// sacrificing it): each a list of (yield, restricted).
struct Group<'a> {
    ways: Vec<&'a ManaWay>,
}

impl Group<'_> {
    /// All alternatives make one mana: one unit with every type any of them could make.
    fn merged(&self) -> Option<Have> {
        let single = self.ways.iter().all(|w| {
            let y = w.plan_yield();
            (w.factor() == 1 && matches!(y, Yield::One { count: 1, .. })) || y.count() == 0
        });
        // A tap with distinct spending rules is a choice between
        // them. ORing its types must not erase the generic restriction.
        if !single {
            return None;
        }
        let mut units = self.ways.iter().map(|w| w.unit(0, w.plan_yield().first()));
        let mut result = units.next()?;
        for unit in units {
            if result.nongeneric != unit.nongeneric || result.artifact != unit.artifact {
                return None;
            }
            result.goal |= unit.goal;
            result.activation |= unit.activation;
        }
        Some(result)
    }

    fn max_units(&self) -> u32 {
        self.ways.iter().map(|w| w.plan_count()).max().unwrap_or(0)
    }
}

/// CR 122.1. Counters of eligible kinds grouped by permanent.
#[derive(Clone, Debug)]
struct CounterReserve {
    sacrifices: Option<Box<CounterSacrifices>>,
    single_holder: bool,
    kind: Option<CounterKind>,
    need: u64,
    on: Vec<(ObjectId, u64)>,
}

/// D-1142. Try one pool doubler after its own payment. Reserve
/// every tap projected here before passing the remaining costs to
/// the ordinary solver. More involved sources may be floated first.
fn plan_double(inp: &PlanInput) -> bool {
    let mut base = inp.clone();
    base.ways.retain(|w| !w.double_pool);
    if plan(&base) {
        return true;
    }
    for double in inp.ways.iter().filter(|w| w.double_pool) {
        let mut setup = base.clone();
        setup.life = setup
            .life
            .saturating_sub(i64::from(double.life).saturating_mul(setup.loss_factor));
        if setup.life < 0 {
            continue;
        }
        reserve_tap(&mut setup, double.id, false);
        let can_pay = |setup: &PlanInput, artifact_used: bool| {
            let mut cost = double.cost;
            if artifact_used {
                cost.generic += double.first_artifact.unwrap_or(0);
            }
            for (_, paid) in allocations(&setup.pool, &cost, 0, Convert::Normal) {
                let mut next = setup.clone();
                if artifact_used || double.first_artifact.is_some() {
                    next.consume_artifact_discount();
                }
                cost.pay(&mut next.pool, &alloc_of(&paid));
                let factor = double.factor();
                for t in ManaType::ALL {
                    let i = t.index();
                    let count = next.pool.amounts[i].saturating_add(next.other_types.amounts[i]);
                    next.pool.add(t, count.saturating_mul(factor));
                }
                if plan(&next) {
                    return true;
                }
            }
            false
        };
        if can_pay(&setup, false) {
            return true;
        }
        // CR 601.2g. Only fixed taps without other costs can be
        // brought forward without deciding a different activation.
        let mut tapped = false;
        let mut artifact_used = false;
        // Try nonartifacts first so an artifact tap does not silently
        // increase the price of the doubler in every branch.
        for way in base
            .ways
            .iter()
            .filter(|w| w.first_artifact.is_none())
            .chain(base.ways.iter().filter(|w| w.first_artifact.is_some()))
        {
            if !way.simple
                || !way.tap
                || way.sac_self
                || way.life != 0
                || way.carries
                || way.usage != ManaUse::Both
                || way.pays
                || way.cost.total() != 0
                || !setup.ways.iter().any(|w| w.id == way.id && w.tap)
            {
                continue;
            }
            let Yield::One { mask, count } =
                way.projected().as_ref().unwrap_or(&way.yields).clone()
            else {
                continue;
            };
            if mask.count_ones() != 1 {
                continue;
            }
            if !artifact_used && way.first_artifact.is_some() && tapped && can_pay(&setup, false) {
                return true;
            }
            let mana = types_in(mask)[0];
            reserve_tap(&mut setup, way.id, false);
            setup.pool.add(mana, count.saturating_mul(way.factor()));
            artifact_used |= way.first_artifact.is_some();
            tapped = true;
        }
        if tapped && can_pay(&setup, artifact_used) {
            return true;
        }
    }
    false
}

/// D-1368. Name characteristics on the battlefield, including copy
/// effects. The live pool can shrink as mana abilities consume tokens.
#[derive(Clone, Debug)]
pub(super) struct SacrificeNames(BTreeMap<ObjectId, String>);
impl SacrificeNames {
    pub(super) fn new(st: &GameState, pool: &[ObjectId]) -> Self {
        Self(pool.iter().map(|&id| (id, chars(st, id).name)).collect())
    }

    fn compatible(&self, id: ObjectId, picked: &[ObjectId]) -> bool {
        let name = &self.0[&id];
        !name.is_empty()
            && picked.iter().all(|p| {
                !name
                    .split(" // ")
                    .any(|a| self.0[p].split(" // ").any(|b| a == b))
            })
    }

    // CR 201.2b. Test each set once. None stops a bounded search.
    fn any_set(
        &self,
        pool: &[ObjectId],
        n: usize,
        picked: &mut Vec<ObjectId>,
        accept: &mut impl FnMut(&[ObjectId]) -> Option<bool>,
    ) -> Option<bool> {
        if picked.len() == n {
            return accept(picked);
        }
        for (i, &id) in pool.iter().enumerate() {
            if self.compatible(id, picked) {
                picked.push(id);
                let ok = self.any_set(&pool[i + 1..], n, picked, accept)?;
                picked.pop();
                if ok {
                    return Some(true);
                }
            }
        }
        Some(false)
    }

    /// Mana production is over. Two objects with the same name
    /// now admit the same completions, but each can still be picked.
    pub(super) fn next_choices(
        &self,
        pool: &[ObjectId],
        n: usize,
        picked: &[ObjectId],
    ) -> Vec<ObjectId> {
        let unique: BTreeMap<_, _> = pool.iter().map(|&id| (&self.0[&id], id)).collect();
        let representatives: Vec<_> = unique.values().copied().collect();
        let mut options = BTreeSet::new();
        let mut prefix = picked.to_vec();
        for &id in &representatives {
            if self.compatible(id, picked) {
                prefix.push(id);
                if self.any_set(&representatives, n, &mut prefix, &mut |_| Some(true)) == Some(true)
                {
                    options.insert(&self.0[&id]);
                }
                prefix.pop();
            }
        }
        pool.iter()
            .copied()
            .filter(|id| options.contains(&self.0[id]))
            .collect()
    }
}

/// D-066. Check groups once in stable order, without recursion for
/// each selected object. Keep the usual budget for combined payments.
pub(super) fn any_group(
    eligible: &[ObjectId],
    n: usize,
    mut accept: impl FnMut(&[ObjectId]) -> bool,
) -> bool {
    if n > eligible.len() {
        return false;
    }
    let mut indices: Vec<_> = (0..n).collect();
    let mut chosen = Vec::with_capacity(n);
    for _ in 0..COMBINATIONS {
        chosen.clear();
        chosen.extend(indices.iter().map(|&i| eligible[i]));
        if accept(&chosen) {
            return true;
        }
        let Some(i) = (0..n).rev().find(|&i| indices[i] < eligible.len() - n + i) else {
            break;
        };
        indices[i] += 1;
        for j in i + 1..n {
            indices[j] = indices[j - 1] + 1;
        }
    }
    false
}

/// Can `inp.req` be paid (CR 601.2g–h)?
pub(crate) fn plan(inp: &PlanInput) -> bool {
    if inp.threshold_missing {
        return false;
    }
    if let Some(payable) = inp
        .counters
        .as_ref()
        .and_then(|pay| pay.sacrifices.as_ref())
        .and_then(|cost| cost.payable(inp))
    {
        return payable;
    }
    // CR 118.10, 601.2g–h. Tapping one for mana is fine. Losing
    // one to another cost cannot also fund a granted casualty.
    if let Some((n, eligible)) = &inp.casualties {
        let mut trial = inp.clone();
        trial.casualties = None;
        if *n > eligible.len() || !plan(&trial) {
            return false;
        }
        return any_group(eligible, *n, |chosen| {
            let mut next = trial.clone();
            for &id in chosen {
                next.preserve(id);
            }
            if let Some(cost) = next
                .counters
                .as_mut()
                .and_then(|pay| pay.sacrifices.as_mut())
            {
                cost.reserve_granted(chosen);
            }
            if let Some((_, pool)) = &mut next.sac {
                pool.retain(|id| !chosen.contains(id));
            }
            if let Some(pool) = &mut next.additional_sacrifice {
                pool.retain(|id| !chosen.contains(id));
            }
            if next.keep_for_exile
                && let Some((_, pool)) = &mut next.keep
            {
                pool.retain(|id| !chosen.contains(id));
            }
            plan(&next)
        });
    }
    if let Some(names) = &inp.sacrifice_names {
        let Some((count, pool)) = &inp.sac else {
            return false;
        };
        let n = *count as usize;
        // D-019. Check that mana can be paid before enumerating
        // groups and reserve the exact identities in each trial.
        let mut trial = inp.clone();
        trial.sacrifice_names = None;
        trial.sac = None;
        if pool
            .iter()
            .map(|id| &names.0[id])
            .filter(|name| !name.is_empty())
            .collect::<BTreeSet<_>>()
            .len()
            < n
            || !plan(&trial)
        {
            return false;
        }
        let mut budget = COMBINATIONS;
        return names.any_set(pool, n, &mut Vec::new(), &mut |picked| {
            budget = budget.checked_sub(1)?;
            let mut next = trial.clone();
            for &id in picked {
                next.preserve(id);
            }
            Some(plan(&next))
        }) == Some(true);
    }
    // CR 702.167. After using existing graveyard cards, split the
    // remaining count between battlefield objects and new cards from
    // mana sacrifices. Only enumerate counts, never sets. The usual
    // assignment keeps the two groups disjoint.
    if inp.craft {
        let Some((_, candidates)) = &inp.sac else {
            return false;
        };
        let need = inp.escape_shortfall;
        let fewest = need.saturating_sub(inp.delve_sacs.len());
        // Foraging for mana may use some of the existing materials.
        // In that case allow replacing them with battlefield objects.
        let most = inp
            .grave_mana
            .map_or(need, |(_, reserve, _)| reserve)
            .min(candidates.len());
        let mut route = inp.clone();
        route.craft = false;
        for n in (fewest..=most).rev().take(COMBINATIONS as usize) {
            route.escape_shortfall = need.saturating_sub(n);
            if let Some((cards, reserve, credits)) = inp.grave_mana {
                route.grave_mana = Some((cards, reserve - n, credits));
            }
            if route.escape_shortfall > 0 && route.req.total() == 0 {
                break;
            }
            if n == 0 {
                route.sac = None;
            } else {
                route.sac.as_mut().expect("materials").0 = n as u32;
            }
            if plan(&route) {
                return true;
            }
        }
        return false;
    }
    // CR 601.2g–h. A sacrifice made for mana may supply the third
    // graveyard card. A token or redirected card cannot. Test each
    // payment separately so a Food is never sacrificed twice.
    if inp.forage {
        let mut route = inp.clone();
        route.forage = false;
        let food = route.sac.take();
        if (route.escape_shortfall == 0 || route.req.total() > 0) && plan(&route) {
            return true;
        }
        route.sac = food;
        route.escape_shortfall = 0;
        if let Some((cards, reserve, credits)) = &mut route.grave_mana {
            *reserve = 0;
            if route.delve {
                // The Food branch frees the reserved cards for delve.
                // Keep generic credits at the front so graveyard mana
                // abilities can still claim their own cards first.
                let n = (*cards)
                    .min(route.req.generic as usize)
                    .saturating_sub(*credits);
                route
                    .floating
                    .splice(..0, core::iter::repeat_n(Have::new(GENERIC, 0), n));
                *credits += n;
            }
        }
        return plan(&route);
    }
    if inp.ways.iter().any(|w| w.double_pool) {
        return plan_double(inp);
    }
    if let Some((count, eligible)) = &inp.keep {
        // CR 601.2g–h. Reserve distinct objects that can
        // survive mana payments. Tapping them remains legal.
        // As in D-066, try only the bounded set of alternatives.
        let n = *count;
        if n == 0 || n > eligible.len() {
            return false;
        }
        return any_group(eligible, n, |chosen| {
            let mut next = inp.clone();
            next.keep = None;
            for &id in chosen {
                next.preserve(id);
                if inp.keep_tapped {
                    for way in &mut next.ways {
                        if way.id == id
                            && let Some(n) = &mut way.untap
                        {
                            *n = n.saturating_sub(1);
                        }
                    }
                }
            }
            plan(&next)
        });
    }
    // CR 118.10, 601.2g–h. Preserve one eligible permanent through
    // mana production and every other permanent-moving cost.
    // It can still be tapped for mana or a separate payment.
    if let Some(eligible) = &inp.additional_sacrifice {
        return eligible.iter().any(|&chosen| {
            let mut next = inp.clone();
            next.additional_sacrifice = None;
            next.preserve(chosen);
            if let Some((_, pool)) = &mut next.sac {
                pool.retain(|&id| id != chosen);
            }
            plan(&next)
        });
    }
    if plan_payments(inp) {
        return true;
    }
    // CR 601.2g–h. Keep the granting permanent until
    // payment. Each of two independent scopes may use a
    // different strongest permission.
    for (i, &(id, a)) in inp.permissions.iter().enumerate() {
        let mut keep = inp.clone();
        keep.preserve(id);
        keep.spend_as = keep.spend_as.with(a);
        if plan_payments(&keep) {
            return true;
        }
        for &(other, b) in &inp.permissions[i + 1..] {
            let both = keep.spend_as.with(b);
            if both != keep.spend_as && both != inp.spend_as.with(b) {
                let mut pair = keep.clone();
                pair.preserve(other);
                pair.spend_as = both;
                if plan_payments(&pair) {
                    return true;
                }
            }
        }
    }
    false
}

impl PlanInput {
    fn preserve(&mut self, id: ObjectId) {
        self.ways
            .retain(|w| !((w.sac_self || w.exile_hand) && w.id == id));
        for w in &mut self.ways {
            if let Some((_, ids)) = &mut w.sac {
                ids.retain(|&other| other != id);
            }
        }
    }
}

fn plan_payments(inp: &PlanInput) -> bool {
    if !inp.ways.iter().any(ManaWay::only_life) {
        return plan_other_payments(inp);
    }
    // CR 601.2g. Use these before any sacrifice that
    // removes the ability. For each type, the cheapest
    // unrestricted production covers every other copy.
    let mut prices = [None; 6];
    let mut rest = inp.clone();
    rest.ways.retain(|w| {
        if !w.only_life() {
            return true;
        }
        for t in types_in(w.yields.first()) {
            let n = prices[t.index()].get_or_insert(w.life);
            *n = (*n).min(w.life);
        }
        false
    });
    if plan_other_payments(&rest) {
        return true;
    }
    // Group equal prices. Every activation has an independent
    // choice of type, so a single capacity can pay different symbols.
    let mut groups: Vec<(u32, ManaMask)> = Vec::new();
    for (i, price) in prices.into_iter().enumerate() {
        let Some(price) = price else {
            continue;
        };
        if let Some((_, mask)) = groups.iter_mut().find(|(n, _)| *n == price) {
            *mask |= 1 << i;
        } else {
            groups.push((price, 1 << i));
        }
    }
    groups.sort_unstable();
    let mut budget = COMBINATIONS;
    life_activations(&rest, &groups, &mut budget)
}

fn life_activations(inp: &PlanInput, groups: &[(u32, ManaMask)], budget: &mut u32) -> bool {
    let Some((&(price, mask), others)) = groups.split_first() else {
        return false;
    };
    let price = i64::from(price);
    let loss = price.saturating_mul(inp.loss_factor);
    // CR 119.4. A final life payment only checks its printed
    // price. Earlier payments lose the adjusted amount.
    let available = inp.life.saturating_sub(i64::from(inp.life_cost));
    let max = if inp.life_cost > 0 {
        available.max(0) / loss
    } else if available >= price {
        1 + (available - price) / loss
    } else {
        0
    } as u32;
    let competing =
        !others.is_empty() || !inp.life_sources.is_empty() || inp.ways.iter().any(|w| w.life > 0);
    for n in (1..=max).rev() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let mut next = inp.clone();
        next.life = next.life.saturating_sub(i64::from(n).saturating_mul(loss));
        next.repeated.push((Have::both(mask), n));
        if plan_other_payments(&next) || life_activations(&next, others, budget) {
            return true;
        }
        if !competing {
            break;
        }
    }
    life_activations(inp, others, budget)
}

fn plan_other_payments(inp: &PlanInput) -> bool {
    if plan_scales(inp, BRANCHING) {
        return true;
    }
    // CR 601.2g–h. Preserve at least one source until
    // payment. Only taps, never sacrifices, can use it first.
    for &id in &inp.life_sources {
        let mut keep = inp.clone();
        keep.preserve(id);
        if plan_life(&keep) {
            return true;
        }
        if keep.ways.iter().any(|w| w.life > 0 || w.risk > 0) {
            keep.ways.retain(|w| w.life == 0 && w.risk == 0);
            if plan_life(&keep) {
                return true;
            }
        }
    }
    false
}

/// D-066, D-887. A repeatable activation can owe the increase
/// more than once. Mutually exclusive tap abilities on the same
/// source can only cost as much as the most expensive option.
fn life_reserve(inp: &PlanInput) -> i64 {
    let mut sum = 0i64;
    for source in inp.ways.chunk_by(|a, b| a.id == b.id) {
        let mut tap = 0;
        for w in source {
            if w.life == 0 {
                continue;
            }
            if w.tap {
                tap = tap.max(w.life);
            } else {
                let times = w.max_uses(inp.req.total().min(inp.filter_limit));
                sum = sum.saturating_add(i64::from(w.life).saturating_mul(i64::from(times)));
            }
        }
        sum = sum.saturating_add(i64::from(tap));
    }
    sum
}

/// CR 118.3b, 119.4. Use a single capacity shared by all
/// symbols. Reserve life for the rest of this cost and for
/// the earlier activations under D-066's conservative bound.
fn plan_life(inp: &PlanInput) -> bool {
    let reserve = inp
        .ways
        .iter()
        .fold(life_reserve(inp), |sum, w| {
            sum.saturating_add(i64::from(w.risk))
        })
        .saturating_mul(inp.loss_factor);
    let available = inp
        .life
        .saturating_sub(reserve)
        .saturating_sub(i64::from(inp.life_cost));
    if available < 2 {
        return false;
    }
    let units = (available / 2) as u32;
    let direct = if inp.direct_life && !inp.spend_chosen && has_black(&inp.req) {
        BLACK_LIFE
    } else {
        0
    };
    let nested = inp.nested_life && inp.ways.iter().any(|w| has_black(&w.cost));
    if !nested || inp.loss_factor == 1 {
        let mut next = inp.clone();
        next.add_bundle(
            Have::new(direct, if nested { BLACK_LIFE } else { 0 }),
            units,
        );
        return plan_scales(&next, BRANCHING);
    }
    // A replacement can increase the loss from earlier
    // activations. Reserve each possible outer share. The
    // last payment need only meet its nominal life price.
    let max = if direct == 0 {
        0
    } else {
        inp.req.specific[ManaType::Black.index()].saturating_add(inp.req.hybrid_units())
    };
    for n in 0..=max.min(units) {
        let mut next = inp.clone();
        next.add_bundle(Have::new(direct, 0), n);
        let last = u32::from(n == 0 && inp.life_cost == 0);
        let activations = last + (i64::from(units - n - last) / inp.loss_factor) as u32;
        next.add_bundle(Have::new(0, BLACK_LIFE), activations);
        if plan_scales(&next, BRANCHING) {
            return true;
        }
    }
    false
}

fn plan_scales(inp: &PlanInput, branches: usize) -> bool {
    // CR 106.12b. A multiplier used to pay a mana ability is
    // gone when that ability produces mana. Plan either to
    // preserve the source or to produce without it. Plain taps
    // can happen first. Chosen sacrifices remain distinct under
    // the ordinary D-066 matching in either branch.
    // A filter's payment may come from a different activation
    // that sacrifices a multiplier. Plain taps can be used first.
    let needs_source = |w: &ManaWay| {
        w.grant.is_some() || w.sac.is_some() || w.grave_cards > 0 || w.cost.total() > 0
    };
    let contested = inp
        .ways
        .iter()
        .filter(|w| needs_source(w))
        .flat_map(|w| {
            w.scales
                .iter()
                .map(|&(id, _)| id)
                .chain(w.extra.iter().filter_map(|&(id, _)| id))
                .chain(w.grant)
        })
        .find(|id| {
            inp.ways.iter().any(|w| {
                (w.sac_self && w.id == *id)
                    || w.sac.as_ref().is_some_and(|(_, ids)| ids.contains(id))
            })
        });
    if let Some(id) = contested {
        if branches > 0 {
            let mut keep = inp.clone();
            keep.ways.retain(|w| !(w.sac_self && w.id == id));
            for w in &mut keep.ways {
                if let Some((_, ids)) = &mut w.sac {
                    ids.retain(|&other| other != id);
                }
            }
            if plan_scales(&keep, branches - 1) {
                return true;
            }
        }
        let mut spent = inp.clone();
        spent
            .ways
            .retain(|w| w.grant.is_none_or(|other| branches > 0 && other != id));
        for w in spent.ways.iter_mut().filter(|w| needs_source(w)) {
            w.scales.retain(|&(other, _)| branches > 0 && other != id);
            w.extra
                .retain(|&(other, _)| other.is_none_or(|other| branches > 0 && other != id));
        }
        return plan_scales(&spent, branches.saturating_sub(1));
    }
    let Some(pay) = &inp.counters else {
        return plan_mana(inp);
    };
    // Sacrifices remove an entire holder. Counter activations can
    // use the excess on a preserved holder, checked in Ctx::leaf.
    let preserve = |test: &mut PlanInput, reserved: &dyn Fn(ObjectId) -> bool| {
        test.ways.retain(|w| !(w.sac_self && reserved(w.id)));
        for w in &mut test.ways {
            if let Some((_, ids)) = &mut w.sac {
                ids.retain(|&id| !reserved(id));
            }
        }
    };
    if pay.single_holder {
        // D-1676. Try each sufficient holder once. Counters on
        // different permanents cannot combine to pay this cost.
        return pay.on.iter().any(|&(id, n)| {
            if n < pay.need {
                return false;
            }
            let mut test = inp.clone();
            test.counters
                .as_mut()
                .expect("counter reserve")
                .on
                .retain(|&(o, _)| o == id);
            preserve(&mut test, &|o| o == id);
            plan_mana(&test)
        });
    }
    let contested = inp.ways.iter().any(|w| {
        w.counters.is_some_and(|c| {
            c.object.is_some()
                && pay.kind.is_none_or(|k| k == c.kind)
                && pay.on.iter().any(|(id, _)| *id == w.id)
        })
    });
    let mut need = pay.need;
    let mut options = Vec::new();
    for &(id, n) in &pay.on {
        if inp.ways.iter().any(|w| {
            (w.sac_self && w.id == id) || w.sac.as_ref().is_some_and(|(_, ids)| ids.contains(&id))
        }) {
            options.push((id, n));
        } else {
            need = need.saturating_sub(n);
        }
    }
    if options.is_empty() || (need == 0 && !contested) {
        return need == 0 && plan_mana(inp);
    }
    let mut left = vec![0u64; options.len() + 1];
    for i in (0..options.len()).rev() {
        left[i] = left[i + 1] + options[i].1;
    }
    if left[0] < need || !plan_mana(inp) {
        return false;
    }
    // Try sets of holders to preserve, not individual counters.
    // Prune once all remaining holders together are insufficient.
    let mut picked = Vec::new();
    let mut next = 0;
    let mut amount = 0;
    let mut budget = COMBINATIONS;
    while budget != 0 {
        if amount >= need {
            budget -= 1;
            let reserved: BTreeSet<_> = picked.iter().map(|&i: &usize| options[i].0).collect();
            let mut test = inp.clone();
            // Count only the guaranteed holders in this plan. The
            // others may be sacrificed to generate the remaining mana.
            if contested && let Some(guaranteed) = &mut test.counters {
                guaranteed.on.retain(|(id, _)| {
                    reserved.contains(id) || !options.iter().any(|(candidate, _)| candidate == id)
                });
            }
            preserve(&mut test, &|id| reserved.contains(&id));
            if plan_mana(&test) {
                return true;
            }
        }
        // A larger set may cover additional activations from counters.
        if next < options.len() && (amount < need || contested) && amount + left[next] >= need {
            picked.push(next);
            amount += options[next].1;
            next += 1;
            continue;
        }
        let Some(i) = picked.pop() else {
            break;
        };
        amount -= options[i].1;
        next = i + 1;
    }
    false
}

fn plan_mana(inp: &PlanInput) -> bool {
    // CR 602.2b. Select one ability that may receive the discount.
    // Any other use of the same ability pays the usual price below.
    if !inp.ways.iter().any(ManaWay::first_discount) {
        return plan_priced(inp);
    }
    let mut trial = inp.clone();
    for w in &mut trial.ways {
        if w.first_discount() {
            w.restore_artifact_price();
            w.first_artifact = Some(0);
        }
    }
    for (i, w) in inp
        .ways
        .iter()
        .enumerate()
        .filter(|(_, w)| w.first_discount())
    {
        let regular = core::mem::replace(&mut trial.ways[i], w.clone());
        if plan_priced(&trial) {
            return true;
        }
        trial.ways[i] = regular;
    }
    // A zero-cost artifact tap can use up the discount before
    // producing the mana needed for a later full-price ability.
    plan_priced(&trial)
}

fn plan_priced(inp: &PlanInput) -> bool {
    let mut ways: Vec<&ManaWay> = inp.ways.iter().collect();
    // CR 119.4: life paid can't be more than the player has. When the life the cost and
    // every life-paying ability ask for, plus all the damage mana abilities would deal
    // to the player, is more than their life, the life-paying abilities aren't used (and
    // if the cost itself pays life, neither are the ones that deal damage).
    let paying = life_reserve(inp);
    let mut filter_life = None;
    if paying > 0 || inp.life_cost > 0 {
        let risk: u32 = ways.iter().map(|w| w.risk).sum();
        if paying
            .saturating_add(i64::from(risk))
            .saturating_mul(inp.loss_factor)
            .saturating_add(i64::from(inp.life_cost))
            > inp.life
        {
            // D-1484. A conversion only spends life when chosen.
            // Reserve the outer payment and other possible losses, then
            // share the remainder between all conversions in combos().
            ways.retain(|w| w.life == 0 || w.filter);
            let risk: u32 = ways.iter().map(|w| w.risk).sum();
            filter_life = Some(
                inp.life
                    .saturating_sub(i64::from(inp.life_cost))
                    .saturating_sub(i64::from(risk).saturating_mul(inp.loss_factor)),
            );
            if inp.life_cost > 0
                && i64::from(risk)
                    .saturating_mul(inp.loss_factor)
                    .saturating_add(i64::from(inp.life_cost))
                    > inp.life
            {
                ways.retain(|w| w.risk == 0);
            }
        }
        if i64::from(inp.life_cost) > inp.life {
            return false;
        }
    }
    let total = inp.req.total();
    // Under D-066 each filter output can fill only an outer unit.
    // Even a zero-cost activation never needs more uses than this.
    let filters = total.min(inp.filter_limit);
    // An upper bound on the mana there could be.
    let mut most = u64::from(inp.pool.total())
        + inp
            .colored_cut
            .iter()
            .chain(&inp.flexible_cut)
            .map(|&n| u64::from(n))
            .sum::<u64>()
        + u64::from(inp.restricted.total())
        + inp.floating.len() as u64
        + inp
            .bundles
            .iter()
            .chain(&inp.repeated)
            .map(|b| u64::from(b.1))
            .sum::<u64>();
    for w in &ways {
        let net = w.plan_count().saturating_sub(w.cost.total());
        most += u64::from(net) * u64::from(w.max_uses(filters));
    }
    if inp.delve_sacs.len() < inp.escape_shortfall {
        return false;
    }
    if inp.delve {
        most += (inp.delve_sacs.len() - inp.escape_shortfall) as u64;
    }
    if most < u64::from(total) {
        return false;
    }
    // A self-sacrifice that can fund delve has two different yields
    // (a unit of mana and a card). Account for both only when chosen.
    let complex: Vec<&ManaWay> = ways
        .iter()
        .copied()
        .filter(|w| w.complex() || (w.sac_self && inp.delve_sacs.contains(&w.id)))
        .collect();
    // What abilities may sacrifice (D-066): not what sacrifices itself for mana, not a
    // permanent with a mana-costing or sacrificing ability (the order in which they are
    // used could matter), and not what the cost itself may sacrifice if some of that
    // sacrifices itself for mana (Treasures: how many of those are used is chosen below).
    let mut banned: BTreeSet<ObjectId> = BTreeSet::new();
    if let Some((_, cands)) = &inp.sac
        && ways.iter().any(|w| w.sac_self && cands.contains(&w.id))
    {
        banned.extend(cands.iter().copied());
    }
    for w in &ways {
        if w.sac_self || w.complex() {
            banned.insert(w.id);
        }
    }
    // Excess activations from a large stack of counters cannot be
    // needed after supplying one unit per symbol, including Signets.
    let units = complex.iter().fold(total, |sum, w| {
        sum.saturating_add(w.cost.total().saturating_mul(w.max_uses(filters)))
    });
    let ctx = Ctx {
        filter_life,
        filters,
        units,
        inp,
        ways: &ways,
        complex: &complex,
        banned: &banned,
    };
    let mut budget = COMBINATIONS;
    let mut uses = vec![0u32; complex.len()];
    ctx.combos(0, &mut uses, &mut budget)
}

struct Ctx<'a> {
    filter_life: Option<i64>,
    filters: u32,
    units: u32,
    inp: &'a PlanInput,
    ways: &'a [&'a ManaWay],
    complex: &'a [&'a ManaWay],
    banned: &'a BTreeSet<ObjectId>,
}

impl Ctx<'_> {
    /// Try each number of uses of each mana-costing or sacrificing ability.
    fn combos(&self, i: usize, uses: &mut Vec<u32>, budget: &mut u32) -> bool {
        if i == self.complex.len() {
            if *budget == 0 {
                return false;
            }
            *budget -= 1;
            return self.leaf(uses);
        }
        let w = self.complex[i];
        // One tap / one sacrifice of a permanent.
        let taken = (w.tap || w.sac_self)
            && self.complex[..i]
                .iter()
                .zip(uses.iter())
                .any(|(x, &k)| k > 0 && x.id == w.id && (x.tap || x.sac_self));
        let mut max = if taken { 0 } else { w.max_uses(self.filters) };
        if w.filter {
            let mut remaining = self.filter_life;
            let mut conversions = self.filters;
            for (other, &n) in self.complex[..i].iter().zip(uses.iter()) {
                if other.filter {
                    conversions = conversions.saturating_sub(n);
                    // CR 107.6. All {Q} abilities on the same
                    // permanent share its tapped status.
                    if w.untap.is_some() && other.id == w.id && other.untap.is_some() {
                        max = max.saturating_sub(n);
                    }
                    if let Some(left) = &mut remaining {
                        *left = left.saturating_sub(
                            i64::from(n)
                                .saturating_mul(i64::from(other.life))
                                .saturating_mul(self.inp.loss_factor),
                        );
                    }
                }
            }
            max = max.min(conversions);
            if w.life > 0
                && let Some(left) = remaining
            {
                // CR 119.4. The last activation must be affordable
                // before any replacement increases the amount lost.
                let price = i64::from(w.life);
                let loss = price.saturating_mul(self.inp.loss_factor);
                let times = if self.inp.life_cost == 0 && left >= price {
                    1 + (left - price) / loss
                } else {
                    left.max(0) / loss
                };
                max = max.min(times as u32);
            }
        }
        if let Some(pay) = w.counters.filter(|c| !c.after_mana) {
            // Count previous uses against exactly the same supply, even
            // when the choices have different costs or yields.
            let mut left = pay.available;
            for (earlier, &n) in self.complex[..i].iter().zip(uses.iter()) {
                if let Some(other) = earlier.counters
                    && !other.after_mana
                    && other.object == pay.object
                    && other.kind == pay.kind
                {
                    left = left.saturating_sub(other.spent(n));
                }
            }
            max = if pay.variable && max > 0 {
                left.min(self.units)
            } else {
                max.min(left / pay.n).min(self.units)
            };
        }
        if w.tap_x && max > 0 {
            // Exactly one activation. k counts its tokens, not life payments.
            max = w.variable_max().expect("token tap").min(self.units);
        }
        for k in 0..=max {
            uses[i] = k;
            if self.combos(i + 1, uses, budget) {
                return true;
            }
            if *budget == 0 {
                break;
            }
        }
        uses[i] = 0;
        false
    }

    fn leaf(&self, uses: &[u32]) -> bool {
        let Some((cards, reserve, delve)) = self.inp.grave_mana else {
            return self.match_payments(uses, 0);
        };
        // D-1660. These tap abilities can each activate once. Reserve
        // mandatory exiles first. Every forage can sacrifice the same
        // set of Foods, so only the number taking that alternative matters.
        let mut fixed = 0;
        let mut optional = 0;
        for (w, &k) in self.complex.iter().zip(uses) {
            if k > 0 && w.grave_cards > 0 {
                if w.forage {
                    optional += 1;
                } else {
                    fixed += w.grave_cards;
                }
            }
        }
        if fixed == 0 && self.match_payments(uses, 0) {
            return true;
        }
        for groups in usize::from(fixed == 0)..=optional {
            let needed = reserve + fixed + 3 * groups;
            let mut inp = self.inp.clone();
            // Craft also requires a minimum number of matching materials.
            inp.escape_shortfall = inp.escape_shortfall.max(needed.saturating_sub(cards));
            // Delve's generic credits are at the start of the supply.
            let spent = delve.saturating_sub(cards.saturating_sub(needed));
            inp.floating.drain(..spent);
            if (Ctx { inp: &inp, ..*self }).match_payments(uses, groups) {
                return true;
            }
        }
        false
    }

    fn match_payments(&self, uses: &[u32], mut grave_groups: usize) -> bool {
        let inp = self.inp;
        let mut qualified = None;
        if let Some(pay) = &inp.counters {
            let mut available: u64 = pay.on.iter().map(|(_, n)| *n).sum();
            for (w, &activations) in self.complex.iter().zip(uses) {
                if let Some(c) = w.counters
                    && c.object.is_some()
                    && pay.kind.is_none_or(|k| k == c.kind)
                    && pay.on.iter().any(|(id, _)| *id == w.id)
                {
                    // CR 601.2g–h. A tap effect consumes only what
                    // earlier counter payments leave on this source.
                    let mut spent = c.spent(activations);
                    if c.after_mana && spent > 0 {
                        let mut left = c.available;
                        for (other, &n) in self.complex.iter().zip(uses) {
                            if let Some(taken) = other.counters
                                && !taken.after_mana
                                && taken.object == c.object
                                && taken.kind == c.kind
                            {
                                left = left.saturating_sub(taken.spent(n));
                            }
                        }
                        spent = spent.min(left);
                    }
                    available = available.saturating_sub(u64::from(spent));
                }
            }
            if available < pay.need {
                return false;
            }
            if let Some(cost) = &pay.sacrifices {
                let Ok(pool) = cost.after_mana(
                    pay.on[0].0,
                    pay.kind.expect("chosen counter"),
                    self.complex,
                    uses,
                ) else {
                    return false;
                };
                qualified = pool;
            }
        }
        // CR 601.2g. Discards for mana share a hand with
        // D-321, retrace and the later payment. Match
        // these first to count cards reaching the graveyard.
        let mut taps = TapNeeds::default();
        let mut exiles = Vec::new();
        let mut slots: Vec<Vec<ObjectId>> = Vec::new();
        for (w, &k) in self.complex.iter().zip(uses) {
            if let Some((n, cands)) = &w.sac {
                if w.forage && k > 0 && grave_groups > 0 {
                    grave_groups -= 1;
                    continue;
                }
                if w.discard {
                    if k > 0 && !taps.require(k, cands, &[]) {
                        return false;
                    }
                    taps.discards += k as usize;
                    continue;
                }
                let allowed: Vec<ObjectId> = cands
                    .iter()
                    .copied()
                    .filter(|c| !self.banned.contains(c))
                    .collect();
                let costs = if w.exile_creature {
                    &mut exiles
                } else {
                    &mut slots
                };
                for _ in 0..k * n {
                    costs.push(allowed.clone());
                }
            }
        }
        let mana_sacrifices = slots.len();
        // Permanents tapped or sacrificed by the chosen abilities.
        let gone: Vec<ObjectId> = self
            .complex
            .iter()
            .zip(uses)
            .filter(|(w, k)| **k > 0 && (w.tap || w.sac_self))
            .map(|(w, _)| w.id)
            .collect();
        // CR 118.3, 601.2g–h. A group tap can consume a source
        // otherwise counted for mana, convoke or the outer tap cost.
        for (w, &k) in self.complex.iter().zip(uses) {
            if k > 0
                && let Some((n, ids)) = &w.taps
                && !taps.require(k * n, ids, &gone)
            {
                return false;
            }
        }
        // D-321. The same matching reserves a set of hand cards.
        // These IDs never overlap battlefield tap or sacrifice sets.
        if let Some(lands) = &inp.retrace
            && !taps.require(1, lands, &[])
        {
            return false;
        }
        if let Some((n, ids)) = &inp.hand
            && !taps.require(*n, ids, &[])
        {
            return false;
        }
        if let Some((n, ids)) = &inp.remaining_taps
            && !taps.require(*n, ids, &gone)
        {
            return false;
        }
        // A tapped object may also be sacrificed. For an outer tap
        // cost, match against earlier sacrifices as well so the object
        // will still be on the battlefield when that cost is paid.
        let outer_tap = if !taps.sets.is_empty()
            && let Some((n, ids)) = &inp.tap
        {
            if !taps.require(*n, ids, &gone) {
                return false;
            }
            taps.sacrifices = core::mem::take(&mut slots);
            taps.exiles = core::mem::take(&mut exiles);
            None
        } else {
            inp.tap.as_ref()
        };
        slots.extend(exiles);
        // CR 601.2g–h. A tapped mana source may still be
        // sacrificed to pay the outer cost. An ability spending
        // the last counter can instead remove that source.
        let available_for_cost = |id: &ObjectId| {
            if qualified
                .as_ref()
                .is_some_and(|eligible| !eligible.contains(id))
            {
                return false;
            }
            !gone.contains(id)
                || (inp.sac.is_some()
                    && !self
                        .complex
                        .iter()
                        .zip(uses)
                        .any(|(w, k)| *k > 0 && w.sac_self && w.id == *id))
        };
        for (n, cands) in inp.sac.iter().chain(outer_tap) {
            let left: Vec<ObjectId> = cands.iter().copied().filter(available_for_cost).collect();
            for _ in 0..*n {
                slots.push(left.clone());
            }
        }
        let Some(available) = assign(&slots, mana_sacrifices.min(slots.len()), &inp.delve_sacs)
        else {
            return false;
        };
        let mut want: Vec<Want> = Vec::new();
        wants(
            &inp.req,
            Demand::Outer,
            1,
            &mut want,
            Convert::Normal,
            inp.waterbend,
        );
        for (w, &k) in self.complex.iter().zip(uses) {
            let mut mode = inp.source_costs.get(&w.id).copied().unwrap_or_default();
            if w.ability.is_some_and(|a| a.gained_any_color)
                || (inp.spend_as.creature_costs && inp.creature_ways.contains(&w.id))
            {
                mode = mode.max(Convert::AnyColor);
            }
            let mut cost = w.cost;
            let mut regular = k;
            if k > 0 && w.first_discount() {
                wants(&cost, Demand::FirstArtifact, 1, &mut want, mode, 0);
                cost.generic += w.first_artifact.unwrap_or(0);
                regular -= 1;
            }
            wants(&cost, Demand::Activation, regular, &mut want, mode, 0);
        }
        let mut have: Vec<Bundle> = Vec::new();
        // CR 601.2b,f. Model remaining reductions as capacities
        // restricted to matching symbols or generic fallback.
        // Prefix entries survive all branches below.
        for (cuts, generic) in [(&inp.colored_cut, 0), (&inp.flexible_cut, GENERIC)] {
            for (i, &n) in cuts.iter().enumerate() {
                if n > 0 {
                    have.push((Have::new((1 << i) | generic, 0), n));
                }
            }
        }
        for t in 0..6 {
            let mask = 1 << t;
            let free = inp.pool.amounts[t];
            let restricted = inp.restricted.amounts[t];
            if free > 0 {
                have.push((Have::both(mask), free));
            }
            if restricted > 0 {
                have.push((Have::new(mask, 0), restricted));
            }
        }
        have.extend(inp.floating.iter().copied().map(|unit| (unit, 1)));
        have.extend(&inp.repeated);
        let self_sacrifices = self
            .complex
            .iter()
            .zip(uses)
            .filter(|(w, k)| **k > 0 && w.sac_self && inp.delve_sacs.contains(&w.id))
            .count();
        taps.new_cards = available + self_sacrifices;
        // An ability paid solely by tapping or sacrificing can
        // also fund a Signet. Keep the D-066 bound on chaining
        // mana costs, including repeatable discounted filters.
        let mut choose = Vec::new();
        for &bundle @ (unit, _) in &inp.bundles {
            if (unit.goal | unit.activation).count_ones() > 1 {
                choose.push(bundle);
            } else {
                have.push(bundle);
            }
        }
        for (w, &k) in self.complex.iter().zip(uses) {
            if k > 0 && w.variable_max().is_some() {
                // One production event regardless of the number of
                // counters, including a single set of mana triggers.
                let way = w.with_x(k);
                way.planned_output(|i, mask| way.unit(i, mask), &mut have, &mut choose);
                continue;
            }
            for _ in 0..k {
                let unit = |i, mask| {
                    if w.taps.is_some()
                        || w.counters.is_some()
                        || ((w.limited || w.sac.is_some() || w.grave_cards > 0)
                            && w.cost.total() == 0)
                    {
                        w.unit(i, mask)
                    } else {
                        Have::new(mask, 0)
                    }
                };
                w.planned_output(unit, &mut have, &mut choose);
            }
        }
        // The cost's own sacrifice: permanents that sacrifice themselves for mana and could
        // be chosen for it are limited, so that enough remain.
        let mut limit_max = usize::MAX;
        let mut cost_cands: Vec<ObjectId> = Vec::new();
        // (A cost that both taps and sacrifices chosen permanents is refused by card-db.)
        let tapping = outer_tap.is_some();
        if let Some((n, cands)) = outer_tap.or(inp.sac.as_ref()) {
            cost_cands = cands.iter().copied().filter(available_for_cost).collect();
            if cost_cands.len() < *n as usize {
                return false;
            }
            limit_max = cost_cands.len() - *n as usize;
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut limited: Vec<Group> = Vec::new();
        let mut kinds: Vec<Kind> = Vec::new();
        let mut i = 0;
        while i < self.ways.len() {
            let id = self.ways[i].id;
            let run = self.ways[i..].iter().take_while(|w| w.id == id).count();
            let simple: Vec<&ManaWay> = self.ways[i..i + run]
                .iter()
                .copied()
                .filter(|w| !(w.complex() || (w.sac_self && inp.delve_sacs.contains(&w.id))))
                .collect();
            i += run;
            if simple.is_empty() || gone.contains(&id) {
                continue;
            }
            let g = Group { ways: simple };
            // A permanent the cost may tap is used up by any way of making mana with it;
            // one the cost may sacrifice only by sacrificing it for mana.
            let outer = cost_cands.contains(&id) && (tapping || g.ways.iter().any(|w| w.sac_self));
            let mut uses: Vec<_> = taps.sets.iter().map(|(_, ids)| ids.contains(&id)).collect();
            if taps.discards > 0 {
                // D-523. A hand card with a discard replacement
                // cannot substitute for the same yield plus delve.
                uses.push(uses.first() == Some(&true) && inp.delve_sacs.contains(&id));
            }
            if !outer && !uses.contains(&true) {
                groups.push(g);
                continue;
            }
            let makes: Vec<_> = g
                .ways
                .iter()
                .map(|w| (w.plan_yield(), w.own_units(), w.usage, w.factor()))
                .collect();
            let gi = limited.len();
            limited.push(g);
            match kinds
                .iter_mut()
                .find(|k| k.makes == makes && k.outer == outer && k.taps == uses)
            {
                Some(k) => k.members.push(gi),
                None => kinds.push(Kind {
                    makes,
                    outer,
                    taps: uses,
                    members: vec![gi],
                }),
            }
        }
        let mut take = Vec::new();
        self.limited(
            &kinds, &limited, &groups, &taps, &mut take, limit_max, &want, &have, &choose,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn limited(
        &self,
        kinds: &[Kind],
        limited: &[Group],
        groups: &[Group],
        taps: &TapNeeds,
        take: &mut Vec<usize>,
        left: usize,
        want: &[Want],
        have: &[Bundle],
        choose: &[Bundle],
    ) -> bool {
        // Even an incomplete selection must leave enough candidates.
        // Prune here before expanding further combinations of sources.
        let available = if taps.sets.is_empty() {
            0
        } else {
            let used = kinds
                .iter()
                .zip(take.iter())
                .flat_map(|(kind, &n)| kind.members.iter().take(n))
                .map(|&i| limited[i].ways[0].id)
                .collect();
            let Some(available) = taps.available(&used, &self.inp.delve_sacs) else {
                return false;
            };
            available
        };
        if take.len() == kinds.len() {
            let mut all: Vec<&Group> = groups.iter().collect();
            for (kind, &n) in kinds.iter().zip(take.iter()) {
                all.extend(kind.members.iter().take(n).map(|&gi| &limited[gi]));
            }
            let mut have = have.to_vec();
            let Some(left) = (available + taps.new_cards).checked_sub(self.inp.escape_shortfall)
            else {
                return false;
            };
            if self.inp.delve {
                have.push((Have::new(GENERIC, 0), left as u32));
            }
            let mut branching: Vec<&Group> = Vec::new();
            for g in all {
                match g.merged() {
                    Some(h) => have.push((h, 1)),
                    None => branching.push(g),
                }
            }
            if have.iter().map(|b| u64::from(b.1)).sum::<u64>()
                + branching
                    .iter()
                    .map(|g| u64::from(g.max_units()))
                    .sum::<u64>()
                + choose.iter().map(|c| u64::from(c.1)).sum::<u64>()
                < want.iter().map(|w| u64::from(w.2)).sum::<u64>()
            {
                return false;
            }
            return chosen_types(choose, &mut have, BRANCHING, &mut |have, branches| {
                let cuts = self
                    .inp
                    .colored_cut
                    .iter()
                    .chain(&self.inp.flexible_cut)
                    .filter(|&&n| n > 0)
                    .count();
                alternatives(&branching, have, branches, want, self.inp.spend_as, cuts)
            });
        }
        let kind = &kinds[take.len()];
        let max = kind
            .members
            .len()
            .min(if kind.outer { left } else { usize::MAX });
        for n in (0..=max).rev() {
            take.push(n);
            let rest = if kind.outer { left - n } else { left };
            let ok = self.limited(kinds, limited, groups, taps, take, rest, want, have, choose);
            take.pop();
            if ok {
                return true;
            }
        }
        false
    }
}

/// Each slot gets its own permanent. Count the ones sacrificed for
/// mana that also supply a card to delve (CR 601.2g–h).
fn assign(slots: &[Vec<ObjectId>], mana_slots: usize, delve: &BTreeSet<ObjectId>) -> Option<usize> {
    let mut owner: Vec<(ObjectId, usize)> = Vec::new();
    fn augment(
        u: usize,
        slots: &[Vec<ObjectId>],
        owner: &mut Vec<(ObjectId, usize)>,
        seen: &mut BTreeSet<ObjectId>,
    ) -> bool {
        for &c in &slots[u] {
            if !seen.insert(c) {
                continue;
            }
            match owner.iter().position(|(o, _)| *o == c) {
                None => {
                    owner.push((c, u));
                    return true;
                }
                Some(at) => {
                    let v = owner[at].1;
                    if augment(v, slots, owner, seen) {
                        let at = owner
                            .iter()
                            .position(|(o, s)| *o == c && *s == v)
                            .expect("owned");
                        owner[at].1 = u;
                        return true;
                    }
                }
            }
        }
        false
    }
    // First match as many mana sacrifices to eligible cards as
    // possible. Augmenting to fill the other slots keeps all these
    // cards in the matching, but a later cost may need one itself.
    if !delve.is_empty() && mana_slots != 0 {
        let eligible: Vec<Vec<_>> = slots[..mana_slots]
            .iter()
            .map(|c| c.iter().copied().filter(|id| delve.contains(id)).collect())
            .collect();
        for u in 0..mana_slots {
            augment(u, &eligible, &mut owner, &mut BTreeSet::new());
        }
    }
    for u in 0..slots.len() {
        if !delve.is_empty() && owner.iter().any(|&(_, slot)| slot == u) {
            continue;
        }
        if !augment(u, slots, &mut owner, &mut BTreeSet::new()) {
            return None;
        }
    }
    Some(
        owner
            .iter()
            .filter(|(id, slot)| *slot < mana_slots && delve.contains(id))
            .count(),
    )
}

/// Mana of one chosen type from mana-costing abilities: try each type (within `branches`).
fn chosen_types(
    choose: &[Bundle],
    have: &mut Vec<Bundle>,
    branches: usize,
    then: &mut dyn FnMut(&mut Vec<Bundle>, usize) -> bool,
) -> bool {
    let Some(((unit, count), rest)) = choose.split_first() else {
        return then(have, branches);
    };
    if branches == 0 {
        // D-049. One independent unit remains available from
        // each unresolved choice beyond the branching budget.
        let n = have.len();
        have.extend(choose.iter().map(|&(unit, _)| (unit, 1)));
        let ok = then(have, 0);
        have.truncate(n);
        return ok;
    }
    for t in types_in(unit.goal | unit.activation) {
        let m = 1 << t.index();
        have.push((
            Have {
                goal: unit.goal & m,
                activation: unit.activation & m,
                ..*unit
            },
            *count,
        ));
        let ok = chosen_types(rest, have, branches - 1, then);
        have.pop();
        if ok {
            return true;
        }
    }
    false
}

/// Choose one way for each tap with multiple alternatives.
/// Each repeated unit requires its own type choice.
fn alternatives(
    groups: &[&Group],
    have: &mut Vec<Bundle>,
    branches: usize,
    want: &[Want],
    spend_as: Conversions,
    cuts: usize,
) -> bool {
    let Some((g, rest)) = groups.split_first() else {
        return matching(want, have, spend_as, cuts);
    };
    g.ways.iter().any(|w| {
        let n = have.len();
        let mut choose = Vec::new();
        w.planned_output(|i, m| w.unit(i, m), have, &mut choose);
        let ok = chosen_types(&choose, have, branches, &mut |have, left| {
            alternatives(rest, have, left, want, spend_as, cuts)
        });
        have.truncate(n);
        ok
    })
}

// ---------------------------------------------------------------------- goals

/// What a payment is for: enough to rebuild the planner's input from any game state.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PayGoal {
    pub req: ManaRequirement,
    /// D-416. This specific requirement is a restriction
    /// on generic mana, not a printed colored symbol.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub spend_chosen: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub any_type: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hand: Option<Box<HandCost>>,
    pub(crate) payee: Option<Payee>,
    /// CR 106.6. Read before substituting X in the requirement.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) contains_x: bool,
    /// CR 202.3e. A tentative X during a payment preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) priced_x: Option<u32>,
    /// CR 717.2. Restricted mana looks at this particular activation.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) class_level_up: bool,
    /// D-1342. Carry the activation kind through nested mana payments.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) equip: bool,
    /// The permanent tapped for the cost (`{T}`): not tapped for mana.
    pub tap: Option<ObjectId>,
    /// CR 701.3. May tap, but cannot leave while paying for detachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) attached_host: Option<ObjectId>,
    /// The permanent reserved for "sacrifice this" or "exile this".
    pub sacrifice: Option<ObjectId>,
    /// The set to sacrifice, return or exile for the cost, relative to `sac_source`.
    pub sac: Option<CostChoice>,
    /// CR 201.2b. Reserve a group with pairwise disjoint names.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub distinct_sacrifice_names: bool,
    /// D-773. An exile or return uses the same assignment
    /// problem without imposing a sacrifice restriction.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub non_sacrifice_choice: bool,
    pub sac_source: ObjectId,
    /// D-519, D-533. One separate sacrifice for a graveyard permission or an activation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additional_sacrifice: Option<Box<card_model::CostChoice>>,
    /// Tapped permanents to preserve for the final payment.
    /// D-534 untaps them. D-1005 returns a tapped creature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untap: Option<card_model::UntapCost>,
    /// CR 701.68b. Preserve an eligible counter recipient.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub blight: bool,
    /// D-1558. Preserve a matching permanent or hand card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behold_exile: Option<card_model::CreatureType>,
    /// Life the cost asks for.
    pub life: u32,
    /// D-252. Energy reserved for the outer cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<core::num::NonZeroU32>,
    /// "Tap N untapped [permanents] you control" in the cost, relative to `sac_source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tap_cost: Option<CostChoice>,
    /// What may be tapped to pay the spell's mana (convoke, improvise).
    #[serde(default, skip_serializing_if = "TapPays::is_none")]
    pub tap_pays: TapPays,
    /// CR 702.66a. A graveyard card can pay generic mana for this spell.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub delve: bool,
    /// CR 118.10, 702.138a. Do not spend escape cards on generic mana.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escape: Option<core::num::NonZeroU32>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub forage: bool,
    /// CR 702.167. The one material price may span two zones.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub craft: bool,
    /// CR 601.2g–h. Leave sufficient counters on eligible objects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_any: Option<Box<card_model::CounterCost>>,
    /// D-1676. Keep at least one permanent able to pay in full.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub single_holder: bool,
    /// CR 702.153b. Each granted price reserves one more creature.
    #[serde(default)]
    pub(super) casualties: usize,
    /// CR 601.2g–h. Keep one matching permanent available to choose.
    #[serde(default)]
    pub(super) choose_permanent: Option<card_model::CreatureType>,
    /// CR 701.59. Mana value to keep for the linked additional cost.
    #[serde(default)]
    pub(super) evidence: Option<u32>,
    /// CR 700.6. Reserve this value in historic cards alone.
    #[serde(default)]
    pub(super) historic_minimum: Option<u32>,
}

crate::hash::serialize_with_extensions!(PayGoal {
    fields: [
        req, spend_chosen => *spend_chosen, any_type => *any_type,
        hand => hand.is_some(), payee, contains_x => *contains_x, priced_x => priced_x.is_some(),
        class_level_up => *class_level_up, equip => *equip, tap, attached_host => attached_host.is_some(),
        sacrifice, sac, distinct_sacrifice_names => *distinct_sacrifice_names,
        non_sacrifice_choice => *non_sacrifice_choice, sac_source,
        additional_sacrifice => additional_sacrifice.is_some(), untap => untap.is_some(),
        blight => *blight, behold_exile => behold_exile.is_some(), life, energy => energy.is_some(),
        tap_cost => tap_cost.is_some(), tap_pays => !tap_pays.is_none(),
        delve => *delve, escape => escape.is_some(), forage => *forage, craft => *craft,
        remove_any => remove_any.is_some(), single_holder => *single_holder,
    ],
    added: [casualties => *casualties != 0,choose_permanent=>choose_permanent.is_some(),evidence=>evidence.is_some(),historic_minimum=>historic_minimum.is_some()],
});

/// D-321. Fixed and eligible hand cards for the outer payment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HandCost {
    /// CR 701.20a. This one choice is already public.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal: Option<ObjectId>,
    pub reserve_source: bool,
    pub exclude_source: bool,
    pub chosen: Option<CostChoice>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub retrace: bool,
    /// Reserve an additional unrestricted card for jump-start
    /// or a two-part discard. Keep the old wire name.
    #[serde(
        default,
        rename = "jump_start",
        skip_serializing_if = "core::ops::Not::not"
    )]
    pub extra_discard: bool,
}

/// CR 702.51, 702.126: the permanents a spell's mana may be paid with by tapping them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapPays {
    /// Convoke: untapped creatures (each for `{1}` or a mana of its color).
    pub creatures: bool,
    /// Improvise: untapped artifacts (each for `{1}`).
    pub artifacts: bool,
    /// Waterbend: an untapped artifact or creature pays one generic.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub waterbend: bool,
    /// CR 701.67b. Missing in older saves with standalone payments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waterbend_limit: Option<core::num::NonZeroU32>,
}

/// CR 601.2a, 611.2c. Apply each instruction to the
/// proposed spell, using an isolated state during preview.
pub(super) fn grant_next_spell_abilities(st: &mut GameState, player: PlayerId, spell: ObjectId) {
    use crate::state::NextSpellGrant;
    use card_model::ContinuousEffect;
    for grant in st.player(player).next_spell_grants.clone() {
        let (source, card, effect) = match grant {
            NextSpellGrant::Payment(g) => (
                g.source,
                g.card,
                ContinuousEffect::AddKeywords(vec![g.keyword]),
            ),
            NextSpellGrant::Cascade {
                source,
                card,
                trigger,
            } => (
                source,
                card,
                ContinuousEffect::GrantAbilities(vec![trigger]),
            ),
        };
        execute(
            st,
            GameAction::AddContinuous {
                source,
                controller: player,
                affected: vec![spell],
                effects: vec![effect],
                until_end_of_turn: true,
                card,
            },
        );
    }
}

impl TapPays {
    fn is_none(&self) -> bool {
        !self.creatures && !self.artifacts && !self.waterbend
    }
}

/// CR 702.51a, 702.126a: one unit for each untapped creature (convoke) or artifact
/// (improvise) `p` controls — not a mana ability, so a creature needn't have been under
/// their control since the turn began (CR 302.6) — next to that permanent's mana ways.
fn add_pays(st: &GameState, p: PlayerId, goal: &PayGoal, ways: &mut Vec<ManaWay>) {
    let mut allowed = payment_sources(st, p, goal);
    // CR 701.67. Waterbend is independent of keyword grants.
    // A permanent may qualify by more than one method.
    if goal.tap_pays.waterbend {
        allowed.push((
            None,
            TapPays {
                waterbend: true,
                ..Default::default()
            },
        ));
    }
    for (grant, pay) in allowed {
        for &id in &st.zones.battlefield {
            if Some(id) == goal.tap || st.object(id).tapped || controller_of(st, id) != p {
                continue;
            }
            let c = chars(st, id);
            let creature = pay.creatures && c.is(CardType::Creature);
            let artifact = pay.artifacts && c.is(CardType::Artifact);
            let waterbend = pay.waterbend && (c.is(CardType::Creature) || c.is(CardType::Artifact));
            if !creature && !artifact && !waterbend {
                continue;
            }
            let mut mask = GENERIC;
            if creature {
                for col in &c.colors {
                    mask |= 1 << ManaType::from_color(*col).index();
                }
            }
            let way = ManaWay {
                id,
                first_artifact: None,
                scales: Vec::new(),
                reducers: Vec::new(),
                ability: None,
                tap: true,
                untap: None,
                sac_self: false,
                exile_hand: false,
                cost: ManaRequirement::default(),
                double_pool: false,
                recipient_chooses: false,
                filter: false,
                limited: false,
                counters: None,
                life: 0,
                risk: 0,
                sac: None,
                discard: false,
                exile_creature: false,
                taps: None,
                tap_x: false,
                forage: false,
                grave_cards: 0,
                yields: Yield::One { mask, count: 1 },
                // It pays the spell, never a mana ability's cost.
                usage: if waterbend {
                    ManaUse::Waterbend
                } else {
                    ManaUse::GoalOnly
                },
                dependent: grant.is_some(),
                simple: true,
                pays: true,
                grant,
                carries: false,
                extra: Vec::new(),
                same: 0,
            };
            match ways.iter().rposition(|w| w.id == id) {
                Some(i) => ways.insert(i + 1, way),
                None => ways.push(way),
            }
        }
    }
}

/// CR 601.2a, 613.1f. The proposed spell and the actual
/// spell must see the same grants. Move a private preview to
/// the stack to evaluate the chosen face, caster and origin.
fn payment_sources(
    st: &GameState,
    p: PlayerId,
    goal: &PayGoal,
) -> Vec<(Option<ObjectId>, TapPays)> {
    use card_model::Keyword::{Convoke, Improvise};
    let (card, face) = match goal.payee {
        Some(Payee::Spell(id)) => (id, st.object(id).face),
        Some(Payee::SpellFace(id, f)) => (id, f),
        _ => return Vec::new(),
    };
    let mut grants = Vec::new();
    for &source in &st.zones.battlefield {
        for (_, a) in abilities(st, source) {
            if let Some((sel, k)) = a.tap_payment_grant() {
                grants.push((source, sel, k));
            }
        }
    }
    let pending = &st.player(p).next_spell_grants;
    let isolated = grants.is_empty() && pending.iter().all(|g| g.payment().is_none());
    if isolated && goal.tap_pays.is_none() {
        return Vec::new();
    }
    let mut preview;
    let (st, spell) = if st.object(card).zone != Zone::Stack {
        if isolated {
            return vec![(
                None,
                TapPays {
                    creatures: goal.tap_pays.creatures,
                    artifacts: goal.tap_pays.artifacts,
                    ..Default::default()
                },
            )];
        }
        preview = st.clone();
        let spell =
            crate::actions::move_object_face(&mut preview, card, Zone::Stack, Some(p), face);
        grant_next_spell_abilities(&mut preview, p, spell);
        (&preview, spell)
    } else {
        (st, card)
    };
    let c = chars(st, spell);
    let mut out = Vec::new();
    // Verify each keyword on the layered spell first. Its copiable values distinguish an inherent payment from a continuous grant.
    let base = crate::copy::base(st, spell, st.object(spell).face, c.controller);
    // A resolved next-spell grant survives sacrifice of its
    // source. Standing grants still depend on their sources.
    let independent =
        |k| c.has(k) && (base.has(k) || pending.iter().any(|g| g.payment() == Some(k)));
    let native = TapPays {
        creatures: independent(Convoke),
        artifacts: independent(Improvise),
        ..Default::default()
    };
    if !native.is_none() {
        out.push((None, native));
    }
    for (source, sel, k) in grants {
        if !c.has(k)
            || !crate::layers::matches(
                st,
                sel,
                &c,
                st.object(spell),
                source,
                controller_of(st, source),
            )
        {
            continue;
        }
        let grant = TapPays {
            creatures: k == Convoke && !native.creatures,
            artifacts: k == Improvise && !native.artifacts,
            ..Default::default()
        };
        if !grant.is_none() && !out.contains(&(Some(source), grant)) {
            out.push((Some(source), grant));
        }
    }
    out
}

/// CR 111.6, 601.2g, 614. A token or another player's card cannot
/// supply a card for delve. Do not rely on a replaceable sacrifice:
/// once its destination is known the next payment uses the real zone.
fn delve_after_sacrifice(st: &GameState, p: PlayerId, id: ObjectId) -> bool {
    let o = st.object(id);
    o.owner == p
        && !o.is_token
        && !o.spell_copy
        && crate::replacement::applicable(
            st,
            &crate::replacement::Pending {
                event: Proposed::moving(
                    id,
                    Zone::Graveyard,
                    if o.zone == Zone::Hand {
                        MoveCause::Discard
                    } else {
                        MoveCause::Sacrifice
                    },
                ),
                applied: Vec::new(),
            },
        )
        .is_empty()
}

/// CR 702.81a. The card in hand is judged by its current
/// characteristics, including only its front face (CR 712.8a).
pub(super) fn retrace_lands(st: &GameState, p: PlayerId) -> Vec<ObjectId> {
    st.zones.hands[p.index()]
        .iter()
        .copied()
        .filter(|&id| crate::layers::chars(st, id).is(CardType::Land))
        .collect()
}

/// CR 118.3c. A mandatory price never forces activation of a mana
/// ability. This choice is local to a feasibility query. Actual payment
/// and all suspended mana goals always allow activations as usual.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ManaActivations {
    Allow,
    Skip,
}

impl ManaActivations {
    pub(super) fn input(self, st: &GameState, p: PlayerId, goal: &PayGoal) -> PlanInput {
        payment_snapshot(st, p, goal, None, self)
    }

    pub(super) fn feasible(self, st: &GameState, p: PlayerId, goal: &PayGoal) -> bool {
        plan(&self.input(st, p, goal))
    }
}

/// The planner's input for `goal`, as the game is now.
pub(crate) fn plan_input(st: &GameState, p: PlayerId, goal: &PayGoal) -> PlanInput {
    ManaActivations::Allow.input(st, p, goal)
}

/// CR 601.2g–h. D-066 initial offers additionally consider
/// simple tap mana abilities. A consuming mana ability cannot
/// fund this payment by untapping its own departed source.
pub(super) fn untap_candidates(
    st: &GameState,
    p: PlayerId,
    cost: card_model::UntapCost,
    source: ObjectId,
    tap: Option<ObjectId>,
    ways: &[ManaWay],
) -> Vec<ObjectId> {
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| {
            let eligible = match cost {
                card_model::UntapCost::Symbol => id == source,
                card_model::UntapCost::Creatures(_) => {
                    let c = chars(st, id);
                    c.controller == p && c.is(CardType::Creature)
                }
            };
            eligible
                && (st.object(id).tapped
                    || tap == Some(id)
                    || ways
                        .iter()
                        .any(|w| w.id == id && w.tap && w.simple && !w.pays && !w.sac_self))
        })
        .collect()
}

fn graveyard_supply(st: &GameState, p: PlayerId, goal: &PayGoal) -> usize {
    let cards = super::cast::graveyard_cost_cards(st, p, goal.payee);
    if !goal.craft {
        return cards.len();
    }
    let ch = goal.sac.as_ref().expect("materials");
    cards
        .into_iter()
        .filter(|&id| {
            ch.what
                .iter()
                .any(|s| crate::targeting::card_matches(st, id, s))
        })
        .count()
}

fn supplies_after_sacrifice(st: &GameState, p: PlayerId, id: ObjectId, goal: &PayGoal) -> bool {
    if !delve_after_sacrifice(st, p, id) {
        return false;
    }
    if !goal.craft {
        return true;
    }
    // CR 712.8a. A sacrificed card in the graveyard uses its
    // front face regardless of what the permanent was copying.
    let card = st.object(id).card;
    let c = crate::layers::Characteristics::printed(card, st.catalog.get(card), p);
    goal.sac.as_ref().expect("materials").what.iter().any(|s| {
        if s.mana_test == Some(card_model::ManaTest::HasActivatedAbility) {
            !c.is(CardType::Land) && crate::layers::has_activated_ability(st, &c)
        } else {
            s.types.iter().any(|t| c.is(*t)) || s.subtypes.iter().any(|t| c.has_subtype(t))
        }
    })
}

fn payment_snapshot(
    st: &GameState,
    p: PlayerId,
    goal: &PayGoal,
    simulation: Option<(&GameState, usize)>,
    activations: ManaActivations,
) -> PlanInput {
    // Convoke and similar payments are added independently below.
    let mut ways = match activations {
        ManaActivations::Allow => mana_ways(st, p, goal.tap, goal.spend_on()),
        ManaActivations::Skip => Vec::new(),
    };
    // CR 601.2a, 601.2g-h. The spell itself cannot fund its
    // proposal. Leave a discard/exile choice for the actual payment.
    let hand = goal.hand.as_deref().and_then(|cost| {
        if cost.reserve_source {
            ways.retain(|w| !w.exile_hand || w.id != goal.sac_source);
        }
        let ch = cost.chosen.as_ref()?;
        let ids = st.zones.hands[p.index()]
            .iter()
            .copied()
            .filter(|&id| !cost.exclude_source || id != goal.sac_source)
            .filter(|&id| cost.reveal.is_none_or(|card| card == id))
            .filter(|&id| {
                ch.what.iter().any(|s| {
                    (!s.other || id != goal.sac_source) && crate::targeting::card_matches(st, id, s)
                })
            })
            .collect();
        Some((ch.count, ids))
    });
    if let Some(reserve) = goal.energy {
        ways.retain_mut(|w| {
            if let Some(pay) = &mut w.counters
                && pay.object.is_none()
            {
                pay.available = pay.available.saturating_sub(reserve.get());
                return pay.available >= pay.n;
            }
            true
        });
    }
    add_pays(st, p, goal, &mut ways);
    // "Sacrifice this" in the cost being paid: it can't be sacrificed for mana as well,
    // nor be sacrificed by a mana ability; neither can the permanent the cost taps, nor
    // the source of what is being paid for (D-066, conservative: its last known
    // information would decide what restricted mana may pay for it).
    ways.retain(|w| {
        !(w.sac_self
            && (Some(w.id) == goal.sacrifice
                || Some(w.id) == goal.tap
                || Some(w.id) == goal.attached_host))
    });
    for w in &mut ways {
        if let Some((_, cands)) = &mut w.sac {
            cands.retain(|c| {
                Some(*c) != goal.sacrifice
                    && Some(*c) != goal.tap
                    && Some(*c) != goal.attached_host
                    && *c != goal.sac_source
            });
        }
    }
    let mut delve_sacs = BTreeSet::new();
    let mut floating = Vec::new();
    let mut escape_shortfall = 0;
    let mut grave_mana = None;
    let uses_graveyard = ways.iter().any(|w| w.grave_cards > 0);
    let mut threshold_missing = false;
    if goal.delve || goal.escape.is_some() || uses_graveyard || goal.graveyard_minimum().is_some() {
        let count =
            graveyard_supply(st, p, goal).min(simulation.map_or(usize::MAX, |(_, limit)| limit));
        let mut reserve = goal.escape.map_or(0, |n| n.get() as usize);
        if let Some(n) = goal.graveyard_minimum() {
            let mut cards = super::cast::graveyard_cost_cards(st, p, goal.payee);
            // A simulation moves sacrifices directly. A replacement
            // may deny the caster those cards and their mana value.
            // Keep the preactivation evidence in that case.
            if let Some((prior, _)) = simulation
                && cards.len() > count
            {
                cards.retain(|id| prior.still_there(*id));
            }
            if goal.historic_minimum.is_some() {
                cards.retain(|&id| chars(st, id).is_historic());
            }
            match super::cast::mana_value_reserve(st, &cards, n) {
                Some(needed) => reserve += needed,
                None => threshold_missing = true,
            }
        }
        escape_shortfall = reserve.saturating_sub(count);
        let generic = if goal.delve {
            goal.req.generic as usize
        } else {
            0
        };
        let n = count.saturating_sub(reserve).min(generic);
        // Generic, and only for this spell. No actual mana is produced.
        floating.resize(n, Have::new(GENERIC, 0));
        if uses_graveyard || goal.forage && goal.delve {
            let all = if goal.craft {
                super::cast::graveyard_cost_cards(st, p, goal.payee).len()
            } else {
                count
            };
            grave_mana = Some((all, reserve, n));
        }
        if escape_shortfall > 0 || n < generic || uses_graveyard {
            for w in &ways {
                if w.sac_self {
                    delve_sacs.insert(w.id);
                }
                if !w.exile_creature
                    && let Some((_, cands)) = &w.sac
                {
                    delve_sacs.extend(cands.iter().copied());
                }
            }
            delve_sacs.retain(|&id| supplies_after_sacrifice(st, p, id, goal));
        }
    }
    let direct_life = !goal.spend_chosen
        && has_black(&goal.req)
        && (!super::cast::is_cast_or_activation(goal.payee)
            || crate::players::allows_action_life(st, p, false));
    let nested_life =
        ways.iter().any(|w| has_black(&w.cost)) && crate::players::allows_action_life(st, p, true);
    let life_sources = if (direct_life || nested_life)
        && crate::players::can_pay_life(st, p, goal.life.saturating_add(2))
    {
        crate::players::life_for_black(st, p)
    } else {
        Vec::new()
    };
    let loss_factor =
        if (!life_sources.is_empty() || goal.life > 0 || ways.iter().any(|w| w.life > 0))
            && ways
                .iter()
                .any(|w| w.life > 0 || w.risk > 0 || has_black(&w.cost))
        {
            loss_factor(st, p)
        } else {
            1
        };
    let spend_as = Conversions {
        goal: if goal.any_type {
            Convert::AnyType
        } else {
            Convert::Normal
        },
        ..Default::default()
    };
    let outer = eligible(&goal.req) && !goal.any_type;
    let nested = ways.iter().any(|w| eligible(&w.cost));
    let permissions = if outer || nested {
        permissions(st, p, goal.payee)
            .into_iter()
            .filter_map(|(id, mut allowed)| {
                if !outer {
                    allowed.goal = Convert::Normal;
                }
                if !nested {
                    allowed.activation = Convert::Normal;
                    allowed.creature_costs = false;
                }
                (allowed != Conversions::default()).then_some((id, allowed))
            })
            .collect()
    } else {
        Vec::new()
    };
    let creature_ways = if permissions.iter().any(|(_, c)| c.creature_costs) {
        ways.iter()
            .filter(|w| eligible(&w.cost) && creature_way(st, p, w.id))
            .map(|w| w.id)
            .collect()
    } else {
        BTreeSet::new()
    };
    let mut input = PlanInput {
        threshold_missing,
        req: goal.req,
        waterbend: if goal.tap_pays.waterbend {
            goal.tap_pays
                .waterbend_limit
                .map_or(goal.req.generic, core::num::NonZeroU32::get)
        } else {
            0
        },
        spend_as,
        source_costs: if nested {
            crate::players::spend_as(st, p)
                .filter_map(|(id, rule)| match rule {
                    card_model::PlayerRule::SourceActivationMana(method) => {
                        Some((id, Convert::source_activation(*method)))
                    }
                    _ => None,
                })
                .collect()
        } else {
            BTreeMap::new()
        },
        creature_ways,
        colored_cut: [0; 5],
        flexible_cut: [0; 5],
        keep_tapped: goal.untap.is_some(),
        keep: if let Some(kind) = goal.choose_permanent {
            Some((1, super::cast::typed_permanents(st, p, kind).collect()))
        } else if let Some(kind) = goal.behold_exile {
            Some((
                1,
                super::cast::behold_candidates(st, p, goal.sac_source, kind),
            ))
        } else if goal.blight {
            Some((
                1,
                crate::layers::creatures_for_counters(st, p, CounterKind::MinusOne),
            ))
        } else {
            goal.untap.map(|cost| {
                let taps: &[ManaWay] = if goal.req.total() > 0 { &ways } else { &[] };
                (
                    cost.count(),
                    untap_candidates(st, p, cost, goal.sac_source, goal.tap, taps),
                )
            })
        },
        sacrifice_names: None,
        keep_for_exile: goal.behold_exile.is_some(),
        casualties: (goal.casualties != 0).then(|| {
            (
                goal.casualties,
                super::cast::casualty_candidates(st, p, goal.sac_source, goal.sacrifice),
            )
        }),
        additional_sacrifice: goal.additional_sacrifice.as_ref().map(|choice| {
            super::cast::sacrifice_candidates(
                st,
                p,
                choice,
                goal.sac_source,
                goal.sacrifice,
                super::cast::is_cast_or_activation(goal.payee),
            )
        }),
        permissions,
        life_sources,
        direct_life,
        nested_life,
        loss_factor,
        spend_chosen: goal.spend_chosen,
        filter_limit: u32::MAX,
        pool: st.player(p).mana_pool,
        other_types: ManaPool::default(),
        restricted: ManaPool::default(),
        floating,
        bundles: Vec::new(),
        repeated: Vec::new(),
        delve_sacs,
        escape_shortfall,
        forage: goal.forage,
        grave_mana,
        craft: goal.craft,
        delve: goal.delve,
        ways,
        life: i64::from(st.player(p).life),
        life_cost: goal.life,
        sac: goal.sac.as_ref().map(|ch| {
            (
                ch.count,
                if goal.non_sacrifice_choice {
                    super::cast::permanent_candidates(st, p, ch, goal.sac_source, goal.sacrifice)
                } else {
                    sacrifice_candidates(
                        st,
                        p,
                        ch,
                        goal.sac_source,
                        goal.sacrifice,
                        super::cast::is_cast_or_activation(goal.payee),
                    )
                },
            )
        }),
        remaining_taps: None,
        hand,
        retrace: goal
            .hand
            .as_deref()
            .filter(|c| c.retrace || c.extra_discard)
            .map(|c| {
                if c.extra_discard {
                    st.zones.hands[p.index()]
                        .iter()
                        .copied()
                        .filter(|&id| !c.exclude_source || id != goal.sac_source)
                        .collect()
                } else {
                    retrace_lands(st, p)
                }
            }),
        counters: goal.remove_any.as_ref().map(|pay| {
            let choices = super::cast::counter_choices(st, p, goal.sac_source, pay);
            CounterReserve {
                single_holder: goal.single_holder,
                kind: pay.kind,
                need: u64::from(pay.count),
                on: super::cast::counter_totals(st, &choices),
                sacrifices: if pay.count == 1 {
                    CounterSacrifices::from_goal(st, p, goal, choices)
                } else {
                    None
                },
            }
        }),
        tap: goal.tap_cost.as_ref().map(|ch| {
            (
                ch.count,
                tap_candidates(st, p, ch, goal.sac_source, goal.tap),
            )
        }),
    };
    if goal.distinct_sacrifice_names
        && let Some((_, pool)) = &input.sac
    {
        input.sacrifice_names = Some(SacrificeNames::new(st, pool));
    }
    for carried in &st.player(p).restricted_mana {
        let r = restriction(st, carried);
        let use_for = ManaUse::restricted(st, p, r, carried.chosen.as_slice(), goal.spend_on());
        if use_for != Some(ManaUse::Both) {
            input.other_types.add(carried.mana, carried.amount);
        }
        if let Some(usage) = use_for {
            usage.add(&mut input, carried.mana, carried.amount);
        }
    }
    input
}

/// D-252b. A fully discounted repeatable conversion could pay any X.
/// Bound the announcement search by the pool, reductions and finite
/// sources. Players can float more first for any desired larger X.
/// A separate bound on X from a cost or target count takes precedence.
pub(super) fn finite_x_limit(st: &GameState, p: PlayerId, goal: &PayGoal, discount: u32) -> u32 {
    let inp = plan_input(st, p, goal);
    if !inp.ways.iter().any(|w| {
        w.filter
            && w.untap.is_none_or(|n| n == u32::MAX)
            && w.cost.total() == 0
            && !w.first_discount()
    }) {
        return u32::MAX;
    }
    let available = discount
        .saturating_add(u32::from(
            inp.ways.iter().any(|w| w.filter && w.first_discount()),
        ))
        .saturating_add(inp.pool.total())
        .saturating_add(inp.restricted.total())
        .saturating_add(inp.floating.len() as u32)
        .saturating_add(
            inp.bundles
                .iter()
                .fold(0u32, |sum, b| sum.saturating_add(b.1)),
        )
        .saturating_add(inp.delve_sacs.len() as u32);
    let bound = inp.ways.iter().fold(available, |sum, w| {
        let uses = if w.only_life() {
            (inp.life.max(0) as u32) / w.life
        } else {
            w.untap
                .filter(|&n| n != u32::MAX)
                .unwrap_or_else(|| w.max_uses(0))
        };
        sum.saturating_add(w.plan_count().saturating_mul(uses))
    });
    inp.ways
        .iter()
        .filter(|w| w.double_pool)
        .fold(bound, |n, w| {
            n.saturating_add(
                n.saturating_add(inp.other_types.total())
                    .saturating_mul(w.factor()),
            )
        })
}

pub(crate) fn goal_feasible(st: &GameState, p: PlayerId, goal: &PayGoal) -> bool {
    ManaActivations::Allow.feasible(st, p, goal)
}

/// CR 609.4b. A mana ability pays its own symbols before producing
/// mana. Record the actual allocation, in type order, separately
/// from its hybrid announcements and its generic payment.
fn activation_substitutions(
    price: ManaRequirement,
    source: ManaType,
    pool: &ManaPool,
) -> Vec<ManaRequirement> {
    let from = source.index();
    let mut prices = vec![price];
    for i in (0..5).filter(|&i| i != from && price.specific[i] != 0) {
        let min = price.specific[i].saturating_sub(pool.amounts[i]);
        prices = prices
            .into_iter()
            .flat_map(|p| {
                let max = p.specific[i].min(pool.amounts[from].saturating_sub(p.specific[from]));
                (min..=max).map(move |n| {
                    let mut result = p;
                    result.specific[i] -= n;
                    result.specific[from] += n;
                    result
                })
            })
            .collect();
    }
    prices
}

/// The ways to pay `g` generic mana from the unrestricted `pool` (after `specific`):
/// each a list of `g` types, in a stable order.
fn allocations(
    pool: &ManaPool,
    req: &ManaRequirement,
    symbol_limit: u32,
    mode: Convert,
) -> Vec<(u32, Vec<ManaType>)> {
    // CR 107.4e: first the color paying each hybrid symbol, in `HYBRID_PAIRS` order.
    if req.hybrid_units() > 0 {
        let masks = req.hybrid_masks();
        let mut out = Vec::new();
        fn choose(
            masks: &[ManaMask],
            chosen: &mut Vec<ManaType>,
            req: &ManaRequirement,
            pool: &ManaPool,
            out: &mut Vec<(u32, Vec<ManaType>)>,
            symbol_limit: u32,
            mode: Convert,
        ) {
            let Some((&m, rest)) = masks.split_first() else {
                for (symbols, generic) in
                    allocations(pool, &req.with_hybrid(chosen), symbol_limit, mode)
                {
                    let mut a = chosen.clone();
                    a.extend(generic);
                    out.push((symbols, a));
                }
                return;
            };
            for t in types_in(m) {
                chosen.push(t);
                choose(rest, chosen, req, pool, out, symbol_limit, mode);
                chosen.pop();
            }
        }
        choose(
            &masks,
            &mut Vec::new(),
            req,
            pool,
            &mut out,
            symbol_limit,
            mode,
        );
        return out;
    }
    let mut out = Vec::new();
    fn go(
        left: &[u32; 6],
        t: usize,
        need: u32,
        cur: &mut Vec<ManaType>,
        out: &mut Vec<Vec<ManaType>>,
    ) {
        if need == 0 {
            out.push(cur.clone());
            return;
        }
        if t == 6 {
            return;
        }
        for k in (0..=need.min(left[t])).rev() {
            for _ in 0..k {
                cur.push(ManaType::ALL[t]);
            }
            go(left, t + 1, need - k, cur, out);
            cur.truncate(cur.len() - k as usize);
        }
    }
    for n in 0..=symbol_limit.min(req.specific[ManaType::Black.index()]) {
        let mut price = *req;
        price.specific[ManaType::Black.index()] -= n;
        let mut add = |price: ManaRequirement, mut paid: Vec<ManaType>| {
            if price.payable_from(pool) {
                let left = price.generic_candidates(pool);
                let mut payments = Vec::new();
                go(&left, 0, price.generic, &mut paid, &mut payments);
                out.extend(payments.into_iter().map(|a| (n, a)));
            }
        };
        if let Convert::SourceAsColor(source) = mode {
            for assigned in activation_substitutions(price, source, pool) {
                let mut symbols = assigned.specific;
                symbols[ManaType::Colorless.index()] -= price.specific[ManaType::Colorless.index()];
                let paid = ManaType::ALL
                    .into_iter()
                    .flat_map(|t| core::iter::repeat_n(t, symbols[t.index()] as usize))
                    .collect();
                add(assigned, paid);
            }
        } else {
            add(mode.pool_price(price), Vec::new());
        }
    }
    out
}

fn life_symbols(st: &GameState, p: PlayerId, w: &ManaWay) -> u32 {
    if has_black(&w.cost)
        && crate::players::allows_action_life(st, p, true)
        && crate::players::can_pay_life(st, p, w.life.saturating_add(2))
        && !crate::players::life_for_black(st, p).is_empty()
    {
        (st.player(p).life as u32 - w.life) / 2
    } else {
        0
    }
}

fn payable_now(st: &GameState, p: PlayerId, w: &ManaWay, pool: &ManaPool) -> bool {
    if w.cost.payable_from(pool) {
        return true;
    }
    eligible(&w.cost) && !activation_allocations(st, p, w, pool).is_empty()
}

fn activation_price(
    req: &ManaRequirement,
    paid: &[ManaType],
    symbols: u32,
    mode: Convert,
) -> (ManaRequirement, usize) {
    let h = req.hybrid_units() as usize;
    let mut price = req.with_hybrid(&paid[..h]);
    price.specific[ManaType::Black.index()] -= symbols;
    let converted = if matches!(mode, Convert::SourceAsColor(_)) {
        price.specific[..5].iter().sum::<u32>() as usize
    } else {
        0
    };
    (mode.pool_price(price), h + converted)
}

/// Hybrid announcements, then any actual substitutions and generic mana.
/// Only the latter two are paid, with their actual mana types.
fn payment(
    req: &ManaRequirement,
    paid: &[ManaType],
    symbols: u32,
    mode: Convert,
) -> (ManaRequirement, [u32; 6]) {
    let (mut price, offset) = activation_price(req, paid, symbols, mode);
    if matches!(mode, Convert::SourceAsColor(_)) {
        let c = ManaType::Colorless.index();
        let required = price.specific[c];
        price.specific = alloc_of(&paid[req.hybrid_units() as usize..offset]);
        price.specific[c] += required;
    }
    (price, alloc_of(&paid[offset..]))
}

fn alloc_of(paid: &[ManaType]) -> [u32; 6] {
    let mut a = [0u32; 6];
    for t in paid {
        a[t.index()] += 1;
    }
    a
}

/// CR 601.2h, 605.3a. The mana types and any particular units
/// already chosen to pay for an activation.
#[derive(Clone, Copy)]
struct ActivationPayment<'a> {
    symbols: u32,
    paid: &'a [ManaType],
    spend: &'a [(ManaType, PoolKind)],
    /// During a preview, extra nongeneric-only units to reserve in
    /// addition to the individual choices already made.
    reserve: [u32; 6],
}

/// CR 106.6, 609.4b. Once each mana type is known, reserve exact
/// symbols first. Each additional restricted unit needs one of the
/// flexible symbols. Unrestricted units cover all remaining slots.
fn symbol_reservations(
    st: &GameState,
    p: PlayerId,
    w: &ManaWay,
    selected: ActivationPayment<'_>,
) -> Option<impl Iterator<Item = [u32; 6]>> {
    let mut min = [0u32; 6];
    let mut max = [0u32; 6];
    let mut free = [0u32; 6];
    let mut flexible = 0u32;
    if eligible(&w.cost) {
        let units = nongeneric_pool(st, p);
        if units.total() != 0 {
            let (price, generic) = payment(
                &w.cost,
                selected.paid,
                selected.symbols,
                for_activation(st, p, w),
            );
            let ordinary = usable_pool(st, p, Some(SpendOn::FIXED));
            let mut chosen = [0u32; 6];
            let mut other = [0u32; 6];
            for &(t, kind) in selected.spend {
                if matches!(kind,PoolKind::Restricted(i) if restriction(st,&st.player(p).restricted_mana[i as usize]).cant_pay_generic)
                {
                    chosen[t.index()] += 1;
                } else {
                    other[t.index()] += 1;
                }
            }
            flexible = price.generic - w.cost.generic;
            for i in 0..6 {
                let need = price.specific[i] + generic[i];
                let least = need.saturating_sub(ordinary.amounts[i]).max(chosen[i]);
                let most = units.amounts[i].min(need - other[i]);
                if least > most {
                    return None;
                }
                flexible = flexible.checked_sub(least.saturating_sub(price.specific[i]))?;
                free[i] = price.specific[i].saturating_sub(chosen[i]);
                min[i] = least - chosen[i];
                max[i] = most - chosen[i];
            }
        }
    }
    // Enumerate only the six type counts, never individual units.
    // Try the minimum first and stop as soon as a continuation works.
    let mut next = Some(min);
    Some(core::iter::from_fn(move || {
        let result = next.take()?;
        let mut counts = result;
        for i in 0..6 {
            if counts[i] < max[i] && (counts[i] < free[i] || flexible > 0) {
                flexible -= u32::from(counts[i] >= free[i]);
                counts[i] += 1;
                next = Some(counts);
                break;
            }
            flexible += counts[i].saturating_sub(free[i]) - min[i].saturating_sub(free[i]);
            counts[i] = min[i];
        }
        Some(result)
    }))
}

/// A mana ability chooses hybrid colors and actual types before
/// picking particular units. Omit choices with no legal assignment.
fn activation_allocations(
    st: &GameState,
    p: PlayerId,
    w: &ManaWay,
    pool: &ManaPool,
) -> Vec<(u32, Vec<ManaType>)> {
    let mut all = *pool;
    if eligible(&w.cost) {
        let units = nongeneric_pool(st, p);
        for t in ManaType::ALL {
            all.add(t, units.amounts[t.index()]);
        }
    }
    let mut choices = allocations(
        &all,
        &w.cost,
        life_symbols(st, p, w),
        for_activation(st, p, w),
    );
    if all != *pool {
        choices.retain(|(symbols, paid)| {
            symbol_reservations(
                st,
                p,
                w,
                ActivationPayment {
                    symbols: *symbols,
                    paid,
                    spend: &[],
                    reserve: [0; 6],
                },
            )
            .is_some()
        });
    }
    choices
}

/// CR 106.6, 605.3a. Here the mana pays for an activation, whatever
/// spell or ability the player is paying for at the same time. Spend
/// eligible Powerstone units before otherwise interchangeable plain
/// mana (D-110). Honor extra units reserved only in the preview.
fn pay_for_mana(st: &mut GameState, p: PlayerId, w: &ManaWay, selected: ActivationPayment<'_>) {
    let (requirement, generic) = payment(
        &w.cost,
        selected.paid,
        selected.symbols,
        for_activation(st, p, w),
    );
    if requirement.total() == 0 {
        return;
    }
    let mut left = requirement.specific;
    for (n, amount) in left.iter_mut().zip(generic) {
        *n += amount;
    }
    // Chosen units are committed. Only the rest may use the
    // default. Reverse order as empty entries are removed.
    for (t, _) in selected.spend {
        left[t.index()] -= 1;
    }
    let count = |kind| selected.spend.iter().filter(|(_, k)| *k == kind).count() as u32;
    let mut delayed = Vec::new();
    if !selected.spend.is_empty() {
        for i in (0..st.player(p).origin_mana.len()).rev() {
            let amount = count(PoolKind::Origin(i as u32));
            if amount > 0 {
                execute(
                    st,
                    GameAction::SpendOriginMana {
                        player: p,
                        entry: i as u32,
                        amount,
                    },
                );
            }
        }
        for i in (0..st.player(p).rider_mana.len()).rev() {
            let amount = count(PoolKind::Rider(i as u32));
            if amount > 0 {
                let r = &st.player(p).rider_mana[i];
                if let Some(id) = super::cast::activation_trigger(st, r) {
                    delayed.push((r.clone(), id, amount));
                }
                execute(
                    st,
                    GameAction::SpendRiderMana {
                        player: p,
                        entry: i as u32,
                        amount,
                        on: Some(w.id),
                    },
                );
            }
        }
    }
    let mut reserve = selected.reserve;
    for i in (0..st.player(p).restricted_mana.len()).rev() {
        let unit = &st.player(p).restricted_mana[i];
        let need = &mut left[unit.mana.index()];
        let reserved = &mut reserve[unit.mana.index()];
        let chosen = count(PoolKind::Restricted(i as u32));
        let rule = restriction(st, unit);
        let extra = if rule.cant_pay_generic {
            let n = (*reserved).min(unit.amount - chosen);
            *reserved -= n;
            n
        } else if rule.cant_cast_nonartifact {
            (*need - *reserved).min(unit.amount - chosen)
        } else {
            0
        };
        if chosen > 0 || extra > 0 {
            *need -= extra;
            let amount = chosen + extra;
            execute(
                st,
                GameAction::ReleaseRestrictedMana {
                    player: p,
                    entry: i as u32,
                    amount,
                    on: Some(w.id),
                },
            );
        }
    }
    execute(
        st,
        GameAction::PayMana {
            note_for: None,
            spell: None,
            player: p,
            requirement,
            generic,
        },
    );
    // CR 605.3b. The mana activation has no stack object.
    for (r, id, amount) in delayed {
        for _ in 0..amount {
            triggers::queue_mana_spent(st, p, &r, id, None);
        }
    }
}

/// One activation of `w` on a copy of the game, as far as it matters for paying: its
/// costs (tap, mana, life, sacrifices) and the mana it makes (the first mana `mana`, the
/// rest left as types still to be chosen). Damage it would deal is taken as life lost.
fn simulate(
    st: &GameState,
    p: PlayerId,
    w: &ManaWay,
    mana: ManaType,
    sacrificed: &[ObjectId],
    paid: ActivationPayment<'_>,
) -> (GameState, Vec<Bundle>) {
    // D-1455. Simulating a concrete candidate must use its value
    // even if this is the ungrouped option shown during priority.
    let mut selected;
    let w = if w.counts_sacrifice(st) {
        selected = w.clone();
        selected.yields = Yield::One {
            mask: w.yields.first(),
            count: chars(st, sacrificed[0]).mana_value(),
        };
        &selected
    } else {
        w
    };
    let mut sim = st.clone();
    super::cast::note_artifact_activation(&mut sim, p, w.id);
    if let Some((kind, n)) = w.placement(st) {
        execute(
            &mut sim,
            GameAction::PutCounters {
                object: w.id,
                kind,
                n,
            },
        );
    }
    if w.limited {
        execute(
            &mut sim,
            GameAction::NoteActivated {
                source: w.id,
                ability: w.ability.expect("limited mana ability"),
            },
        );
    }
    if w.exile_hand {
        move_object(&mut sim, w.id, Zone::Exile, LibraryPosition::Top, None);
    }
    if w.untap.is_some() {
        execute(
            &mut sim,
            GameAction::UntapTogether {
                objects: vec![w.id],
                cause: crate::events::TapCause::Cost,
            },
        );
    }
    if w.tap {
        execute(
            &mut sim,
            GameAction::Tap {
                object: w.id,
                cause: crate::events::TapCause::Mana,
            },
        );
    }
    if let Some(a) = w.ability
        && let AbilityDef::Mana {
            produce: ManaProduce::CounterThenMana(kind),
            ..
        } = st.catalog.ability(a)
    {
        let n = w
            .yields
            .count()
            .saturating_sub(st.object(w.id).counters_of(*kind));
        if n > 0 {
            execute(
                &mut sim,
                GameAction::PutCounters {
                    object: w.id,
                    kind: *kind,
                    n,
                },
            );
        }
    }
    if w.cost.total() > 0 {
        pay_for_mana(&mut sim, p, w, paid);
    }
    if let Some(pay) = w.counters {
        pay.pay(&mut sim, p);
    }
    let lose = w.life + w.risk + 2 * paid.symbols;
    if lose > 0 {
        let lose = i64::from(lose)
            .saturating_mul(loss_factor(st, p))
            .min(i64::from(i32::MAX)) as u32;
        execute(
            &mut sim,
            GameAction::LoseLife {
                player: p,
                amount: lose,
            },
        );
    }
    let mut gone: Vec<ObjectId> = sacrificed.to_vec();
    if w.sac_self {
        gone.push(w.id);
    }
    for id in gone {
        let grave_exile = w.exiles_graveyard(sacrificed.len());
        if sim.objects.get(&id).is_some_and(|o| {
            o.zone
                == if grave_exile {
                    Zone::Graveyard
                } else if w.discard {
                    Zone::Hand
                } else {
                    Zone::Battlefield
                }
        }) {
            move_object(
                &mut sim,
                id,
                if w.exile_creature || grave_exile {
                    Zone::Exile
                } else {
                    Zone::Graveyard
                },
                LibraryPosition::Top,
                None,
            );
        }
    }
    let mut floating = Vec::new();
    let carried = w.ability.filter(|_| w.carries);
    let chosen = carried.and_then(|a| super::cast::restriction_choice(st, a, w.id));
    let scales = w
        .scales
        .iter()
        .filter(|(id, _)| sim.objects.contains_key(id))
        .map(|&(_, n)| n);
    let reducers = w
        .reducers
        .iter()
        .filter(|id| sim.objects.contains_key(id))
        .count();
    let projected =
        crate::replacement::colorless_output(w.yields.count(), reducers, scales.clone());
    let factor = projected.unwrap_or_else(|| scales.fold(1u32, u32::saturating_mul));
    let mana = if projected.is_some() {
        ManaType::Colorless
    } else {
        mana
    };
    let reduced = projected.map(|_| Yield::One {
        mask: colorless(),
        count: 1,
    });
    let yields = reduced.as_ref().unwrap_or(&w.yields);
    let add = |sim: &mut GameState, t: ManaType| {
        add_made(
            sim,
            p,
            carried,
            chosen,
            (w.id, Default::default()),
            t,
            factor,
        );
    };
    match yields {
        Yield::One { .. } if w.double_pool => {
            let pool = full_pool(&sim, p);
            for t in ManaType::ALL {
                let amount = pool.amounts[t.index()].saturating_mul(factor);
                if amount > 0 {
                    add_made(
                        &mut sim,
                        p,
                        None,
                        None,
                        (w.id, Default::default()),
                        t,
                        amount,
                    );
                }
            }
        }
        Yield::One { .. } if w.exile_creature => {
            add_made(
                &mut sim,
                p,
                carried,
                chosen,
                (w.id, Default::default()),
                mana,
                exile_amount(st, sacrificed[0]),
            );
        }
        Yield::One { count, .. } => {
            for _ in 0..*count {
                add(&mut sim, mana);
            }
        }
        Yield::Units(v) => {
            add(&mut sim, mana);
            floating.extend(v.iter().skip(1).map(|&m| (w.usage.unit(m), factor)));
        }
    }
    // CR 605.4a (D-102): what the triggered mana abilities add, as `plan_yield` counts it.
    let mut extra: Vec<ManaMask> = if projected.is_some() != w.colorless().is_some() {
        // The chosen sacrifice changed what the land produces.
        // Recalculate type-sensitive extras before offering it.
        let made = match yields {
            Yield::One { .. } => 1 << mana.index(),
            Yield::Units(v) => v
                .iter()
                .filter(|m| m.count_ones() == 1)
                .fold(0, |a, m| a | m),
        };
        let taps = tap_extras(st, p, w.id);
        let mut actual: Vec<_> = taps
            .iter()
            .filter(|u| u.to == p)
            .filter_map(|u| {
                u.mask
                    .filter(|m| !u.matching || m & made != 0)
                    .map(|m| (u, m))
            })
            .flat_map(|(u, m)| u.contributors(&sim).map(move |_| m))
            .collect();
        actual.extend(
            plan_bonuses(&sim, &land_bonuses(&sim, p), p, true, made, true, &taps)
                .into_iter()
                .map(|(_, m)| m),
        );
        actual
    } else {
        w.extra
            .iter()
            .filter_map(|&(source, m)| {
                source
                    .is_none_or(|id| sim.objects.contains_key(&id))
                    .then_some(m)
            })
            .collect()
    };
    match yields {
        Yield::One { .. } => extra.extend((0..w.same).map(|_| 1 << mana.index())),
        Yield::Units(v) if v.iter().all(|m| m.count_ones() == 1) => {
            let any = v.iter().fold(0, |a, m| a | m);
            extra.extend((0..w.same).map(|_| any));
        }
        Yield::Units(_) => {}
    }
    for m in extra {
        match types_in(m).as_slice() {
            [one] => {
                execute(
                    &mut sim,
                    GameAction::AddMana {
                        origin: Default::default(),
                        amount: 1,
                        player: p,
                        mana: *one,
                        source: None,
                    },
                );
            }
            _ => floating.push((Have::both(m), 1)),
        }
    }
    (sim, floating)
}

/// Use a permanent for one tap. Update every overlapping choice,
/// including convoke, improvise and the tap in the spell's own cost.
/// A repeatable ability without a tap symbol can still be activated.
fn reserve_tap(inp: &mut PlanInput, id: ObjectId, gone: bool) {
    inp.ways.retain_mut(|w| {
        if w.id == id && (gone || w.tap) {
            return false;
        }
        if let Some((n, cands)) = &mut w.taps {
            cands.retain(|c| *c != id);
            if cands.len() < *n as usize {
                return false;
            }
        }
        if gone && let Some((_, cands)) = &mut w.sac {
            cands.retain(|c| *c != id);
        }
        true
    });
    if let Some((_, cands)) = &mut inp.tap {
        cands.retain(|c| *c != id);
    }
    if gone && let Some((_, pool)) = &mut inp.keep {
        pool.retain(|&c| c != id);
    }
    if gone && let Some((_, pool)) = &mut inp.casualties {
        pool.retain(|&c| c != id);
    }
    if gone && let Some(pool) = &mut inp.additional_sacrifice {
        pool.retain(|&c| c != id);
    }
    if gone && let Some((_, cands)) = &mut inp.sac {
        cands.retain(|c| *c != id);
    }
}

/// CR 605.3. Commit the chosen output type and the prefix of the
/// payment in the planner. A partial payment must still allow every
/// unchosen tap and the entire outer payment (D-019, D-239).
fn taps_keep(inp: &PlanInput, w: &ManaWay, mana: ManaType, picked: &[ObjectId]) -> bool {
    let mut next = inp.clone();
    if w.first_artifact.is_some() {
        next.consume_artifact_discount();
    }
    if w.life > 0 {
        next.life = next
            .life
            .saturating_sub(i64::from(w.life).saturating_mul(inp.loss_factor));
    }
    if w.tap || w.sac_self {
        reserve_tap(&mut next, w.id, w.sac_self);
    }
    if let Some((n, ids)) = &w.taps {
        for &id in picked {
            reserve_tap(&mut next, id, false);
        }
        let left = *n - picked.len() as u32;
        if left > 0 {
            let ids = ids
                .iter()
                .copied()
                .filter(|id| !picked.contains(id))
                .collect();
            next.remaining_taps = Some((left, ids));
        }
    }
    let projected = w.projected();
    let mana = if projected.is_some() {
        ManaType::Colorless
    } else {
        mana
    };
    match projected.as_ref().unwrap_or(&w.yields) {
        Yield::One { count, .. } => w
            .usage
            .add(&mut next, mana, count.saturating_mul(w.factor())),
        Yield::Units(units) => {
            // The option already fixed the first color. Later colors
            // remain independent, except for copies of the same unit.
            w.usage.add(&mut next, mana, w.factor());
            next.bundles
                .extend(units.iter().skip(1).map(|&m| (w.usage.unit(m), w.factor())));
        }
    }
    // CR 605.4a. Each trigger supplies its own unrestricted mana.
    next.pool.add(mana, w.same);
    for &(_, m) in &w.extra {
        match types_in(m).as_slice() {
            [one] => next.pool.add(*one, 1),
            _ => next.floating.push(Have::both(m)),
        }
    }
    plan(&next)
}

/// Would the cost of `goal` still be payable after activating `w` for `mana`, with
/// `sacrificed` and `paid` (or, if empty while the ability needs them, some choice of
/// them)?
fn option_keeps(
    st: &GameState,
    p: PlayerId,
    goal: &PayGoal,
    inp: &PlanInput,
    w: &ManaWay,
    mana: ManaType,
) -> bool {
    let dependent = !inp.permissions.is_empty()
        || goal.additional_sacrifice.is_some()
        || goal.casualties != 0
        || goal.untap.is_some()
        || goal.blight
        || goal.choose_permanent.is_some()
        || goal.behold_exile.is_some()
        || !inp.life_sources.is_empty()
        || inp.ways.iter().any(|x| x.dependent);
    if w.tap_x {
        return (1..=w.variable_max().expect("token tap"))
            .rev()
            .any(|x| taps_keep(inp, &w.with_x(x), mana, &[]));
    }
    if w.taps.is_some()
        || (w.simple
            && !(w.sac_self
                && (dependent || goal.delve || goal.escape.is_some() || goal.remove_any.is_some())))
    {
        return taps_keep(inp, w, mana, &[]);
    }
    if let Some(pay) = w.counters.filter(|c| c.variable) {
        // Spending everything can make a second counter cost
        // impossible. A smaller X may still complete both payments.
        return (1..=pay.n)
            .rev()
            .any(|x| choice_rank(st, p, goal, &w.with_x(x), mana, &[], None).is_some());
    }
    if w.grave_cards > 0 {
        let can_exile = can_exile_for_mana(st, p, w, mana, Some(goal));
        if can_exile || !w.forage {
            return can_exile;
        }
    }
    sacrifice_choices(w, Some(goal))
        .into_iter()
        .any(|sac| choice_rank(st, p, goal, w, mana, &sac, None).is_some())
}

/// D-1307, D-1660. A spell being announced from the graveyard
/// has already left it (CR 601.2a).
fn can_exile_for_mana(
    st: &GameState,
    p: PlayerId,
    w: &ManaWay,
    mana: ManaType,
    goal: Option<&PayGoal>,
) -> bool {
    let cards = super::cast::graveyard_cost_cards(st, p, goal.and_then(|g| g.payee));
    if cards.len() < w.grave_cards {
        return false;
    }
    let Some(g) = goal else {
        return true;
    };
    let valid = |ids: &[ObjectId]| choice_rank(st, p, g, w, mana, ids, None).is_some();
    if cards.len() > w.grave_cards
        && let Some(search) = ExileSearch::new(st, p, w, g, &cards)
    {
        return search.completes(&mut Vec::new(), &valid);
    }
    valid(&cards[..w.grave_cards])
}

/// Exiling a particular card can remove a material, color donor
/// or granted ability. In those cases test the actual cards. Keep
/// this search order stable across successive choices and reloads.
struct ExileSearch {
    count: usize,
    ordered: Vec<ObjectId>,
    budget: u32,
}

impl ExileSearch {
    fn new(
        st: &GameState,
        p: PlayerId,
        w: &ManaWay,
        g: &PayGoal,
        cards: &[ObjectId],
    ) -> Option<Self> {
        let ways = mana_ways(st, p, g.tap, g.spend_on());
        let sensitive = ways.iter().any(|x| {
            x.id != w.id && (x.dependent || x.ability.is_some_and(|a| a.gained_from.is_some()))
        });
        if !g.craft && !sensitive && g.graveyard_minimum().is_none() {
            return None;
        }
        // First try to keep all matching materials and mana donors.
        // For craft alone this is conclusive: taking more materials
        // can never improve the remaining payment. For larger costs
        // bound dependent simulations like the mana planner (D-066).
        let mut ordered = cards.to_vec();
        ordered.sort_by_key(|&id| {
            let material = g.craft
                && g.sac
                    .as_ref()
                    .expect("materials")
                    .what
                    .iter()
                    .any(|s| crate::targeting::card_matches(st, id, s));
            let donor = ways.iter().any(|x| {
                x.id != w.id
                    && x.ability.is_some_and(|a| {
                        a.gained_from == Some(id.0)
                            || matches!(st.catalog.ability(a),
                    AbilityDef::Mana { produce: ManaProduce::GraveyardColor { from }, .. }
                    if crate::targeting::card_matches(st,id,from))
                    })
            });
            // CR 118.10, 700.6, 701.59. Nonqualifying cards
            // contribute nothing to the reserved payment.
            let value = g.graveyard_minimum().map_or(0, |_| {
                let card = chars(st, id);
                if g.historic_minimum.is_none() || card.is_historic() {
                    card.mana_value()
                } else {
                    0
                }
            });
            (material, donor, value)
        });
        let budget = if !sensitive {
            1
        } else if w.grave_cards <= 3 {
            u32::MAX
        } else {
            COMBINATIONS
        };
        Some(Self {
            count: w.grave_cards,
            ordered,
            budget,
        })
    }

    fn completes(&self, picked: &mut Vec<ObjectId>, valid: &impl Fn(&[ObjectId]) -> bool) -> bool {
        fn search(
            cards: &[ObjectId],
            remaining: usize,
            picked: &mut Vec<ObjectId>,
            valid: &impl Fn(&[ObjectId]) -> bool,
            budget: &mut u32,
        ) -> bool {
            if remaining == 0 {
                *budget -= 1;
                return valid(picked);
            }
            if cards.len() < remaining {
                return false;
            }
            for (i, &id) in cards.iter().enumerate() {
                if *budget == 0 {
                    break;
                }
                if picked.contains(&id) {
                    continue;
                }
                picked.push(id);
                let ok = search(&cards[i + 1..], remaining - 1, picked, valid, budget);
                picked.pop();
                if ok {
                    return true;
                }
            }
            false
        }
        let mut budget = self.budget;
        search(
            &self.ordered,
            self.count - picked.len(),
            picked,
            valid,
            &mut budget,
        )
    }
}

/// The sacrifices the ability could be activated with (one candidate each; an empty list
/// when it sacrifices nothing chosen). Never what the cost being paid taps or sacrifices,
/// nor the source of what is being paid for.
fn sacrifice_choices(w: &ManaWay, goal: Option<&PayGoal>) -> Vec<Vec<ObjectId>> {
    match &w.sac {
        Some((_, cands)) => cands
            .iter()
            .filter(|&&c| {
                goal.is_none_or(|g| {
                    Some(c) != g.tap
                        && Some(c) != g.sacrifice
                        && Some(c) != g.attached_host
                        && c != g.sac_source
                })
            })
            .map(|&c| vec![c])
            .collect(),
        None => vec![Vec::new()],
    }
}

/// With `sacrificed` chosen (and `paid`, if given), does the cost
/// stay payable? Rank filters by how many more conversions suffice
/// from the pool. This keeps first-choice clients from converting a
/// color back to itself indefinitely. MAX still needs a finite source.
fn choice_rank(
    st: &GameState,
    p: PlayerId,
    goal: &PayGoal,
    w: &ManaWay,
    mana: ManaType,
    sacrificed: &[ObjectId],
    selected: Option<ActivationPayment<'_>>,
) -> Option<u32> {
    let pool = usable_pool(st, p, Some(SpendOn::FIXED));
    let options = match selected {
        Some(pay) => vec![(pay.symbols, pay.paid.to_vec())],
        None => activation_allocations(st, p, w, &pool),
    };
    // simulate() directly moves sacrifices to the graveyard. A
    // replacement might redirect them during the real activation.
    let limit = if (goal.delve || goal.escape.is_some() || goal.graveyard_minimum().is_some())
        && (w.sac_self || !sacrificed.is_empty())
        && !w.exiles_graveyard(sacrificed.len())
    {
        let supply = graveyard_supply(st, p, goal)
            + sacrificed
                .iter()
                .copied()
                .chain(w.sac_self.then_some(w.id))
                .filter(|&id| !w.exile_creature && supplies_after_sacrifice(st, p, id, goal))
                .count();
        Some((st, supply))
    } else {
        None
    };
    let mut best = None;
    for (symbols, paid) in options {
        let payment = ActivationPayment {
            symbols,
            paid: &paid,
            spend: selected.map_or(&[], |pay| pay.spend),
            reserve: [0; 6],
        };
        let Some(assignments) = symbol_reservations(st, p, w, payment) else {
            continue;
        };
        for reserve in assignments {
            let (sim, floating) = simulate(
                st,
                p,
                w,
                mana,
                sacrificed,
                ActivationPayment { reserve, ..payment },
            );
            let mut inp = payment_snapshot(&sim, p, goal, limit, ManaActivations::Allow);
            for (unit, count) in floating {
                inp.add_bundle(unit, count);
            }
            if !plan(&inp) {
                continue;
            }
            if !w.filter {
                return Some(0);
            }
            // Prefer filtering the existing pool over spending another
            // resource, such as tapping a land or sacrificing a Treasure.
            inp.ways.retain(|way| way.filter);
            if !plan(&inp) {
                best.get_or_insert(u32::MAX);
                continue;
            }
            // Feasibility at each bound includes every lower number of
            // conversions. Reuse the same simulation for smaller bounds.
            let (mut lo, mut hi) = (0, inp.req.total());
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                inp.filter_limit = mid;
                if plan(&inp) {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            if lo == 0 {
                return Some(0);
            }
            best = Some(best.map_or(lo, |n: u32| n.min(lo)));
        }
    }
    best
}

/// The mana abilities `p` may activate while paying for `goal` (CR 601.2g), each only if
/// the cost stays payable (D-019).
pub(crate) fn pay_options(
    st: &GameState,
    p: PlayerId,
    goal: &PayGoal,
    started_payment: bool,
) -> Vec<OptionDesc> {
    // CR 601.2g–h, 702.51, 702.126. The first convoke or
    // improvise payment closes the mana ability window.
    let mut inp = plan_input(st, p, goal);
    if started_payment {
        inp.ways.retain(|w| w.pays);
    }
    let pool = usable_pool(st, p, Some(SpendOn::FIXED));
    let uses_mana = inp.ways.iter().any(|way| way.cost.total() > 0);
    let mut options = Vec::new();
    let mut filters = Vec::new();
    for w in &inp.ways {
        // Convoke / improvise: tapping it pays one mana of the cost — a mana of its color,
        // or one generic mana — if the rest stays payable.
        if w.pays {
            let mask = w.yields.first();
            let mut paying: Vec<Option<ManaType>> = types_in(mask)
                .into_iter()
                .filter(|t| inp.req.specific[t.index()] > 0)
                .map(Some)
                .collect();
            if mask & GENERIC != 0 && inp.req.generic > 0 {
                paying.push(None);
            }
            for mana in paying {
                let mut next = inp.clone();
                reserve_tap(&mut next, w.id, false);
                match mana {
                    Some(t) => next.req.specific[t.index()] -= 1,
                    None => next.req.generic -= 1,
                }
                next.ways.retain(|w| w.pays);
                let bending = w.usage == ManaUse::Waterbend;
                if bending {
                    let Some(left) = next.waterbend.checked_sub(1) else {
                        continue;
                    };
                    next.waterbend = left;
                }
                let option = if bending
                    && matches!(goal.payee, Some(Payee::Spell(_) | Payee::SpellFace(_, _)))
                {
                    OptionDesc::Waterbend { source: w.id }
                } else {
                    OptionDesc::TapToPay { source: w.id, mana }
                };
                if !options.contains(&option) && plan(&next) {
                    // D-561. An artifact creature with both payment
                    // methods can choose which one it uses for {1}.
                    if !bending
                        && mana.is_none()
                        && goal.tap_pays.creatures
                        && goal.tap_pays.artifacts
                        && {
                            let c = chars(st, w.id);
                            c.is(CardType::Creature) && c.is(CardType::Artifact)
                        }
                    {
                        for convoke in [true, false] {
                            let choice = OptionDesc::TapForGeneric {
                                source: w.id,
                                convoke,
                            };
                            if !options.contains(&choice) {
                                options.push(choice);
                            }
                        }
                    } else {
                        options.push(option);
                    }
                }
            }
            continue;
        }
        // Its own mana cost is paid from the pool (CR 605.3a: tap for that first).
        if w.usage == ManaUse::ActivationOnly && !uses_mana && w.extra.is_empty() && w.same == 0 {
            continue;
        }
        if !payable_now(st, p, w, &pool) {
            continue;
        }
        for mana in types_in(w.yields.first()) {
            let option = w.option(mana);
            if w.filter {
                if let Some(rank) = choice_rank(st, p, goal, w, mana, &[], None) {
                    filters.push((rank, option));
                }
            } else if !options.contains(&option) && option_keeps(st, p, goal, &inp, w, mana) {
                options.push(option);
            }
        }
    }
    // CR 601.2h. A life payment shuts the mana activation
    // window, just like convoke and improvise. The remaining
    // symbols can still be paid by any available direct method.
    if !inp.life_sources.is_empty()
        && inp.direct_life
        && !inp.spend_chosen
        && inp.req.specific[ManaType::Black.index()] > 0
    {
        let mut next = inp.clone();
        next.ways.retain(|w| w.pays);
        next.req.specific[ManaType::Black.index()] -= 1;
        next.life_cost = next.life_cost.saturating_add(2);
        if plan(&next) {
            options.push(OptionDesc::PayBlackWithLife { symbols: 1 });
        }
    }
    filters.sort_by_key(|(rank, _)| *rank);
    let mut filters = filters.into_iter().peekable();
    // Only lead with a filter when that conversion is progress
    // toward completing the payment from the pool alone.
    if let Some((_, first)) = filters.next_if(|(rank, _)| *rank != u32::MAX) {
        options.insert(0, first);
    }
    options.extend(filters.map(|(_, o)| o));
    options
}

/// The mana abilities `p` may activate with priority (CR 117.1d, 605.3a): the mana floats.
pub(crate) fn priority_options(st: &GameState, p: PlayerId) -> Vec<OptionDesc> {
    let pool = usable_pool(st, p, Some(SpendOn::FIXED));
    let mut options = Vec::new();
    for w in activation_ways(st, p, None, None, true) {
        if !payable_now(st, p, &w, &pool) {
            continue;
        }
        if w.yields.first() == 0
            && let Some(ability) = w.ability
        {
            options.push(OptionDesc::ActivateAbility {
                source: w.id,
                ability,
            });
            continue;
        }
        for mana in types_in(w.yields.first()) {
            let option = w.option(mana);
            // An ability the permanent has twice is one option.
            if !options.contains(&option) {
                options.push(option);
            }
        }
    }
    options
}

/// The way an offered `TapForMana` names.
pub(crate) fn find_way(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    mana: Option<ManaType>,
    ability: Option<AbilityId>,
    payee: Option<SpendOn>,
) -> ManaWay {
    activation_ways(st, p, None, payee, true)
        .into_iter()
        .find(|w| {
            w.id == source
                && w.ability == ability
                && (w.recipient_chooses
                    || mana.map_or(w.yields.first() == 0, |t| {
                        w.yields.first() & (1 << t.index()) != 0
                    })
                    || w.yields.first() == 0 && w.variable_max().is_some()
                    || w.yields.first() == 0
                        && ability.is_some_and(|a| {
                            matches!(
                                st.catalog.ability(a),
                                AbilityDef::Mana {
                                    produce: ManaProduce::StoredType
                                        | ManaProduce::CounterThenMana(_)
                                        | ManaProduce::RevealForColorless { .. },
                                    ..
                                }
                            )
                        }))
        })
        .expect("an offered mana ability")
}

/// One group of mana of type `mana` made by `source`'s mana ability for `p`: carrying what
/// `carried` (the ability, when its mana carries anything) says about it (CR 106.6, D-110),
/// or plain.
pub(super) fn add_made(
    st: &mut GameState,
    p: PlayerId,
    carried: Option<AbilityId>,
    chosen: Option<card_model::Chosen>,
    (source, origin): (ObjectId, crate::mana::ManaOrigin),
    mana: ManaType,
    amount: u32,
) {
    execute(
        st,
        match carried {
            Some(ability) => GameAction::AddCarriedMana {
                origin,
                amount,
                player: p,
                mana,
                ability,
                chosen,
                source: Some(source),
            },
            None => GameAction::AddMana {
                origin,
                amount,
                player: p,
                mana,
                source: Some(source),
            },
        },
    );
}

/// CR 106.12b. A sacrificed permanent uses its last known
/// characteristics. Multipliers on the battlefield are checked
/// when this production event reaches the replacement pipeline.
fn basic_at_resolution(
    st: &GameState,
    id: ObjectId,
    lki: Option<&crate::layers::Characteristics>,
) -> bool {
    if st.objects.contains_key(&id) {
        is_basic_land(&chars(st, id))
    } else {
        lki.is_some_and(is_basic_land)
    }
}

/// D-1436. The resulting type is independent of the replacement
/// order. Only the quantity can vary when multipliers also apply.
fn land_output(st: &GameState, p: PlayerId, basic: bool, count: u32) -> Option<u32> {
    let reducers = crate::replacement::land_reducers(st);
    if reducers.is_empty() {
        return None;
    }
    let scales = production_scales(st, p)
        .into_iter()
        .filter_map(|(_, only, n)| (!only || basic).then_some(n));
    crate::replacement::colorless_output(count, reducers.len(), scales)
}

/// D-019. Compute the least sufficient output once, after costs.
/// Include matching triggered mana, independently of restrictions
/// on the land's own units. Use zero when no choice needs filtering.
fn production_floor(
    st: &GameState,
    p: PlayerId,
    goal: Option<&PayGoal>,
    maximum: Option<u32>,
    extras: &[ExtraMana],
    producer: Option<AbilityId>,
    chosen: Option<card_model::Chosen>,
) -> u32 {
    let (Some(g), Some(hi @ 2..)) = (goal, maximum) else {
        return 0;
    };
    let usage = match producer.map(|id| st.catalog.ability(id)) {
        Some(AbilityDef::Mana { spend: Some(r), .. }) => {
            ManaUse::restricted(st, p, r, chosen.as_slice(), g.spend_on())
        }
        _ => Some(ManaUse::Both),
    };
    let Some(usage) = usage else { return 0 };
    let mut input = plan_input(st, p, g);
    for unit in extras.iter().filter(|u| u.to == p) {
        let mask = unit.mask.unwrap_or(colorless());
        if !unit.matching || mask & colorless() != 0 {
            input
                .floating
                .extend(unit.contributors(st).map(|_| Have::both(mask)));
        }
    }
    for (_, mask) in plan_bonuses(st, &land_bonuses(st, p), p, true, colorless(), true, extras) {
        input.floating.push(Have::both(mask));
    }
    let (mut low, mut high) = (1, hi);
    while low < high {
        let mid = low + (high - low) / 2;
        let mut attempt = input.clone();
        usage.add(&mut attempt, ManaType::Colorless, mid);
        if plan(&attempt) {
            high = mid
        } else {
            low = mid + 1
        }
    }
    if low > 1 { low } else { 0 }
}

/// Start activating the mana ability `source`/`ability` for `mana` (an offered option):
/// done at once if it is a plain tap; otherwise a [`ManaFrame`] runs. `then` is the frame
/// that carries on afterwards.
pub(crate) fn activate(
    st: &mut GameState,
    p: PlayerId,
    then: Frame,
    source: ObjectId,
    mana: Option<ManaType>,
    ability: Option<AbilityId>,
    goal: Option<PayGoal>,
) -> Flow {
    let payee = goal.as_ref().and_then(PayGoal::spend_on);
    let way = find_way(st, p, source, mana, ability, payee);
    // CR 605.2. Sacrificing a land that cannot produce mana
    // is distinct from choosing colorless for a productive one.
    let material_count = mana.is_none().then_some(0);
    let mana = mana.unwrap_or(ManaType::Colorless);
    if way.simple || way.ability.is_none() {
        super::cast::note_artifact_activation(st, p, source);
        let Yield::One { count, .. } = way.yields else {
            unreachable!("a simple way makes one type")
        };
        let carried = way.ability.filter(|_| way.carries);
        let chosen = carried.and_then(|a| super::cast::restriction_choice(st, a, source));
        execute(
            st,
            GameAction::Tap {
                object: source,
                cause: crate::events::TapCause::Mana,
            },
        );
        // CR 605.3b, 605.4a. LIFO: finish activation costs, then
        // add mana through Apply and only then resolve mana triggers.
        let made = vec![mana; count as usize];
        let mut frames = vec![then];
        let extras = tap_extras(st, p, source);
        let output = way.colorless();
        let min_output = production_floor(st, p, goal.as_ref(), output, &extras, carried, chosen);
        frames.extend(add_extras(
            p,
            extras,
            if output.is_some() {
                &[ManaType::Colorless]
            } else {
                &made
            },
            goal,
            chars(st, source).is(CardType::Land),
        ));
        frames.push(Frame::Apply(ApplyFrame::new(
            st,
            vec![Proposed::ProduceMana {
                player: p,
                recipient: None,
                source,
                source_lki: way
                    .sac_self
                    .then(|| alloc::boxed::Box::new(chars(st, source))),
                basic_land: basic_at_resolution(st, source, None),
                units: made,
                carried,
                chosen,
                factor: 1,
                min_output,
            }],
        )));
        if way.life > 0 {
            frames.push(Frame::Apply(ApplyFrame::new(
                st,
                vec![Proposed::pay_life(p, way.life)],
            )));
        }
        if way.sac_self {
            frames.push(Frame::Apply(ApplyFrame::new(
                st,
                vec![Proposed::moving(
                    source,
                    Zone::Graveyard,
                    MoveCause::Sacrifice,
                )],
            )));
        }
        return Flow::Continue(frames);
    }
    // CR 106.12, 106.12a: only an ability with {T} is "tapping it for mana".
    let extras = if way.tap {
        tap_extras(st, p, source)
    } else {
        Vec::new()
    };
    let frame = ManaFrame {
        player: p,
        source,
        ability: ability.expect("a mana ability with more than a tap is named"),
        mana,
        goal,
        counter_x: None,
        stage: if way.forage {
            ManaStage::Forage
        } else if way.grave_cards > 0 {
            ManaStage::ForageExile
        } else if way.variable_max().is_some() {
            ManaStage::CounterX
        } else if way.taps.is_some() {
            ManaStage::Taps
        } else {
            ManaStage::Sacrifice
        },
        sacrifice: Vec::new(),
        material_count,
        taps: Vec::new(),
        paid: Vec::new(),
        black_paid: None,
        spend: Vec::new(),
        chosen: Vec::new(),
        lki: None,
        extras,
    };
    Flow::Continue(vec![then, Frame::Mana(alloc::boxed::Box::new(frame))])
}

// ---------------------------------------------------------------------- activation

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManaStage {
    /// Choose what to sacrifice for its cost.
    Sacrifice,
    /// Choose which floating mana pays the generic part of its cost.
    Generic,
    /// CR 602.2h: pay its costs.
    Pay,
    /// CR 608.2c. Place a counter as an effect before counting them.
    PutCounter(CounterKind),
    /// CR 605.3b: it resolves: the type of each further mana it makes is chosen.
    Types,
    /// Add the mana, then do the rest of what it says.
    Produce,
    /// D-239. Choose a distinct set, keeping the outer cost payable.
    Taps,
    /// CR 601.2h. Remaining costs for an activation that discards
    /// the hand, sacrifices the source, and may also tap it.
    Hand {
        tap: bool,
        sacrifice: bool,
        discard: bool,
    },
    /// CR 107.3a. Announce X before paying counters or tapping tokens.
    CounterX,
    Forage,
    // D-1660 also uses this stage for a mandatory graveyard payment.
    // Keep the original name for earlier saves.
    ForageExile,
    Foraged,
}

/// Activating one mana ability that needs more than a tap (CR 605.3, 602.2): choices,
/// costs, then it resolves at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaFrame {
    pub player: PlayerId,
    pub source: ObjectId,
    pub ability: AbilityId,
    /// The type of the first mana it makes (from the option).
    pub mana: ManaType,
    /// What is being paid for, if anything: choices that would make it unpayable aren't
    /// offered (D-019).
    pub goal: Option<PayGoal>,
    pub stage: ManaStage,
    /// D-1159. This activation's X, separate from an outer cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_x: Option<u32>,
    pub sacrifice: Vec<ObjectId>,
    /// D-524, D-1455, D-1721. Production fixed by the chosen permanent.
    #[serde(
        default,
        rename = "exile_count",
        skip_serializing_if = "Option::is_none"
    )]
    pub material_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taps: Vec<ObjectId>,
    /// The floating mana chosen for the generic part of its cost, one per mana.
    pub paid: Vec<ManaType>,
    /// D-417. Choose after any hybrid colors and before the
    /// allocation of the remaining generic mana.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub black_paid: Option<u32>,
    /// D-402. Individual floating units chosen for this cost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spend: Vec<(ManaType, PoolKind)>,
    /// The types chosen for the mana it makes after the first.
    pub chosen: Vec<ManaType>,
    /// The source as it was when activated (for what it does if it is gone).
    pub lki: Option<crate::layers::Characteristics>,
    /// CR 106.12a (D-102): what tapping it for mana triggers, found as it is activated (its
    /// own cost may sacrifice it before it resolves: the triggers see it as it was).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<ExtraMana>,
}

/// CR 605.3b. Only the recipient chooses a color if the ability
/// offers them one. No priority is granted by these choices.
enum Recipient {
    Ready(PlayerId),
    ChoosePlayer(Vec<OptionDesc>),
    ChooseColor(PlayerId, Vec<OptionDesc>),
}

impl ManaFrame {
    fn land_at_resolution(&self, st: &GameState) -> bool {
        matches!(st.catalog.ability(self.ability), AbilityDef::Mana { .. })
            && land_source(
                st,
                self.source,
                self.lki.as_ref().is_some_and(|c| c.is(CardType::Land)),
            )
    }

    fn def(&self, st: &GameState) -> (Cost, ManaProduce, Option<Effect>) {
        match st.catalog.ability(self.ability) {
            AbilityDef::Mana {
                cost,
                produce,
                then,
                ..
            } => {
                let mut produce = produce.clone();
                if let Some(x) = self.counter_x {
                    match &mut produce {
                        ManaProduce::Counted { amount, .. }
                        | ManaProduce::CombinationCounted { amount, .. } => {
                            *amount = card_model::Amount::Fixed(x)
                        }
                        _ => unreachable!("validated variable mana"),
                    }
                }
                if matches!(produce, ManaProduce::SacrificedLand) && self.material_count == Some(0)
                {
                    produce = ManaProduce::Counted {
                        of: vec![self.mana],
                        amount: card_model::Amount::Fixed(0),
                    };
                }
                if let Some(n) = self.material_count
                    && produce.counts_sacrificed_value()
                    && let ManaProduce::Counted { amount, .. } = &mut produce
                {
                    *amount = card_model::Amount::Fixed(n);
                }
                // CR 608.2h, 605.3b. The simple tap path already
                // took a snapshot. For a mana ability with further
                // instructions, use its pre-sacrifice characteristics.
                if cost.sacrifice_self
                    && let Some(c) = &self.lki
                    && let ManaProduce::Counted { amount, .. } = &mut produce
                {
                    use card_model::Amount;
                    let n = match amount {
                        Amount::CountersOnThis(kind) => c
                            .counters
                            .iter()
                            .find(|(k, _)| k == kind)
                            .map_or(0, |(_, n)| *n),
                        Amount::AllCountersOnThis => c
                            .counters
                            .iter()
                            .fold(0u32, |sum, (_, n)| sum.saturating_add(*n)),
                        _ => unreachable!("validated sacrificed mana count"),
                    };
                    *amount = Amount::Fixed(n);
                }
                (cost.clone(), produce, then.clone())
            }
            AbilityDef::ExileHandForMana(mana) => (Cost::default(), ManaProduce::One(*mana), None),
            other => unreachable!("not a mana ability: {other:?}"),
        }
    }

    /// The way as it was offered (only valid before its costs are paid).
    fn way(&self, st: &GameState) -> ManaWay {
        let payee = self.goal.as_ref().and_then(PayGoal::spend_on);
        let way = find_way(
            st,
            self.player,
            self.source,
            (self.material_count != Some(0)).then_some(self.mana),
            Some(self.ability),
            payee,
        );
        match self.counter_x {
            Some(x) => way.with_x(x),
            None => way,
        }
    }

    /// CR 106.6, 605.3a. Units of the same type can differ in
    /// what they pay for or how long they last. Commit one at a
    /// time, simulating each candidate with default payments for
    /// the remainder to keep the enclosing cost payable (D-019).
    fn pool_choice(
        &mut self,
        st: &GameState,
        w: &ManaWay,
    ) -> Option<(ManaType, Vec<u32>, Vec<OptionDesc>)> {
        let p = self.player;
        if st.player(p).restricted_mana.is_empty()
            && st.player(p).rider_mana.is_empty()
            && st.player(p).origin_mana.is_empty()
        {
            return None;
        }
        let (req, generic) = payment(
            &w.cost,
            &self.paid,
            self.black_paid.unwrap_or(0),
            for_activation(st, p, w),
        );
        for t in ManaType::ALL {
            let mut need = req.specific[t.index()] + generic[t.index()];
            if need == 0 {
                continue;
            }
            let mut groups = activation_groups(st, p, t, eligible(&w.cost));
            for &(_, kind) in self.spend.iter().filter(|(m, _)| *m == t) {
                groups
                    .iter_mut()
                    .find(|g| g.kind == kind)
                    .expect("chosen group")
                    .amount -= 1;
                need -= 1;
            }
            while need > 0 {
                let available: Vec<_> = groups.iter().copied().filter(|g| g.amount > 0).collect();
                let choice = spend_is_a_choice(&available, need);
                // Explicitly commit nongeneric units and units carrying
                // delayed triggers, even without a spending choice.
                if !choice
                    && !available.iter().any(|g| match g.kind {
                        PoolKind::Restricted(i) => {
                            restriction(st, &st.player(p).restricted_mana[i as usize])
                                .cant_pay_generic
                        }
                        PoolKind::Rider(i) => super::cast::activation_trigger(
                            st,
                            &st.player(p).rider_mana[i as usize],
                        )
                        .is_some(),
                        _ => false,
                    })
                {
                    break;
                }
                let mut per_max = vec![0; groups.len()];
                for (i, g) in groups.iter().enumerate().filter(|(_, g)| g.amount > 0) {
                    self.spend.push((t, g.kind));
                    let selected = ActivationPayment {
                        symbols: self.black_paid.unwrap_or(0),
                        paid: &self.paid,
                        spend: &self.spend,
                        reserve: [0; 6],
                    };
                    let payable = match &self.goal {
                        None => symbol_reservations(st, p, w, selected).is_some(),
                        Some(goal) => {
                            choice_rank(st, p, goal, w, self.mana, &self.sacrifice, Some(selected))
                                .is_some()
                        }
                    };
                    if payable {
                        per_max[i] = 1;
                    }
                    self.spend.pop();
                }
                if choice && per_max.iter().sum::<u32>() > 1 {
                    let options = groups.iter().map(|g| g.kind.option(st, p, t)).collect();
                    return Some((t, per_max, options));
                }
                let index = per_max
                    .iter()
                    .position(|&max| max > 0)
                    .expect("affordable activation");
                self.spend.push((t, groups[index].kind));
                groups[index].amount -= 1;
                need -= 1;
            }
        }
        None
    }

    /// D-1139/1141. The tap is paid. A gift to another player
    /// or a partial reveal can leave the activator with fewer units.
    fn keeps_payment(&self, st: &GameState, mana: ManaType, own: u32, gift: bool) -> bool {
        let Some(goal) = self.goal.as_ref() else {
            return true;
        };
        let p = self.player;
        let mut payment = plan_input(st, p, goal);
        if own == 0 && !gift {
            return plan(&payment);
        }
        let basic = basic_at_resolution(st, self.source, self.lki.as_ref());
        let reduced = self
            .land_at_resolution(st)
            .then(|| land_output(st, p, basic, own.max(1)))
            .flatten();
        let mana = if reduced.is_some() {
            ManaType::Colorless
        } else {
            mana
        };
        if own > 0 {
            let units = reduced.unwrap_or_else(|| {
                production_scales(st, p)
                    .into_iter()
                    .filter(|&(_, only, _)| !only || basic)
                    .fold(own, |count, (_, _, n)| count.saturating_mul(n))
            });
            payment.pool.add(mana, units);
        }
        let produced = 1 << mana.index();
        for unit in &self.extras {
            let mask = unit.mask.unwrap_or(produced);
            if unit.to == p && (!unit.matching || mask & produced != 0) {
                payment
                    .floating
                    .extend(unit.contributors(st).map(|_| Have::both(mask)));
            }
        }
        for (_, mask) in plan_bonuses(
            st,
            &land_bonuses(st, p),
            p,
            own > 0 && self.land_at_resolution(st),
            produced,
            true,
            &self.extras,
        ) {
            payment.floating.push(Have::both(mask));
        }
        plan(&payment)
    }

    /// CR 608.2d, 605.3b. Tap first, choose the player, then let
    /// that player choose a color. The pending decision already
    /// stores the recipient, including across a save or nested cast.
    fn choose_recipient(
        &mut self,
        st: &GameState,
        produce: &ManaProduce,
        input: Option<Input>,
    ) -> Recipient {
        let p = self.player;
        let choose_color = matches!(produce, ManaProduce::AnyForPlayer);
        let recipient = if let Some(answer) = input {
            match answer.picked_one() {
                Some(OptionDesc::Player { player }) => *player,
                Some(OptionDesc::Mana { mana }) if choose_color => {
                    self.mana = *mana;
                    return Recipient::Ready(answer.decision.player);
                }
                _ => unreachable!("mana recipient or recipient's color"),
            }
        } else {
            // Never constrain another player's choices to rescue the
            // activator's payment. Even matching mana triggers may
            // depend on which color the recipient chooses.
            let gift_possible = if choose_color {
                produce
                    .options()
                    .into_iter()
                    .all(|m| self.keeps_payment(st, m, 0, true))
            } else {
                self.keeps_payment(st, self.mana, 0, true)
            };
            if gift_possible {
                let options: Vec<_> = st
                    .players
                    .iter()
                    .filter(|pl| !pl.has_lost)
                    .map(|pl| OptionDesc::Player { player: pl.id })
                    .collect();
                if options.len() > 1 {
                    return Recipient::ChoosePlayer(options);
                }
            }
            p
        };
        if choose_color {
            let options: Vec<_> = produce
                .options()
                .into_iter()
                .filter(|&mana| recipient != p || self.keeps_payment(st, mana, 1, false))
                .map(|mana| OptionDesc::Mana { mana })
                .collect();
            match options.as_slice() {
                [OptionDesc::Mana { mana }] => self.mana = *mana,
                [] => unreachable!("an offered mana ability keeps a legal color"),
                _ => return Recipient::ChooseColor(recipient, options),
            }
        }
        Recipient::Ready(recipient)
    }

    fn ask(self, kind: ChoiceKind, options: Vec<OptionDesc>) -> Flow {
        let p = self.player;
        Flow::ask_one(Frame::Mana(Box::new(self)), p, kind, options)
    }

    pub(crate) fn run(mut self, st: &mut GameState, mut input: Option<Input>) -> Flow {
        let p = self.player;
        loop {
            match self.stage {
                ManaStage::CounterX => {
                    let x = if let Some(inp) = input.take() {
                        if let crate::decision::Response::Number(x) = inp.response {
                            x
                        } else {
                            let Some(OptionDesc::AnnounceX { value }) = inp.picked_one() else {
                                unreachable!("activation X")
                            };
                            *value
                        }
                    } else {
                        let way = self.way(st);
                        let max = way.variable_max().expect("variable activation");
                        if let Some(goal) = &self.goal {
                            if way.tap_x {
                                let plan = plan_input(st, p, goal);
                                let w = plan
                                    .ways
                                    .iter()
                                    .find(|w| {
                                        w.id == self.source && w.ability == Some(self.ability)
                                    })
                                    .expect("offered token tap");
                                let options = (0..=w.variable_max().expect("tap"))
                                    .filter(|&x| taps_keep(&plan, &w.with_x(x), self.mana, &[]))
                                    .map(|value| OptionDesc::AnnounceX { value })
                                    .collect();
                                return self.ask(ChoiceKind::ChooseX, options);
                            }
                            // CR 601.2g–h. A second payment can require
                            // counters of the same kind from this source.
                            let options: Vec<_> = (0..=max)
                                .filter(|&x| {
                                    choice_rank(st, p, goal, &way.with_x(x), self.mana, &[], None)
                                        .is_some()
                                })
                                .map(|value| OptionDesc::AnnounceX { value })
                                .collect();
                            return self.ask(ChoiceKind::ChooseX, options);
                        }
                        if max > 0 {
                            return Flow::ask(
                                Frame::Mana(Box::new(self)),
                                p,
                                ChoiceKind::ChooseX,
                                Primitive::PickNumber { min: 0, max },
                                Vec::new(),
                            );
                        }
                        0
                    };
                    st.emit(crate::events::Event::XChosen {
                        object: self.source,
                        x,
                    });
                    self.counter_x = Some(x);
                    self.stage = if self.way(st).tap_x && x > 0 {
                        ManaStage::Taps
                    } else {
                        ManaStage::Pay
                    };
                }
                ManaStage::Taps => {
                    if let Some(inp) = input.take() {
                        let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                            unreachable!("a permanent to tap")
                        };
                        self.taps.push(*card);
                    }
                    let payment = self.goal.as_ref().map(|g| plan_input(st, p, g));
                    let offered = self.way(st);
                    // The outer activation's tap symbol is reserved in
                    // this snapshot, even for the very first choice.
                    let w = payment.as_ref().map_or(&offered, |plan| {
                        plan.ways
                            .iter()
                            .find(|way| way.id == self.source && way.ability == Some(self.ability))
                            .expect("the offered group tap")
                    });
                    let bound = self.counter_x.map(|x| w.with_x(x));
                    let w = bound.as_ref().unwrap_or(w);
                    let (n, ids) = w.taps.as_ref().expect("group tap cost");
                    if self.taps.len() == *n as usize {
                        self.stage = ManaStage::Pay;
                        continue;
                    }
                    let mut options = Vec::new();
                    for &card in ids {
                        if self.taps.contains(&card) {
                            continue;
                        }
                        self.taps.push(card);
                        if payment
                            .as_ref()
                            .is_none_or(|plan| taps_keep(plan, w, self.mana, &self.taps))
                        {
                            options.push(OptionDesc::Card { card });
                        }
                        self.taps.pop();
                    }
                    assert!(!options.is_empty(), "unpayable tap cost in mana activation");
                    return self.ask(ChoiceKind::TapForCost, options);
                }
                ManaStage::Forage => {
                    let w = self.way(st);
                    let food = if let Some(answer) = input.take() {
                        let Some(OptionDesc::PayCost { cost }) = answer.picked_one() else {
                            unreachable!("forage price")
                        };
                        cost.sacrifice.is_some()
                    } else {
                        let food =
                            sacrifice_choices(&w, self.goal.as_ref())
                                .into_iter()
                                .any(|ids| {
                                    self.goal.as_ref().is_none_or(|g| {
                                        choice_rank(st, p, g, &w, self.mana, &ids, None).is_some()
                                    })
                                });
                        let exile = can_exile_for_mana(st, p, &w, self.mana, self.goal.as_ref());
                        if food && exile {
                            return self.ask(
                                ChoiceKind::ChooseAdditionalCost,
                                [true, false]
                                    .map(|food| OptionDesc::PayCost {
                                        cost: alloc::boxed::Box::new(super::cast::forage_price(
                                            food,
                                        )),
                                    })
                                    .into(),
                            );
                        }
                        debug_assert!(food || exile);
                        food
                    };
                    self.stage = if food {
                        ManaStage::Sacrifice
                    } else {
                        ManaStage::ForageExile
                    };
                }
                ManaStage::ForageExile => {
                    let w = self.way(st);
                    let count = w.grave_cards;
                    if let Some(answer) = input.take() {
                        self.sacrifice
                            .extend(answer.picked().into_iter().map(|o| match o {
                                OptionDesc::Card { card } => *card,
                                _ => unreachable!("graveyard card"),
                            }));
                        if self.sacrifice.len() == count {
                            self.stage = ManaStage::Generic;
                            continue;
                        }
                    }
                    let cards = super::cast::graveyard_cost_cards(
                        st,
                        p,
                        self.goal.as_ref().and_then(|g| g.payee),
                    );
                    if let Some(g) = self.goal.as_ref()
                        && cards.len() > count
                        && let Some(search) = ExileSearch::new(st, p, &w, g, &cards)
                    {
                        let valid = |ids: &[ObjectId]| {
                            choice_rank(st, p, g, &w, self.mana, ids, None).is_some()
                        };
                        let mut options = Vec::new();
                        let mut chosen = self.sacrifice.clone();
                        for &card in &cards {
                            if chosen.contains(&card) {
                                continue;
                            }
                            chosen.push(card);
                            if search.completes(&mut chosen, &valid) {
                                options.push(OptionDesc::Card { card });
                            }
                            chosen.pop();
                        }
                        return self.ask(ChoiceKind::ExileFromGraveyard, options);
                    }
                    return Flow::ask(
                        Frame::Mana(alloc::boxed::Box::new(self)),
                        p,
                        ChoiceKind::ExileFromGraveyard,
                        Primitive::PickN {
                            min: count,
                            max: count,
                        },
                        cards
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    );
                }
                ManaStage::Foraged => {
                    triggers::detect_foraged(st, p);
                    self.stage = ManaStage::Types;
                }
                ManaStage::Sacrifice => {
                    if let Some(inp) = input.take() {
                        match inp.picked_one() {
                            Some(OptionDesc::Card { card }) => self.sacrifice = vec![*card],
                            other => unreachable!("{other:?}"),
                        }
                        self.stage = ManaStage::Generic;
                        continue;
                    }
                    let w = self.way(st);
                    if w.sac.is_none() {
                        self.stage = ManaStage::Generic;
                        continue;
                    }
                    let options: Vec<OptionDesc> = sacrifice_choices(&w, self.goal.as_ref())
                        .into_iter()
                        .filter(|sac| {
                            self.goal.as_ref().is_none_or(|g| {
                                choice_rank(st, p, g, &w, self.mana, sac, None).is_some()
                            })
                        })
                        .map(|sac| OptionDesc::Card { card: sac[0] })
                        .collect();
                    assert!(
                        !options.is_empty(),
                        "mana ability offered with nothing to pay"
                    );
                    return self.ask(
                        if w.discard {
                            ChoiceKind::Discard
                        } else if w.exile_creature {
                            ChoiceKind::ExilePermanents
                        } else {
                            ChoiceKind::Sacrifice
                        },
                        options,
                    );
                }
                ManaStage::Generic => {
                    if let Some(inp) = input.take() {
                        match inp.picked_one() {
                            Some(OptionDesc::Mana { mana }) => self.paid.push(*mana),
                            Some(OptionDesc::PayBlackWithLife { symbols }) => {
                                self.black_paid = Some(*symbols)
                            }
                            Some(OptionDesc::UseManaPool) => self.black_paid = Some(0),
                            other => unreachable!("{other:?}"),
                        }
                    }
                    let w = self.way(st);
                    let limit = life_symbols(st, p, &w);
                    let choose_life = limit > 0
                        && self.black_paid.is_none()
                        && self.paid.len() as u32 >= w.cost.hybrid_units();
                    let mode = for_activation(st, p, &w);
                    let hybrid = w.cost.hybrid_units();
                    if !choose_life && self.paid.len() as u32 >= hybrid && {
                        let (price, offset) = activation_price(
                            &w.cost,
                            &self.paid,
                            self.black_paid.unwrap_or(0),
                            mode,
                        );
                        self.paid.len() >= offset + price.generic as usize
                    } {
                        self.stage = ManaStage::Pay;
                        continue;
                    }
                    // Every complete way to pay that keeps the cost being paid payable
                    // (the colors for hybrid symbols first, then the generic part, each in
                    // a fixed order); the next mana is asked only if that is a real choice.
                    let pool = usable_pool(st, p, Some(SpendOn::FIXED));
                    let mut ranked = Vec::new();
                    let mut prices = Vec::new();
                    for (symbols, a) in activation_allocations(st, p, &w, &pool) {
                        if !a.starts_with(&self.paid)
                            || self.black_paid.is_some_and(|n| n != symbols)
                        {
                            continue;
                        }
                        let rank = match &self.goal {
                            None => 0,
                            Some(g) => match choice_rank(
                                st,
                                p,
                                g,
                                &w,
                                self.mana,
                                &self.sacrifice,
                                Some(ActivationPayment {
                                    symbols,
                                    paid: &a,
                                    spend: &[],
                                    reserve: [0; 6],
                                }),
                            ) {
                                Some(rank) => rank,
                                None => continue,
                            },
                        };
                        if choose_life {
                            prices.push((rank, symbols));
                        } else {
                            ranked.push((rank, a[self.paid.len()]));
                        }
                    }
                    if choose_life {
                        prices.sort_unstable();
                        let mut choices = Vec::new();
                        for (_, n) in prices {
                            if !choices.contains(&n) {
                                choices.push(n);
                            }
                        }
                        if let [n] = choices.as_slice() {
                            self.black_paid = Some(*n);
                            continue;
                        }
                        assert!(
                            !choices.is_empty(),
                            "approved mana ability needs a legal payment"
                        );
                        let options = choices
                            .into_iter()
                            .map(|symbols| {
                                if symbols == 0 {
                                    OptionDesc::UseManaPool
                                } else {
                                    OptionDesc::PayBlackWithLife { symbols }
                                }
                            })
                            .collect();
                        return self.ask(ChoiceKind::PayMana, options);
                    }
                    ranked.sort_unstable();
                    let mut next = Vec::new();
                    for (_, t) in ranked {
                        if !next.contains(&t) {
                            next.push(t);
                        }
                    }
                    match next.as_slice() {
                        [] => unreachable!("mana ability offered with no way to pay for it"),
                        [only] => self.paid.push(*only),
                        _ => {
                            let options = next
                                .into_iter()
                                .map(|mana| OptionDesc::Mana { mana })
                                .collect();
                            return self.ask(ChoiceKind::PayMana, options);
                        }
                    }
                }
                ManaStage::Pay => {
                    // CR 602.2h / 605.3a: pay the costs; then it resolves (CR 605.3b).
                    let w = self.way(st);
                    if let Some(inp) = input.take() {
                        let ChoiceKind::SpendMana { mana: t } = inp.decision.kind else {
                            unreachable!("mana activation spend")
                        };
                        let index = inp
                            .allocation()
                            .iter()
                            .position(|&n| n > 0)
                            .expect("one unit");
                        self.spend.push((
                            t,
                            activation_groups(st, p, t, eligible(&w.cost))[index].kind,
                        ));
                    }
                    if w.cost.total() > 0
                        && let Some((t, per_max, options)) = self.pool_choice(st, &w)
                    {
                        return Flow::ask(
                            Frame::Mana(alloc::boxed::Box::new(self)),
                            p,
                            ChoiceKind::SpendMana { mana: t },
                            Primitive::Allocate {
                                total: 1,
                                per_min: vec![0; options.len()],
                                per_max,
                            },
                            options,
                        );
                    }
                    self.lki = Some(chars(st, self.source));
                    super::cast::note_artifact_activation(st, p, self.source);
                    if self.def(st).0.discard_hand {
                        self.stage = ManaStage::Hand {
                            tap: w.tap,
                            sacrifice: true,
                            discard: true,
                        };
                        if w.life > 0 {
                            return Flow::Continue(vec![
                                Frame::Mana(alloc::boxed::Box::new(self)),
                                Frame::Apply(ApplyFrame::new(
                                    st,
                                    vec![Proposed::pay_life(p, w.life)],
                                )),
                            ]);
                        }
                        continue;
                    }
                    if w.untap.is_some() {
                        execute(
                            st,
                            GameAction::UntapTogether {
                                objects: vec![w.id],
                                cause: crate::events::TapCause::Cost,
                            },
                        );
                    }
                    if w.tap {
                        execute(
                            st,
                            GameAction::Tap {
                                object: self.source,
                                cause: crate::events::TapCause::Mana,
                            },
                        );
                    }
                    if self.def(st).0.exert_self {
                        execute(
                            st,
                            GameAction::Exert {
                                player: p,
                                object: self.source,
                                linked: None,
                            },
                        );
                    }
                    if !self.taps.is_empty() {
                        execute(
                            st,
                            GameAction::TapTogether {
                                cause: crate::events::TapCause::Cost,
                                objects: core::mem::take(&mut self.taps),
                            },
                        );
                    }
                    if w.cost.total() > 0 {
                        pay_for_mana(
                            st,
                            p,
                            &w,
                            ActivationPayment {
                                symbols: self.black_paid.unwrap_or(0),
                                paid: &self.paid,
                                spend: &self.spend,
                                reserve: [0; 6],
                            },
                        );
                    }
                    // D-1374. The actual removal is the resolving
                    // effect after mana production, never a cost.
                    if let Some(pay) = w.counters.filter(|c| !c.after_mana) {
                        pay.pay(st, p);
                    }
                    if w.limited {
                        execute(
                            st,
                            GameAction::NoteActivated {
                                source: self.source,
                                ability: self.ability,
                            },
                        );
                    }
                    if w.exile_creature {
                        self.material_count = Some(exile_amount(st, self.sacrifice[0]));
                    } else if w.counts_sacrifice(st) {
                        self.material_count = Some(chars(st, self.sacrifice[0]).mana_value());
                    }
                    let mut events: Vec<Proposed> = self
                        .sacrifice
                        .iter()
                        .chain(w.sacrificed_as_cost().then_some(&self.source))
                        .map(|&id| {
                            if w.exile_creature || w.exiles_graveyard(self.sacrifice.len()) {
                                Proposed::moving(id, Zone::Exile, MoveCause::Rule)
                            } else {
                                Proposed::moving(
                                    id,
                                    Zone::Graveyard,
                                    if w.discard {
                                        MoveCause::Discard
                                    } else {
                                        MoveCause::Sacrifice
                                    },
                                )
                            }
                        })
                        .collect();
                    if w.exile_hand {
                        st.emit(crate::Event::Revealed {
                            player: p,
                            cards: vec![self.source],
                        });
                        events.push(Proposed::moving(self.source, Zone::Exile, MoveCause::Rule));
                    }
                    // D-993. Pay before producing mana. An effect-only
                    // replacement does not modify this placement.
                    if let Some((kind, count)) = w.placement(st) {
                        events.push(Proposed::PutCounters {
                            object: w.id,
                            kind,
                            count,
                            by: Some(p),
                            from_effect: false,
                        });
                    }
                    for price in [w.life, 2 * self.black_paid.unwrap_or(0)] {
                        if price > 0 {
                            events.push(Proposed::pay_life(p, price));
                        }
                    }
                    self.stage = match st.catalog.ability(self.ability) {
                        AbilityDef::Mana {
                            produce: ManaProduce::CounterThenMana(kind),
                            ..
                        } => ManaStage::PutCounter(*kind),
                        _ if w.forage => ManaStage::Foraged,
                        _ => ManaStage::Types,
                    };
                    if !events.is_empty() {
                        let apply = Frame::Apply(ApplyFrame::new(st, events));
                        return Flow::Continue(vec![
                            Frame::Mana(alloc::boxed::Box::new(self)),
                            apply,
                        ]);
                    }
                }
                ManaStage::Hand {
                    tap,
                    sacrifice,
                    discard,
                } => {
                    // Pay each remaining cost separately. Discarding
                    // the hand is one simultaneous event (CR 701.9).
                    let hand = &st.zones.hands[p.index()];
                    let first = if !discard || hand.is_empty() {
                        false
                    } else if !sacrifice {
                        true
                    } else if let Some(inp) = input.take() {
                        matches!(inp.picked_one(), Some(OptionDesc::Accept))
                    } else {
                        return self.ask(
                            ChoiceKind::ManaDiscardFirst { before_tap: tap },
                            vec![OptionDesc::Accept, OptionDesc::Decline],
                        );
                    };
                    let events = if first {
                        self.stage = ManaStage::Hand {
                            tap,
                            sacrifice,
                            discard: false,
                        };
                        hand.iter()
                            .map(|&id| Proposed::moving(id, Zone::Graveyard, MoveCause::Discard))
                            .collect()
                    } else if tap {
                        execute(
                            st,
                            GameAction::Tap {
                                object: self.source,
                                cause: crate::events::TapCause::Mana,
                            },
                        );
                        self.stage = ManaStage::Hand {
                            tap: false,
                            sacrifice,
                            discard,
                        };
                        continue;
                    } else if sacrifice {
                        self.stage = ManaStage::Hand {
                            tap: false,
                            sacrifice: false,
                            discard,
                        };
                        vec![Proposed::moving(
                            self.source,
                            Zone::Graveyard,
                            MoveCause::Sacrifice,
                        )]
                    } else {
                        self.stage = ManaStage::Types;
                        continue;
                    };
                    return Flow::Continue(vec![
                        Frame::Mana(alloc::boxed::Box::new(self)),
                        Frame::Apply(ApplyFrame::new(st, events)),
                    ]);
                }
                ManaStage::PutCounter(kind) => {
                    self.stage = ManaStage::Types;
                    let event = charge_event(p, self.source, kind);
                    return Flow::Continue(vec![
                        Frame::Mana(Box::new(self)),
                        Frame::Apply(ApplyFrame::new(st, vec![event])),
                    ]);
                }
                ManaStage::Types => {
                    if let Some(inp) = input.take() {
                        match inp.picked_one() {
                            Some(OptionDesc::Mana { mana }) => self.chosen.push(*mana),
                            other => unreachable!("{other:?}"),
                        }
                    }
                    let (cost, produce, _) = self.def(st);
                    let masks: Vec<ManaMask> = match yields_now(
                        st,
                        p,
                        self.source,
                        self.ability,
                        &produce,
                        Some(self.mana),
                        None,
                    ) {
                        Yield::Units(v) => v.into_iter().skip(1).collect(),
                        Yield::One { .. } => Vec::new(),
                    };
                    let Some(&mask) = masks.get(self.chosen.len()) else {
                        self.stage = ManaStage::Produce;
                        continue;
                    };
                    let rest: Vec<ManaMask> = masks[self.chosen.len() + 1..].to_vec();
                    // A mandatory replacement changes the entire
                    // output. Every original choice leaves that
                    // same payable colorless production possible.
                    let reduced = cost.tap
                        && self.land_at_resolution(st)
                        && land_output(
                            st,
                            p,
                            basic_at_resolution(st, self.source, self.lki.as_ref()),
                            1 + masks.len() as u32,
                        )
                        .is_some();
                    let factor = if cost.tap {
                        let basic = basic_at_resolution(st, self.source, self.lki.as_ref());
                        production_scales(st, p)
                            .into_iter()
                            .filter(|&(_, only, _)| !only || basic)
                            .fold(1u32, |a, (_, _, n)| a.saturating_mul(n))
                    } else {
                        1
                    };
                    let usage = match st.catalog.ability(self.ability) {
                        AbilityDef::Mana { spend: Some(r), .. } if r.cant_pay_generic => {
                            ManaUse::NonGeneric
                        }
                        AbilityDef::Mana { spend: Some(_), .. } => ManaUse::GoalOnly,
                        _ => ManaUse::Both,
                    };
                    // CR 605.4a (D-102): what tapping it triggers adds once it has resolved
                    // — counted exactly as it was when the ability was offered
                    // (`ManaWay::plan_yield`): a fixed or chosen type is a unit of its own;
                    // "one mana of any type it produced" one of its types, only when each
                    // unit it makes is of one type (otherwise left uncounted there too).
                    let single = masks.iter().all(|m| m.count_ones() == 1);
                    let produced = masks.iter().fold(1 << self.mana.index(), |a, m| a | m);
                    let fixed = masks
                        .iter()
                        .filter(|m| m.count_ones() == 1)
                        .fold(1 << self.mana.index(), |a, m| a | m);
                    let mut extras: Vec<ManaMask> = self
                        .extras
                        .iter()
                        .filter(|u| {
                            u.to == p && (!u.matching || u.mask.is_some_and(|m| m & fixed != 0))
                        })
                        .flat_map(|u| u.contributors(st).map(move |_| u))
                        .filter_map(|u| match u.mask {
                            Some(m) => Some(m),
                            None => single.then_some(produced),
                        })
                        .collect();
                    extras.extend(
                        plan_bonuses(
                            st,
                            &land_bonuses(st, p),
                            p,
                            self.land_at_resolution(st),
                            fixed,
                            single,
                            &self.extras,
                        )
                        .into_iter()
                        .map(|(_, m)| m),
                    );
                    let next: Vec<ManaType> = types_in(mask)
                        .into_iter()
                        .filter(|&t| match &self.goal {
                            None => true,
                            Some(_) if reduced => true,
                            Some(g) => {
                                let mut inp = plan_input(st, p, g);
                                let mut made = vec![self.mana];
                                made.extend(self.chosen.iter().copied());
                                made.push(t);
                                for m in made {
                                    usage.add(&mut inp, m, factor);
                                }
                                for &m in &rest {
                                    inp.add_bundle(usage.unit(m), factor);
                                }
                                for &m in &extras {
                                    match types_in(m).as_slice() {
                                        [one] => inp.pool.add(*one, 1),
                                        _ => inp.floating.push(Have::both(m)),
                                    }
                                }
                                plan(&inp)
                            }
                        })
                        .collect();
                    match next.as_slice() {
                        [] => unreachable!("no type keeps the cost payable"),
                        [only] => self.chosen.push(*only),
                        _ => {
                            let options = next
                                .into_iter()
                                .map(|mana| OptionDesc::Mana { mana })
                                .collect();
                            return self.ask(ChoiceKind::ChooseColor, options);
                        }
                    }
                }
                ManaStage::Produce => {
                    let (cost, produce, then) = self.def(st);
                    let recipient = if matches!(
                        produce,
                        ManaProduce::ForPlayer(_) | ManaProduce::AnyForPlayer
                    ) {
                        match self.choose_recipient(st, &produce, input.take()) {
                            Recipient::Ready(player) => player,
                            Recipient::ChoosePlayer(options) => {
                                return self.ask(ChoiceKind::ChoosePlayer, options);
                            }
                            Recipient::ChooseColor(player, options) => {
                                return Flow::ask_one(
                                    Frame::Mana(Box::new(self)),
                                    player,
                                    ChoiceKind::ChooseColor,
                                    options,
                                );
                            }
                        }
                    } else {
                        p
                    };
                    let carries = matches!(
                        st.catalog.ability(self.ability),
                        AbilityDef::Mana { spend, riders, .. } if spend.is_some() || !riders.is_none()
                    );
                    let made: Vec<ManaType> = if matches!(produce, ManaProduce::DoublePool) {
                        let pool = full_pool(st, p);
                        ManaType::ALL
                            .into_iter()
                            .flat_map(|t| core::iter::repeat_n(t, pool.amounts[t.index()] as usize))
                            .collect()
                    } else if let ManaProduce::RevealForColorless { kind, each } = produce {
                        // CR 701.20a. Only the selected cards become public.
                        let revealed = if let Some(answer) = input.take() {
                            answer
                                .picked()
                                .into_iter()
                                .map(|option| match option {
                                    OptionDesc::Card { card } => *card,
                                    _ => unreachable!("a card in hand"),
                                })
                                .collect::<Vec<_>>()
                        } else {
                            let cards = reveal_choices(st, p, kind, None);
                            let max = cards.len();
                            if max > 0 {
                                let min = (0..=max)
                                    .find(|&n| {
                                        self.keeps_payment(
                                            st,
                                            self.mana,
                                            (n as u32).saturating_mul(u32::from(each)),
                                            false,
                                        )
                                    })
                                    .expect("an offered reveal keeps the payment possible");
                                return Flow::ask(
                                    Frame::Mana(alloc::boxed::Box::new(self)),
                                    p,
                                    ChoiceKind::RevealForMana,
                                    Primitive::PickN { min, max },
                                    cards
                                        .into_iter()
                                        .map(|card| OptionDesc::Card { card })
                                        .collect(),
                                );
                            }
                            Vec::new()
                        };
                        let count = revealed.len() * usize::from(each);
                        if count > 0 {
                            st.emit(crate::events::Event::Revealed {
                                player: p,
                                cards: revealed,
                            });
                        }
                        vec![ManaType::Colorless; count]
                    } else {
                        match yields_now(
                            st,
                            p,
                            self.source,
                            self.ability,
                            &produce,
                            Some(self.mana),
                            None,
                        ) {
                            // CR 106.5: mana of a type it can't make now is no mana.
                            Yield::One { mask, count } if mask & (1 << self.mana.index()) != 0 => {
                                vec![self.mana; count as usize]
                            }
                            Yield::One { .. } => Vec::new(),
                            Yield::Units(v) if v.is_empty() => Vec::new(),
                            Yield::Units(_) => {
                                let mut v = vec![self.mana];
                                v.extend(self.chosen.iter().copied());
                                v
                            }
                        }
                    };
                    let carried = carries.then_some(self.ability);
                    let chosen =
                        carried.and_then(|a| super::cast::restriction_choice(st, a, self.source));
                    // CR 106.12a. Check mana triggers against actual
                    // production after the land's activation costs.
                    let land = self.land_at_resolution(st);
                    let output = if cost.tap && land {
                        land_output(
                            st,
                            p,
                            basic_at_resolution(st, self.source, self.lki.as_ref()),
                            made.len() as u32,
                        )
                    } else {
                        None
                    };
                    let min_output = if recipient == p {
                        production_floor(
                            st,
                            p,
                            self.goal.as_ref(),
                            output,
                            &self.extras,
                            carried,
                            chosen,
                        )
                    } else {
                        0
                    };
                    if land {
                        for (source, mask) in land_bonuses(st, recipient) {
                            self.extras.push(ExtraMana {
                                origin: crate::mana::ManaOrigin::at(st, source, None),
                                source,
                                to: recipient,
                                mask: Some(mask),
                                matching: true,
                                was_land: chars(st, source).is(CardType::Land),
                                more: false,
                                per_subtype: None,
                            });
                        }
                    }
                    let extras = add_extras(
                        p,
                        core::mem::take(&mut self.extras),
                        if output.is_some() {
                            &[ManaType::Colorless]
                        } else {
                            &made
                        },
                        self.goal.clone(),
                        false,
                    );
                    let amount =
                        (made.len() as u32).saturating_mul(self.material_count.unwrap_or(1));
                    let rest = then.map(|effect| {
                        let mut frame = ResolveFrame::without_stack(
                            p,
                            self.source,
                            self.ability.card,
                            effect,
                            self.lki.clone(),
                        );
                        frame.after_production(amount);
                        Frame::Resolve(alloc::boxed::Box::new(frame))
                    });
                    let finished = rest.is_none();
                    let mut frames = Vec::new();
                    frames.extend(extras);
                    frames.extend(rest);
                    if cost.tap && !made.is_empty() {
                        frames.push(Frame::Apply(ApplyFrame::new(
                            st,
                            vec![Proposed::ProduceMana {
                                player: p,
                                recipient: (recipient != p).then_some(recipient),
                                source: self.source,
                                basic_land: basic_at_resolution(st, self.source, self.lki.as_ref()),
                                source_lki: self
                                    .lki
                                    .take()
                                    .filter(|_| !st.still_there(self.source))
                                    .map(alloc::boxed::Box::new),
                                units: made,
                                carried,
                                chosen,
                                factor: 1,
                                min_output,
                            }],
                        )));
                    } else {
                        // CR 109.2. A card exiled from hand was never a
                        // creature permanent or Treasure on the battlefield.
                        let origin = if matches!(
                            st.catalog.ability(self.ability),
                            AbilityDef::ExileHandForMana(_)
                        ) {
                            Default::default()
                        } else {
                            crate::mana::ManaOrigin::at(st, self.source, self.lki.as_ref())
                        };
                        for mana in made {
                            add_made(
                                st,
                                p,
                                carried,
                                chosen,
                                (self.source, origin),
                                mana,
                                self.material_count.unwrap_or(1),
                            );
                        }
                        if finished {
                            crate::triggers::mana_resolved(st, self.source, amount);
                        }
                    }
                    return Flow::Continue(frames);
                }
            }
        }
    }
}

#[test]
fn a_multi_name_sacrifice_must_leave_a_complete_disjoint_group() {
    let pool = [ObjectId(1), ObjectId(2), ObjectId(3), ObjectId(4)];
    let names = SacrificeNames(
        pool.into_iter()
            .zip(["Page // Ink", "Page", "Ink", "Wax"].map(String::from))
            .collect(),
    );
    assert_eq!(names.next_choices(&pool, 3, &[]), pool[1..]);
    assert_eq!(names.next_choices(&pool, 2, &pool[..1]), pool[3..]);
}

#[cfg(test)]
mod bundle_tests {
    use super::{ALL, Bundle, Demand, GENERIC, Have, ManaUse, Want, matching};

    #[test]
    fn waterbend_is_neither_regular_generic_mana_nor_a_filter_input() {
        let tap = ManaUse::Waterbend.unit(GENERIC);
        let slots = [
            (GENERIC, Demand::Outer, 1),
            (ALL | GENERIC, Demand::Outer, 1),
        ];
        let feasible =
            |wanted: &[Want], supply: &[Bundle]| matching(wanted, supply, Default::default(), 0);
        assert!(!feasible(&slots, &[(tap, 2)]));
        assert!(!feasible(
            &[(ALL | GENERIC, Demand::Activation, 1)],
            &[(tap, 1)]
        ));
        assert!(!feasible(&[(1, Demand::Outer, 1)], &[(tap, 1)]));
        // A single permanent can tap to produce mana or to
        // waterbend. It cannot satisfy both slots by itself.
        let both = Have::new(1, tap.activation | 1);
        assert!(!feasible(&slots, &[(both, 1)]));
        assert!(feasible(&slots, &[(both, 1), (tap, 1)]));
        assert!(feasible(&slots, &[(tap, 1), (both, 1)]));
    }

    // CR 106.6. Compare capacity matching with a search over
    // individual payments for small overlapping sets of uses.
    fn assign(want: &mut [Want], have: &mut [Bundle]) -> bool {
        let Some(i) = want.iter().position(|w| w.2 > 0) else {
            return true;
        };
        let (mask, purpose, _) = want[i];
        let cost = purpose != Demand::Outer;
        want[i].2 -= 1;
        let possible = (0..have.len()).any(|j| {
            let (unit, count) = have[j];
            if count == 0
                || (unit.artifact && purpose == Demand::FirstArtifact)
                || (unit.nongeneric && mask & GENERIC != 0)
                || (if cost { unit.activation } else { unit.goal }) & mask == 0
            {
                return false;
            }
            have[j].1 -= 1;
            let ok = assign(want, have);
            have[j].1 += 1;
            ok
        });
        want[i].2 += 1;
        possible
    }
    #[test]
    fn grouped_units_match_an_individual_assignment() {
        let mut seed = 407u32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed >> 16
        };
        for _ in 0..8192 {
            let mut want: [Want; 3] = core::array::from_fn(|_| {
                (
                    ((next() % 7) + 1) as _,
                    if next() & 1 == 0 {
                        Demand::Activation
                    } else {
                        Demand::Outer
                    },
                    next() % 2 + 1,
                )
            });
            let mut have: [Bundle; 4] = core::array::from_fn(|_| {
                (Have::new((next() % 8) as _, (next() % 8) as _), next() % 3)
            });
            assert_eq!(
                matching(&want, &have, Default::default(), 0),
                assign(&mut want, &mut have),
                "{want:?} {have:?}"
            );
            // D-1230. Retain the same prices, but also test a generic
            // slot and a unit prohibited from paying that slot.
            want[0].0 = ALL | GENERIC;
            have[0].0.nongeneric = true;
            assert_eq!(
                matching(&want, &have, Default::default(), 0),
                assign(&mut want, &mut have),
                "{want:?} {have:?}"
            );
            want[1].1 = Demand::FirstArtifact;
            have[1].0.artifact = true;
            assert_eq!(
                matching(&want, &have, Default::default(), 0),
                assign(&mut want, &mut have),
                "{want:?} {have:?}"
            );
        }
    }
}
