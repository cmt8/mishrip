//! A declaration of attackers or blockers judged as a whole (D-094). Rules text:
//! docs/rules-notes/508.1cd-509.1bc-701.15-requirements.md (CR 508.1c–d, 509.1b–c, 506.5,
//! 701.15, 702.111b).
//!
//! CR 508.1d / 509.1c (2026-11-06): a declaration is legal iff no restriction is disobeyed and
//! the number of requirements obeyed is the maximum possible without disobeying a restriction.
//! The engine still asks one creature at a time (spec §8.5); [`Rules`] is what it judges each
//! answer with — and what a client is given (`PlayerView::declaration_rules`) to plan with and
//! to explain a plan that breaks a rule. Plain data and pure functions: no `GameState`.
//!
//! Each creature's choices are the ones legal for it alone (who it may attack, which attackers
//! it may block); what depends on the others is here: how many requirements each choice obeys,
//! "can't attack alone" (CR 506.5), menace (CR 702.111b) and "must be blocked if able". The
//! maximum is found without enumerating declarations: directly for attacks; for blocks by a
//! small min-cost flow, branching only on attackers it would block with too few creatures.

//!
//! # What a host can expect (D-099)
//!
//! A `step` that asks a declaration question runs [`Rules::legal`] once: nothing when no
//! requirement or restriction is in force ([`Rules::plain`]), a closed form for attacks
//! (O(n)) without costs or limits, and for blocks one min-cost flow per answer considered.
//! Attacks with costs or limits retain only the least cost for each reachable combination
//! of scores, counts and allowances used (D-431). With blocking requirements
//! and attackers requiring groups of blockers (e.g. menace), add a search over such attackers
//! that is exponential in the worst case. Measured (release, whole declarations, every
//! question; `tests/declaration_work.rs`): over 200 random and 150 heuristic forge-4p games
//! (18,128 declarations) the most work was 52 search nodes / 67 flows and the slowest
//! declaration 0.37 ms; in games where every player has three each of seven creatures with
//! every requirement and restriction built, at most 284 nodes and 3.8 ms. Synthetic boards
//! built to be bad (20–40 menace attackers against as many blockers that all must block) take
//! seconds; [`Rules::legal_with_work`] reports the work of a check, for a host that wants to
//! watch. The engine has no clock and a `step` can't be interrupted.

mod multiblock;

use crate::decision::OptionDesc;
use crate::ids::{ObjectId, PlayerId};
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// Which declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Attackers,
    Blockers,
}

/// Why a creature has a requirement or a restriction, for showing (D-094).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Duty {
    /// "Attacks each combat if able": an ability, or a lasting effect, of `source`.
    AttacksIfAble { source: ObjectId },
    /// Goaded by `by` (CR 701.15b): attacks each combat if able, and attacks a player other
    /// than `by` if able — two requirements.
    Goaded { by: PlayerId },
    /// "Can't attack alone" (CR 506.5): an ability of `source`.
    CantAttackAlone { source: ObjectId },
    /// "Blocks each combat if able": an ability, or a lasting effect, of `source`.
    BlocksIfAble { source: ObjectId },
    /// Blocks `attacker` if able: an effect of `source` ("target creature blocks this creature
    /// this turn if able"), or `attacker`'s own "all creatures able to block it do so".
    BlocksAttackerIfAble {
        attacker: ObjectId,
        source: ObjectId,
    },
    /// CR 702.141. Attack this player this turn if able.
    AttacksPlayerIfAble { player: PlayerId },
    /// CR 508.1d. Attack a player other than this one if able.
    AttacksOtherPlayerIfAble { other_than: PlayerId },
    /// CR 506.5. If it attacks, it is the sole declared attacker.
    CanOnlyAttackAlone { source: ObjectId },
    /// CR 506.5. Another creature must block, possibly a different attacker.
    CantBlockAlone { source: ObjectId },
    /// D-2105. Once anyone attacks, all attack if able. The flag
    /// records whether an empty declaration was independently legal.
    JoinAttack {
        source: ObjectId,
        may_stay_home: bool,
    },
    /// One requirement, satisfied by any opposing life leader.
    AttacksHighestLifeOpponentIfAble { source: ObjectId },
}

/// One thing a creature may do, and how many requirements doing it obeys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub option: OptionDesc,
    pub obeys: u32,
    /// The generic cost to attack or block this way, added up over
    /// every such ability (CR 508.1h, 509.1d). 0: nothing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: u32,
    /// CR 107.4f, 508.1h. Per-attack Phyrexian symbols, additional to generic mana.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phyrexian: Vec<card_model::Color>,
}

impl Choice {
    pub fn taxed(&self) -> bool {
        self.cost > 0 || !self.phyrexian.is_empty()
    }
}

/// A creature of the declaration, in the order it is (or was) asked about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Creature {
    pub creature: ObjectId,
    /// What it may do (each legal for it alone). Not attacking / not blocking obeys none of
    /// its requirements.
    pub choices: Vec<Choice>,
    /// Cannot be declared alone in this step (CR 506.5, 508.1c, 509.1b).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub alone: bool,
    /// Its requirements and restrictions, including any solo restriction used by the judge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duties: Vec<Duty>,
    /// How much less generic mana the player can pay if it attacks: a creature without
    /// vigilance is tapped as it is declared (CR 508.1f), before costs to attack are paid
    /// (508.1i–j), so it can't tap for mana then (D-099). Counted only when something costs.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mana: u32,
}

impl Creature {
    fn only_alone(&self) -> bool {
        self.duties
            .iter()
            .any(|d| matches!(d, Duty::CanOnlyAttackAlone { .. }))
    }
}

/// An attacking creature, as the blockers' declaration sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attacker {
    pub attacker: ObjectId,
    /// CR 702.111b: it can't be blocked except by two or more creatures.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub menace: bool,
    /// CR 509.1b. Bounds on a positive number of blockers.
    /// A maximum below the minimum rules out every block.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub min_blockers: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_blockers: Option<u32>,
    /// "Must be blocked if able": requirements obeyed when at least one creature blocks it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub must_be_blocked: u32,
}

impl Attacker {
    fn minimum(&self) -> u32 {
        self.min_blockers.max(if self.menace { 2 } else { 1 })
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// CR 802.3a, 802.4b. A declaration limit counts all creatures,
/// or those attacking a particular player or permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    pub defender: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planeswalker: Option<ObjectId>,
    pub max: u32,
}

impl Limit {
    fn counts(self, option: &OptionDesc) -> bool {
        self.defender
            .is_none_or(|p| matches!(option,OptionDesc::Attack{defender,..} if *defender==p))
            && self.planeswalker.is_none_or(|id|matches!(option,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==id))
    }
}

/// One player's declaration (D-094): every creature it asks about, in order, and — for
/// blockers — the attackers it may block. A blocker may have several
/// consecutive answer slots with identical choices (D-667).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    pub kind: Kind,
    pub creatures: Vec<Creature>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attackers: Vec<Attacker>,
    /// The most generic mana the declaring player can pay now, mana abilities included
    /// (CR 508.1i–j; D-099) — what the total cost of the declaration may come to. Only
    /// worked out (and only meaningful) when some choice has a cost.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub budget: u32,
    /// D-899. Additional feasibility information only for mixed prices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prices: Option<AttackPrices>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Limit>,
}

/// CR 508.1f,h–j. Classify equivalent tap sources and keep only the
/// affordable combinations of tapped counts, symbols and generic mana.
/// Clients get no private cards or mana abilities from the planner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttackPrices {
    pub(crate) groups: Vec<Option<usize>>,
    pub(crate) rows: Vec<(Demand, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Demand {
    pub(crate) tapped: Vec<u32>,
    pub(crate) symbols: [u32; 5],
}

/// CR 508.1h. Combine all generic and Phyrexian costs once.
pub fn attack_price(generic: u32, symbols: &[card_model::Color]) -> card_model::ManaCost {
    let mut total = Demand::default();
    for color in symbols {
        total.symbols[*color as usize] += 1;
    }
    total.cost(generic)
}

impl Demand {
    pub(crate) fn add(&mut self, group: Option<usize>, choice: &Choice) {
        if let Some(g) = group {
            if self.tapped.len() <= g {
                self.tapped.resize(g + 1, 0);
            }
            self.tapped[g] += 1;
        }
        for color in &choice.phyrexian {
            self.symbols[*color as usize] += 1;
        }
    }

    pub(crate) fn cost(&self, generic: u32) -> card_model::ManaCost {
        let mut symbols = Vec::new();
        if generic > 0 {
            symbols.push(card_model::ManaSymbol::Generic(generic));
        }
        for (c, n) in card_model::Color::ALL.into_iter().zip(self.symbols) {
            symbols.extend(core::iter::repeat_n(
                card_model::ManaSymbol::Phyrexian(c),
                n as usize,
            ));
        }
        card_model::ManaCost { symbols }
    }
}

impl AttackPrices {
    fn allows(&self, demand: &Demand, generic: u64) -> bool {
        self.rows
            .binary_search_by(|(d, _)| d.cmp(demand))
            .ok()
            .is_some_and(|index| generic <= u64::from(self.rows[index].1))
    }
}

/// Equivalent partial attacks need only their smallest mana demand.
/// The attacker count is capped at two for "can't attack alone".
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct AttackState {
    obeyed: u32,
    count: u8,
    alone: bool,
    only_alone: bool,
    paid: bool,
    // None coalesces free attacks outside the mixed price table.
    demand: Option<Demand>,
    used: Vec<u32>,
}

/// An answer about one creature: `None` = it doesn't attack (block); `Some(i)` = its
/// `choices[i]`.
pub type Answer = Option<usize>;

/// Why a whole declaration is illegal (D-094).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    /// The plan doesn't say what every creature does, or names what it can't do.
    NotAChoice { creature: ObjectId },
    /// CR 506.5, 508.1c, 509.1b. It cannot be the only creature declared.
    Alone { creature: ObjectId },
    /// CR 702.111b: blocked by exactly one creature.
    Menace { attacker: ObjectId },
    /// CR 508.1d / 509.1c: it obeys `obeyed` requirements; a legal declaration obeys
    /// `possible`.
    Requirements { obeyed: u32, possible: u32 },
    /// CR 508.1j, 118.3: its costs to attack come to `cost`; the player can pay `budget`.
    CantPay { cost: u32, budget: u32 },
    /// CR 107.4f, 508.1f,h–j. The selected attackers leave no way to pay.
    CantPaySymbols { cost: card_model::ManaCost },
    /// CR 509.1b. A positive number outside this attacker's bounds.
    BlockerCount {
        attacker: ObjectId,
        actual: u32,
        min: u32,
        max: Option<u32>,
    },
    /// CR 508.1c, 509.1b. Too many attackers or blockers.
    TooMany { limit: Limit, actual: u32 },
    /// CR 508.1c. Can only attack alone, yet others attack too.
    NotAlone { creature: ObjectId },
}

/// How much searching a check took (D-099): nodes of the group search opened (each one
/// relaxed problem) and flows solved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub nodes: u64,
    pub flows: u64,
}

impl core::ops::AddAssign for Work {
    fn add_assign(&mut self, o: Work) {
        self.nodes += o.nodes;
        self.flows += o.flows;
    }
}

#[derive(Default)]
struct Tally {
    nodes: core::cell::Cell<u64>,
    flows: core::cell::Cell<u64>,
}

impl Tally {
    fn node(&self) {
        self.nodes.set(self.nodes.get() + 1);
    }
    fn flow(&self) {
        self.flows.set(self.flows.get() + 1);
    }
}

/// What one creature may answer given the answers so far, so that a legal declaration is
/// still possible: "no", and each of its choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Legal {
    pub none: bool,
    pub choices: Vec<bool>,
}

impl Rules {
    /// Nothing to judge: no requirement, no "can't attack alone", no blocker counts — every choice
    /// of every creature is legal whatever the others do.
    pub fn plain(&self) -> bool {
        self.limits.is_empty()
            && self.creatures.iter().all(|c| {
                !c.alone && !c.only_alone() && c.choices.iter().all(|x| x.obeys == 0 && !x.taxed())
            })
            && self
                .attackers
                .iter()
                .all(|a| a.minimum() == 1 && a.max_blockers.is_none() && a.must_be_blocked == 0)
    }

    fn attacker_index(&self, c: &Creature, choice: usize) -> Option<usize> {
        match c.choices.get(choice).map(|x| &x.option) {
            Some(OptionDesc::Block { attacker, .. }) => {
                self.attackers.iter().position(|a| a.attacker == *attacker)
            }
            _ => None,
        }
    }

    /// The most requirements a declaration can obey without breaking a restriction, with
    /// the creatures in `fixed` (`Some(answer)`, by index of `creatures`) answered as given
    /// and the rest free. `None`: no declaration agreeing with `fixed` breaks no restriction.
    pub fn best(&self, fixed: &[Option<Answer>]) -> Option<u32> {
        self.best_with(fixed, &Tally::default())
    }

    fn best_with(&self, fixed: &[Option<Answer>], t: &Tally) -> Option<u32> {
        let at = |i: usize| fixed.get(i).copied().flatten();
        match self.kind {
            Kind::Attackers => self.best_attack(&at, t),
            Kind::Blockers => self.best_block(&at, t),
        }
    }

    /// CR 508.1c–d: the creatures' requirements are independent (each its own best choice)
    /// but for "can't attack alone", which matters only when exactly one creature would
    /// attack: then another that may attack is added (it obeys no fewer), or that one stays.
    fn best_attack(&self, at: &dyn Fn(usize) -> Option<Answer>, t: &Tally) -> Option<u32> {
        t.node();
        if self.needs_table() {
            // CR 508.1d. Requirements never force a payment.
            return self.attack_table(at, false, &[]);
        }
        let mut value = 0;
        let mut must = Vec::new(); // attacking in the best declaration
        let mut filler = false; // a free creature that may attack, at no loss
        for (i, c) in self.creatures.iter().enumerate() {
            match at(i) {
                Some(None) => {}
                Some(Some(j)) => {
                    value += c.choices.get(j)?.obeys;
                    must.push(i);
                }
                None => {
                    let best = c.choices.iter().map(|x| x.obeys).max();
                    match best {
                        None => {}
                        Some(0) => filler = true,
                        Some(b) => {
                            value += b;
                            must.push(i);
                        }
                    }
                }
            }
        }
        if let [s] = must[..]
            && self.creatures[s].alone
            && !filler
        {
            match at(s) {
                // It stays home: its requirements aren't obeyed.
                None => {
                    value -= self.creatures[s]
                        .choices
                        .iter()
                        .map(|x| x.obeys)
                        .max()
                        .unwrap_or(0)
                }
                Some(_) => return None,
            }
        }
        Some(value)
    }

    /// An attacker limit can also depend on which creature attacks.
    fn needs_table(&self) -> bool {
        !self.limits.is_empty()
            || self
                .creatures
                .iter()
                .any(|c| c.only_alone() || c.choices.iter().any(Choice::taxed))
    }

    /// CR 508.1c–d,f,h–j. Extend one creature at a time. For
    /// each reachable combination of requirements, paid status,
    /// lone attacker status and limits used, retain the least
    /// mana needed. A nonvigilant attacker cannot tap to pay a
    /// tax, but a declaration paying nothing needs no mana.
    fn attack_table(
        &self,
        at: &dyn Fn(usize) -> Option<Answer>,
        may_pay: bool,
        group: &[bool],
    ) -> Option<u32> {
        let start = AttackState {
            demand: self
                .prices
                .as_ref()
                .filter(|_| may_pay)
                .map(|_| Demand::default()),
            used: vec![0; self.limits.len()],
            ..AttackState::default()
        };
        let mut table = BTreeMap::from([(start, 0u64)]);
        for (i, c) in self.creatures.iter().enumerate() {
            let fixed = at(i);
            let mut next = BTreeMap::new();
            let only_alone = c.only_alone();
            for (state, need) in table {
                // CR 508.1c. Exclude a second declared attacker in
                // either order, regardless of the two destinations.
                if group.get(i) != Some(&false)
                    && fixed != Some(None)
                    && !state.only_alone
                    && !(only_alone && state.count > 0)
                {
                    for (k, x) in c.choices.iter().enumerate() {
                        if fixed.is_some_and(|a| a != Some(k)) || (!may_pay && x.taxed()) {
                            continue;
                        }
                        let mut after = state.clone();
                        let fits = self
                            .limits
                            .iter()
                            .zip(&mut after.used)
                            .all(|(limit, used)| {
                                *used += u32::from(limit.counts(&x.option));
                                *used <= limit.max
                            });
                        if !fits {
                            continue;
                        }
                        after.obeyed += x.obeys;
                        after.alone = state.count == 0 && c.alone;
                        after.only_alone = only_alone;
                        after.count = (state.count + 1).min(2);
                        after.paid |= x.taxed();
                        let mut wanted = need + u64::from(x.cost);
                        if let Some(prices) = self.prices.as_ref().filter(|_| may_pay) {
                            let known = after.demand.as_mut().is_some_and(|d| {
                                d.add(prices.groups[i], x);
                                prices.allows(d, wanted)
                            });
                            if !known {
                                if after.paid {
                                    continue;
                                }
                                // This free combination and every extension
                                // fall beyond the bounded planner frontier.
                                after.demand = None;
                            }
                        } else {
                            wanted += u64::from(c.mana);
                            if after.paid && wanted > u64::from(self.budget) {
                                continue;
                            }
                        }
                        let slot = next.entry(after).or_insert(wanted);
                        *slot = (*slot).min(wanted);
                    }
                }
                if group.get(i) != Some(&true) && fixed.flatten().is_none() {
                    let slot = next.entry(state).or_insert(need);
                    *slot = (*slot).min(need);
                }
            }
            table = next;
        }
        table.keys().filter(|s| !s.alone).map(|s| s.obeyed).max()
    }

    // D-2105. All candidates share the same conditional duty.
    fn empty_alternative(&self) -> bool {
        self.kind == Kind::Attackers
            && self.creatures.first().is_some_and(|c| {
                c.duties.iter().any(|d| {
                    matches!(
                        d,
                        Duty::JoinAttack {
                            may_stay_home: true,
                            ..
                        }
                    )
                })
            })
    }

    /// CR 508.1a–d. Constrain membership and destination independently.
    /// The required score is always that of the unconstrained declaration
    /// without forced payments. Either prefix may be incomplete.
    pub(crate) fn attack_group_possible(
        &self,
        group: &[bool],
        answers: &[Answer],
        may_pay: bool,
    ) -> bool {
        if self.empty_alternative() && !group.contains(&true) && answers.iter().all(Option::is_none)
        {
            return true;
        }
        let Some(goal) = self.best(&[]) else {
            return false;
        };
        self.attack_table(&|i| answers.get(i).copied(), may_pay, group)
            .is_some_and(|score| score >= goal)
    }

    /// D-940. Only uniform costs to block are supported. Tapping a
    /// blocker for mana doesn't prevent it from blocking (CR 509.1e,g).
    fn paid_blocks(&self) -> Option<u32> {
        let price = self.creatures.first()?.choices.first()?.cost;
        self.budget.checked_div(price)
    }

    fn block_limit(&self) -> Option<u32> {
        self.limits
            .iter()
            .map(|l| l.max)
            .chain(self.paid_blocks())
            .min()
    }

    /// No block obeys a requirement, or every block requires an
    /// optional payment (CR 509.1c). Only blocker counts matter.
    fn weightless(&self) -> bool {
        self.paid_blocks().is_some()
            || self
                .creatures
                .iter()
                .all(|c| c.choices.iter().all(|x| x.obeys == 0))
                && self.attackers.iter().all(|a| a.must_be_blocked == 0)
    }

    /// CR 509.1b with no blocking requirements. A partial plan
    /// may not exceed any maximum. Fill the remaining minima of
    /// already blocked attackers using one bipartite flow. The
    /// remaining creatures can stay out of combat.
    fn bounds_feasible(&self, at: &dyn Fn(usize) -> Option<Answer>, t: &Tally) -> bool {
        t.flow();
        let fixed = self.fixed_blockers(at);
        let mut need = vec![0i64; self.attackers.len()];
        for (j, a) in self.attackers.iter().enumerate() {
            let n = fixed[j];
            if n == 0 {
                continue;
            }
            let min = a.minimum();
            if a.max_blockers.is_some_and(|max| n.max(min) > max) {
                return false;
            }
            need[j] = i64::from(min.saturating_sub(n));
        }
        let total: i64 = need.iter().sum();
        if self
            .block_limit()
            .is_some_and(|max| total + i64::from(fixed.iter().sum::<u32>()) > i64::from(max))
        {
            return false;
        }
        if total == 0 {
            return true;
        }
        let n = self.creatures.len();
        let m = self.attackers.len();
        let (src, sink) = (0, 1 + n + m);
        let mut g = Flow::new(2 + n + m);
        for (i, c) in self.creatures.iter().enumerate() {
            if at(i).is_some() {
                continue;
            }
            g.edge(src, 1 + i, 1, 0);
            for k in 0..c.choices.len() {
                if let Some(j) = self.attacker_index(c, k)
                    && need[j] > 0
                {
                    g.edge(1 + i, 1 + n + j, 1, 0);
                }
            }
        }
        for (j, d) in need.iter().enumerate() {
            if *d > 0 {
                g.edge(1 + n + j, sink, *d, 0);
            }
        }
        g.run(src, sink, total).0 == total
    }

    /// CR 509.1b–c: the most requirements obeyed by blocks within the blocker limits.
    fn best_block(&self, at: &dyn Fn(usize) -> Option<Answer>, t: &Tally) -> Option<u32> {
        if self.weightless() && !self.multiple() && !self.creatures.iter().any(|c| c.alone) {
            // Every answer must name a choice the creature has.
            let ok = self.creatures.iter().enumerate().all(|(i, c)| match at(i) {
                Some(Some(k)) => k < c.choices.len(),
                _ => true,
            });
            return (ok && self.bounds_feasible(at, t)).then_some(0);
        }
        let m = self.attackers.len();
        let mut forced = vec![Group::Free; m];
        for (j, a) in self.attackers.iter().enumerate() {
            if a.minimum() == 1 {
                forced[j] = Group::Plain;
            }
        }
        let fixed = self.fixed_blockers(at);
        let class = self.classes(at, &fixed);
        let mut best = None;
        self.branch(at, &forced, &fixed, &class, &mut best, t);
        best
    }

    /// How many creatures `at` answers as blocking each attacker.
    fn fixed_blockers(&self, at: &dyn Fn(usize) -> Option<Answer>) -> Vec<u32> {
        let mut n = vec![0u32; self.attackers.len()];
        for (i, c) in self.creatures.iter().enumerate() {
            if let Some(Some(k)) = at(i)
                && let Some(j) = self.attacker_index(c, k)
            {
                n[j] += 1;
            }
        }
        n
    }

    /// Interchangeable attackers have the same bounds and the same duties obeyed by
    /// blocking them for every creature not answered yet, none answered as blocking them,
    /// the same "must be blocked". `class[j]` is the first such attacker (`None` for one an
    /// answer blocks, or without a minimum above one).
    fn classes(&self, at: &dyn Fn(usize) -> Option<Answer>, fixed: &[u32]) -> Vec<Option<usize>> {
        let column = |j: usize| -> Vec<Option<u32>> {
            self.creatures
                .iter()
                .enumerate()
                .map(|(i, c)| match at(i) {
                    Some(_) => None,
                    None => c
                        .choices
                        .iter()
                        .enumerate()
                        .find(|(k, _)| self.attacker_index(c, *k) == Some(j))
                        .map(|(_, x)| x.obeys),
                })
                .collect()
        };
        let cols: Vec<Vec<Option<u32>>> = (0..self.attackers.len()).map(column).collect();
        (0..self.attackers.len())
            .map(|j| {
                let a = &self.attackers[j];
                (a.minimum() > 1 && fixed[j] == 0).then(|| {
                    (0..=j)
                        .find(|&x| {
                            let b = &self.attackers[x];
                            b.minimum() == a.minimum()
                                && b.max_blockers == a.max_blockers
                                && fixed[x] == 0
                                && b.must_be_blocked == a.must_be_blocked
                                && cols[x] == cols[j]
                        })
                        .unwrap_or(j)
                })
            })
            .collect()
    }

    /// The two children of a branch on attacker `j` (D-094). Interchangeable attackers are
    /// opened in order: closing one closes the later ones of its class, opening one opens the
    /// earlier ones — any declaration can be rearranged so (symmetry breaking; exact).
    fn split(forced: &[Group], class: &[Option<usize>], j: usize, state: Group) -> Vec<Group> {
        let mut f = forced.to_vec();
        f[j] = state;
        if let Some(c) = class[j] {
            for x in 0..f.len() {
                let after = x > j;
                let same = class[x] == Some(c) && f[x] == Group::Free;
                if same && ((state == Group::None && after) || (state == Group::Blocked && x < j)) {
                    f[x] = state;
                }
            }
        }
        f
    }

    /// Try extending a partial block first. An attacker with no
    /// assigned blockers so far most often stays unblocked.
    fn cases(fixed: u32) -> [Group; 2] {
        if fixed > 0 {
            [Group::Blocked, Group::None]
        } else {
            [Group::None, Group::Blocked]
        }
    }

    /// Can a declaration agreeing with `at` obey `target` requirements without breaking a
    /// restriction (D-094)? `target` is the most any declaration can, so this is a search for
    /// one, not an optimisation: it stops at the first, and drops every branch whose relaxed
    /// best is below `target`.
    fn reaches(&self, at: &dyn Fn(usize) -> Option<Answer>, target: u32, t: &Tally) -> bool {
        match self.kind {
            Kind::Attackers if self.needs_table() => {
                t.node();
                self.attack_table(at, true, &[])
                    .is_some_and(|best| best >= target)
            }
            Kind::Attackers => self.best_attack(at, t) == Some(target),
            Kind::Blockers => {
                if self.weightless() {
                    return target == 0 && self.best_block(at, t) == Some(0);
                }
                let forced: Vec<Group> = self
                    .attackers
                    .iter()
                    .map(|a| {
                        if a.minimum() > 1 {
                            Group::Free
                        } else {
                            Group::Plain
                        }
                    })
                    .collect();
                let fixed = self.fixed_blockers(at);
                let class = self.classes(at, &fixed);
                self.search(at, &forced, &fixed, &class, target, t)
            }
        }
    }

    fn search(
        &self,
        at: &dyn Fn(usize) -> Option<Answer>,
        forced: &[Group],
        fixed: &[u32],
        class: &[Option<usize>],
        target: u32,
        t: &Tally,
    ) -> bool {
        t.node();
        let Some((value, counts)) = self.flow(at, forced, t) else {
            return false;
        };
        if value < target {
            return false;
        }
        match (0..forced.len()).find(|&j| {
            forced[j] == Group::Free && counts[j] > 0 && counts[j] < self.attackers[j].minimum()
        }) {
            None => true,
            Some(j) => Self::cases(fixed[j]).into_iter().any(|state| {
                let f = Self::split(forced, class, j, state);
                self.search(at, &f, fixed, class, target, t)
            }),
        }
    }

    /// Branch when the relaxed optimum assigns a positive number
    /// below one attacker's minimum. Every valid solution either
    /// leaves that attacker unblocked or reaches its full minimum.
    fn branch(
        &self,
        at: &dyn Fn(usize) -> Option<Answer>,
        forced: &[Group],
        fixed: &[u32],
        class: &[Option<usize>],
        best: &mut Option<u32>,
        t: &Tally,
    ) {
        t.node();
        let Some((value, counts)) = self.flow(at, forced, t) else {
            return;
        };
        if best.is_some_and(|b| value <= b) {
            return;
        }
        match (0..forced.len()).find(|&j| {
            forced[j] == Group::Free && counts[j] > 0 && counts[j] < self.attackers[j].minimum()
        }) {
            None => *best = Some(value),
            Some(j) => {
                for state in Self::cases(fixed[j]) {
                    let f = Self::split(forced, class, j, state);
                    self.branch(at, &f, fixed, class, best, t);
                }
            }
        }
    }

    /// The relaxed best respects all upper bounds and the lower
    /// bounds forced so far. Return its value and the blocker counts.
    fn flow(
        &self,
        at: &dyn Fn(usize) -> Option<Answer>,
        forced: &[Group],
        t: &Tally,
    ) -> Option<(u32, Vec<u32>)> {
        // CR 506.5. The legal plans either use no restricted
        // creature or declare at least two distinct blockers. Both
        // sets participate in maximizing requirements (CR 509.1c).
        let unrestricted = self.block_flow(at, forced, t, false);
        if !self.creatures.iter().any(|c| c.alone) {
            return unrestricted;
        }
        unrestricted
            .into_iter()
            .chain(self.block_flow(at, forced, t, true))
            .max_by_key(|(value, _)| *value)
    }

    fn block_flow(
        &self,
        at: &dyn Fn(usize) -> Option<Answer>,
        forced: &[Group],
        t: &Tally,
        require_pair: bool,
    ) -> Option<(u32, Vec<u32>)> {
        if self.multiple() {
            return self.multi_flow(at, forced, t, require_pair);
        }
        t.flow();
        let n = self.creatures.len();
        let m = self.attackers.len();
        // Nodes: source, creatures, attackers, "no block", sink.
        let (src, none, sink) = (0, 1 + n + m, 2 + n + m);
        // CR 509.1b. Route all positive block assignments through
        // one shared capacity. The "no block" edge bypasses it.
        let bound = self.block_limit();
        let shared = if bound.is_some() { sink + 1 } else { sink };
        let mut g = Flow::new(shared + 1);
        if let Some(max) = bound {
            g.edge(shared, sink, i64::from(max), 0);
        }
        let total: i64 = self
            .creatures
            .iter()
            .map(|c| i64::from(c.choices.iter().map(|x| x.obeys).max().unwrap_or(0)))
            .sum::<i64>()
            + self
                .attackers
                .iter()
                .map(|a| i64::from(a.must_be_blocked))
                .sum::<i64>();
        let big = total + 1;
        for (i, c) in self.creatures.iter().enumerate() {
            g.edge(src, 1 + i, 1, 0);
            let fixed = at(i);
            if matches!(fixed, None | Some(None)) {
                g.edge(1 + i, none, 1, 0);
            }
            if c.alone && !require_pair {
                continue;
            }
            for (k, x) in c.choices.iter().enumerate() {
                if matches!(fixed, Some(Some(f)) if f != k) || fixed == Some(None) {
                    continue;
                }
                let j = self.attacker_index(c, k)?;
                if forced[j] == Group::None {
                    continue;
                }
                g.edge(1 + i, 1 + n + j, 1, -i64::from(x.obeys));
            }
        }
        let cap = n as i64;
        for (j, a) in self.attackers.iter().enumerate() {
            let node = 1 + n + j;
            let w = i64::from(a.must_be_blocked);
            // Never exceed an upper bound, even in a relaxation.
            // An impossible positive interval leaves only no block.
            let limit = a.max_blockers.map_or(cap, |max| cap.min(i64::from(max)));
            let min = i64::from(a.minimum());
            if min > limit {
                if forced[j] == Group::Blocked {
                    return None;
                }
                continue;
            }
            // One credit for "must be blocked". A forced block
            // gets a larger reward for each of its first min units,
            // so any feasible flow fills all those units.
            let used = if forced[j] == Group::Blocked {
                g.edge(node, shared, 1, -(big + w));
                g.edge(node, shared, min - 1, -big);
                min
            } else if w > 0 {
                g.edge(node, shared, 1, -w);
                1
            } else {
                0
            };
            if limit > used {
                g.edge(node, shared, limit - used, 0);
            }
        }
        // Each unit that bypasses this edge is one distinct blocker.
        let unused = if require_pair { n.checked_sub(2)? } else { n };
        g.edge(none, sink, unused as i64, 0);
        let (sent, cost) = g.run(src, sink, cap);
        if sent < cap {
            return None; // a fixed answer can't be kept
        }
        let mut counts = vec![0u32; m];
        for (j, c) in counts.iter_mut().enumerate() {
            *c = g.inflow(1 + n + j) as u32;
        }
        let mut value = -cost;
        for (j, f) in forced.iter().enumerate() {
            if *f == Group::Blocked {
                let min = self.attackers[j].minimum();
                if counts[j] < min {
                    return None;
                }
                value -= big * i64::from(min);
            }
        }
        // CR 509.1c. Optional payments can never be required.
        if self.paid_blocks().is_some() {
            value = 0;
        }
        Some((u32::try_from(value).ok()?, counts))
    }

    /// What the creature `i` may answer, given the answers in `fixed`, so that a legal
    /// declaration is still possible (D-094: every option offered leads to one).
    pub fn legal(&self, fixed: &[Option<Answer>], i: usize) -> Legal {
        self.legal_with_work(fixed, i).0
    }

    /// D-2505. Plan the next slot in engine order from a legal prefix.
    /// A decline finishes this blocker. Fill its later slots with
    /// `None` without asking again. For arbitrary slot edits use
    /// [`Rules::legal`], which treats the slots as interchangeable.
    pub fn legal_next(&self, answered: &[Answer]) -> Option<Legal> {
        let i = answered.len();
        let c = self.creatures.get(i)?;
        if self.kind == Kind::Blockers
            && answered.last() == Some(&None)
            && self.creatures[i - 1].creature == c.creature
        {
            return Some(Legal {
                none: true,
                choices: vec![false; c.choices.len()],
            });
        }
        let mut fixed: Vec<_> = answered.iter().copied().map(Some).collect();
        let mut legal = self.legal(&fixed, i);
        // CR 509.1b–c. Declining one slot may be possible only
        // because a later slot can still meet a requirement.
        if self.kind == Kind::Blockers
            && legal.none
            && !self.plain()
            && self
                .creatures
                .get(i + 1)
                .is_some_and(|next| next.creature == c.creature)
        {
            fixed.extend(
                self.creatures[i..]
                    .iter()
                    .take_while(|x| x.creature == c.creature)
                    .map(|_| Some(None)),
            );
            legal.none = self.best(&fixed) == self.best(&[]);
        }
        Some(legal)
    }

    /// [`Rules::legal`], and how much searching it took: nodes of the search opened and
    /// flows solved (D-099). For hosts and tests that measure; the answer is the same.
    pub fn legal_with_work(&self, fixed: &[Option<Answer>], i: usize) -> (Legal, Work) {
        let t = Tally::default();
        let l = self.legal_tallied(fixed, i, &t);
        (
            l,
            Work {
                nodes: t.nodes.get(),
                flows: t.flows.get(),
            },
        )
    }

    fn legal_tallied(&self, fixed: &[Option<Answer>], i: usize, t: &Tally) -> Legal {
        let n = self.creatures[i].choices.len();
        if self.plain() {
            let mut choices = vec![true; n];
            if self.multiple() {
                let mut seen = alloc::collections::BTreeSet::new();
                for (j, c) in self.creatures.iter().enumerate() {
                    if j != i
                        && let Some(Some(k)) = fixed.get(j).copied().flatten()
                    {
                        if k >= c.choices.len() || !seen.insert((c.creature, k)) {
                            return Legal {
                                none: false,
                                choices: vec![false; n],
                            };
                        }
                        if c.creature == self.creatures[i].creature {
                            choices[k] = false;
                        }
                    }
                }
            }
            return Legal {
                none: true,
                choices,
            };
        }
        let Some(goal) = self.best_with(&[], t) else {
            return Legal {
                none: false,
                choices: vec![false; n],
            };
        };
        let with = |a: Answer| {
            let mut f: Vec<Option<Answer>> = fixed.to_vec();
            f.resize(self.creatures.len(), None);
            f[i] = Some(a);
            let at = |j: usize| f.get(j).copied().flatten();
            self.reaches(&at, goal, t)
        };
        Legal {
            none: with(None)
                || (self.empty_alternative()
                    && fixed
                        .iter()
                        .enumerate()
                        .all(|(j, a)| i == j || a.flatten().is_none())),
            choices: (0..n).map(|k| with(Some(k))).collect(),
        }
    }

    /// Is the whole declaration `plan` (an answer for every creature, in order) legal? If
    /// not, the rule it breaks (CR 508.1c–d, 509.1b–c).
    pub fn judge(&self, plan: &[Answer]) -> Result<(), Refusal> {
        if plan.len() != self.creatures.len() {
            let c = self
                .creatures
                .get(plan.len())
                .map_or(ObjectId(0), |c| c.creature);
            return Err(Refusal::NotAChoice { creature: c });
        }
        let mut obeyed = 0;
        let mut attacking = Vec::new();
        let mut blocks = vec![0u32; self.attackers.len()];
        let mut pairs = alloc::collections::BTreeSet::new();
        let mut cost = 0u32;
        for (c, a) in self.creatures.iter().zip(plan) {
            if let Some(k) = *a {
                let Some(x) = c.choices.get(k) else {
                    return Err(Refusal::NotAChoice {
                        creature: c.creature,
                    });
                };
                let additional = self.kind == Kind::Blockers
                    && attacking
                        .last()
                        .is_some_and(|last: &&Creature| last.creature == c.creature);
                if additional {
                    obeyed += x.obeys - c.blocks_once();
                } else {
                    obeyed += x.obeys;
                    cost = cost.saturating_add(x.cost);
                    attacking.push(c);
                }
                if self.kind == Kind::Blockers {
                    let j = self.attacker_index(c, k).ok_or(Refusal::NotAChoice {
                        creature: c.creature,
                    })?;
                    if !pairs.insert((c.creature, j)) {
                        return Err(Refusal::NotAChoice {
                            creature: c.creature,
                        });
                    }
                    blocks[j] += 1;
                }
            }
        }
        for &limit in &self.limits {
            let actual = if self.kind == Kind::Blockers {
                attacking.len() as u32
            } else {
                self.creatures
                    .iter()
                    .zip(plan)
                    .filter_map(|(c, a)| a.map(|k| &c.choices[k].option))
                    .filter(|o| limit.counts(o))
                    .count() as u32
            };
            if actual > limit.max {
                return Err(Refusal::TooMany { limit, actual });
            }
        }
        if self.kind == Kind::Attackers
            && attacking.len() > 1
            && let Some(c) = attacking.iter().find(|c| c.only_alone())
        {
            return Err(Refusal::NotAlone {
                creature: c.creature,
            });
        }
        if let [only] = attacking[..]
            && only.alone
        {
            return Err(Refusal::Alone {
                creature: only.creature,
            });
        }
        // CR 508.1f, 508.1i–j: what is left to pay with once the attackers are tapped.
        let tapped: u32 = self
            .creatures
            .iter()
            .zip(plan)
            .filter(|(_, a)| a.is_some())
            .map(|(c, _)| c.mana)
            .sum();
        let left = self.budget.saturating_sub(tapped);
        if let Some(prices) = &self.prices {
            let mut demand = Demand::default();
            for (i, (c, a)) in self.creatures.iter().zip(plan).enumerate() {
                if let Some(k) = a {
                    demand.add(prices.groups[i], &c.choices[*k]);
                }
            }
            if (cost > 0 || demand.symbols != [0; 5]) && !prices.allows(&demand, u64::from(cost)) {
                return Err(Refusal::CantPaySymbols {
                    cost: demand.cost(cost),
                });
            }
        } else if cost > left {
            return Err(Refusal::CantPay { cost, budget: left });
        }
        for (a, n) in self.attackers.iter().zip(&blocks) {
            if a.menace && *n == 1 && a.minimum() == 2 && a.max_blockers.is_none_or(|max| max >= 2)
            {
                return Err(Refusal::Menace {
                    attacker: a.attacker,
                });
            }
            if *n > 0 {
                if *n < a.minimum() || a.max_blockers.is_some_and(|max| *n > max) {
                    return Err(Refusal::BlockerCount {
                        attacker: a.attacker,
                        actual: *n,
                        min: a.minimum(),
                        max: a.max_blockers,
                    });
                }
                obeyed += a.must_be_blocked;
            }
        }
        if self.empty_alternative() && plan.iter().all(Option::is_none) {
            return Ok(());
        }
        let possible = self.best(&[]).unwrap_or(0);
        if obeyed < possible {
            return Err(Refusal::Requirements { obeyed, possible });
        }
        Ok(())
    }

    /// A legal declaration: the best one, with the creatures in `fixed` as given (`None`
    /// if there is none). For a client that wants a starting plan.
    pub fn example(&self, fixed: &[Option<Answer>]) -> Option<Vec<Answer>> {
        let mut f: Vec<Option<Answer>> = fixed.to_vec();
        f.resize(self.creatures.len(), None);
        for i in 0..self.creatures.len() {
            if f[i].is_some() {
                continue;
            }
            let l = self.legal(&f, i);
            // The choice that obeys most, else "no".
            let pick = (0..l.choices.len())
                .filter(|&k| l.choices[k])
                .max_by_key(|&k| (self.creatures[i].choices[k].obeys, core::cmp::Reverse(k)));
            f[i] = Some(match (pick, l.none) {
                (Some(k), _) if self.creatures[i].choices[k].obeys > 0 || !l.none => Some(k),
                (_, true) => None,
                (Some(k), false) => Some(k),
                (None, false) => return None,
            });
        }
        f.into_iter().collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    /// No minimum above one.
    Plain,
    /// Not decided yet (relaxed: treated as a plain attacker).
    Free,
    /// Blocked by at least its minimum.
    Blocked,
    /// Not blocked.
    None,
}

/// A small min-cost flow (successive shortest paths, Bellman–Ford: costs may be negative;
/// the graph is acyclic, so the residual graph never has a negative cycle).
struct Flow {
    to: Vec<usize>,
    cap: Vec<i64>,
    cost: Vec<i64>,
    adj: Vec<Vec<usize>>,
}

impl Flow {
    fn new(n: usize) -> Self {
        Flow {
            to: Vec::new(),
            cap: Vec::new(),
            cost: Vec::new(),
            adj: vec![Vec::new(); n],
        }
    }

    fn edge(&mut self, a: usize, b: usize, cap: i64, cost: i64) {
        self.adj[a].push(self.to.len());
        self.to.push(b);
        self.cap.push(cap);
        self.cost.push(cost);
        self.adj[b].push(self.to.len());
        self.to.push(a);
        self.cap.push(0);
        self.cost.push(-cost);
    }

    /// Send up to `want` units from `s` to `t` at least cost: (units sent, total cost).
    fn run(&mut self, s: usize, t: usize, want: i64) -> (i64, i64) {
        let n = self.adj.len();
        let (mut sent, mut total) = (0, 0);
        while sent < want {
            // Shortest path by cost (SPFA: Bellman–Ford over a queue of changed nodes).
            let mut dist = vec![i64::MAX; n];
            let mut via = vec![usize::MAX; n];
            let mut queued = vec![false; n];
            let mut queue = alloc::collections::VecDeque::new();
            dist[s] = 0;
            queue.push_back(s);
            queued[s] = true;
            while let Some(u) = queue.pop_front() {
                queued[u] = false;
                for &e in &self.adj[u] {
                    let v = self.to[e];
                    if self.cap[e] > 0 && dist[u] + self.cost[e] < dist[v] {
                        dist[v] = dist[u] + self.cost[e];
                        via[v] = e;
                        if !queued[v] {
                            queued[v] = true;
                            queue.push_back(v);
                        }
                    }
                }
            }
            if dist[t] == i64::MAX {
                break;
            }
            let mut v = t;
            while v != s {
                let e = via[v];
                self.cap[e] -= 1;
                self.cap[e ^ 1] += 1;
                v = self.to[e ^ 1];
            }
            sent += 1;
            total += dist[t];
        }
        (sent, total)
    }

    /// Units that flowed into `v` (over its incoming edges' reverse capacity).
    fn inflow(&self, v: usize) -> i64 {
        self.adj[v]
            .iter()
            .filter(|&&e| e % 2 == 1) // reverse edges stored at v: v is the head of e ^ 1
            .map(|&e| self.cap[e])
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atk(c: u32, d: u8, obeys: u32) -> Choice {
        Choice {
            option: OptionDesc::Attack {
                attacker: ObjectId(c),
                defender: PlayerId(d),
            },
            obeys,
            cost: 0,
            phyrexian: Vec::new(),
        }
    }

    fn blk(b: u32, a: u32, obeys: u32) -> Choice {
        Choice {
            option: OptionDesc::Block {
                blocker: ObjectId(b),
                attacker: ObjectId(a),
            },
            obeys,
            cost: 0,
            phyrexian: Vec::new(),
        }
    }

    fn creature(id: u32, choices: Vec<Choice>, alone: bool) -> Creature {
        Creature {
            creature: ObjectId(id),
            choices,
            alone,
            duties: Vec::new(),
            mana: 0,
        }
    }

    // CR 508.1c example: two creatures that can't attack alone may attack together; one
    // alone may not.
    #[test]
    fn cant_attack_alone() {
        let r = Rules {
            kind: Kind::Attackers,
            creatures: vec![
                creature(1, vec![atk(1, 1, 0)], true),
                creature(2, vec![atk(2, 1, 0)], true),
            ],
            attackers: Vec::new(),
            budget: 0,
            prices: None,
            limits: Vec::new(),
        };
        assert_eq!(r.judge(&[Some(0), Some(0)]), Ok(()));
        assert_eq!(r.judge(&[None, None]), Ok(()));
        assert_eq!(
            r.judge(&[Some(0), None]),
            Err(Refusal::Alone {
                creature: ObjectId(1)
            })
        );
        // Asked first, the first may attack (the second can go too) or not; the second,
        // once the first attacks, must.
        let l = r.legal(&[Some(Some(0))], 1);
        assert_eq!((l.none, l.choices), (false, vec![true]));
    }

    // CR 701.15b–c: goaded by player 2 — attacking player 1 obeys 2, player 2 obeys 1.
    #[test]
    fn goad_counts() {
        let r = Rules {
            kind: Kind::Attackers,
            creatures: vec![creature(1, vec![atk(1, 1, 2), atk(1, 2, 1)], false)],
            attackers: Vec::new(),
            budget: 0,
            prices: None,
            limits: Vec::new(),
        };
        let l = r.legal(&[], 0);
        assert_eq!((l.none, l.choices), (false, vec![true, false]));
        assert_eq!(
            r.judge(&[Some(1)]),
            Err(Refusal::Requirements {
                obeyed: 1,
                possible: 2
            })
        );
    }

    // CR 509.1c example: "blocks if able" and a plain creature against a menace attacker:
    // only both blocking is legal.
    #[test]
    fn menace_and_a_blocking_requirement() {
        let r = Rules {
            kind: Kind::Blockers,
            creatures: vec![
                creature(1, vec![blk(1, 9, 1)], false),
                creature(2, vec![blk(2, 9, 0)], false),
            ],
            attackers: vec![Attacker {
                attacker: ObjectId(9),
                min_blockers: 0,
                max_blockers: None,
                menace: true,
                must_be_blocked: 0,
            }],
            budget: 0,
            prices: None,
            limits: Vec::new(),
        };
        assert_eq!(r.best(&[]), Some(1));
        assert_eq!(r.judge(&[Some(0), Some(0)]), Ok(()));
        assert_eq!(
            r.judge(&[Some(0), None]),
            Err(Refusal::Menace {
                attacker: ObjectId(9)
            })
        );
        assert!(matches!(
            r.judge(&[None, None]),
            Err(Refusal::Requirements { .. })
        ));
        let first = r.legal(&[], 0);
        assert_eq!((first.none, first.choices), (false, vec![true]));
        let second = r.legal(&[Some(Some(0))], 1);
        assert_eq!((second.none, second.choices), (false, vec![true]));
        assert_eq!(r.example(&[]), Some(vec![Some(0), Some(0)]));
    }

    // Menace alone: none or two; a single blocker is never offered once it would be alone.
    #[test]
    fn menace_without_requirements() {
        let r = Rules {
            kind: Kind::Blockers,
            creatures: vec![
                creature(1, vec![blk(1, 9, 0)], false),
                creature(2, vec![blk(2, 9, 0)], false),
            ],
            attackers: vec![Attacker {
                attacker: ObjectId(9),
                min_blockers: 0,
                max_blockers: None,
                menace: true,
                must_be_blocked: 0,
            }],
            budget: 0,
            prices: None,
            limits: Vec::new(),
        };
        let l = r.legal(&[], 0);
        assert_eq!((l.none, l.choices), (true, vec![true]));
        let l = r.legal(&[Some(Some(0))], 1);
        assert_eq!((l.none, l.choices), (false, vec![true]));
        let l = r.legal(&[Some(None)], 1);
        assert_eq!((l.none, l.choices), (true, vec![false]));
    }

    // "Must be blocked if able": one blocker obeys it; the best blocks it.
    #[test]
    fn must_be_blocked() {
        let r = Rules {
            kind: Kind::Blockers,
            creatures: vec![
                creature(1, vec![blk(1, 8, 0), blk(1, 9, 0)], false),
                creature(2, vec![blk(2, 9, 0)], false),
            ],
            attackers: vec![
                Attacker {
                    attacker: ObjectId(8),
                    min_blockers: 0,
                    max_blockers: None,
                    menace: false,
                    must_be_blocked: 1,
                },
                Attacker {
                    attacker: ObjectId(9),
                    min_blockers: 0,
                    max_blockers: None,
                    menace: false,
                    must_be_blocked: 0,
                },
            ],
            budget: 0,
            prices: None,
            limits: Vec::new(),
        };
        assert_eq!(r.best(&[]), Some(1));
        let l = r.legal(&[], 0);
        assert_eq!((l.none, l.choices), (false, vec![true, false]));
        assert_eq!(r.judge(&[Some(0), None]), Ok(()));
    }

    /// Every declaration of `r` (for small ones): each creature's answer.
    fn every(r: &Rules) -> Vec<Vec<Answer>> {
        let mut all = vec![Vec::new()];
        for c in &r.creatures {
            let mut next = Vec::new();
            for plan in &all {
                for a in core::iter::once(None).chain((0..c.choices.len()).map(Some)) {
                    let mut p = plan.clone();
                    p.push(a);
                    next.push(p);
                }
            }
            all = next;
        }
        all
    }

    /// What a declaration obeys if it breaks no restriction and costs nothing, counted
    /// directly (CR 508.1d: the most that can be obeyed is counted without paying).
    fn count(r: &Rules, plan: &[Answer]) -> Option<u32> {
        let cost: u32 = r
            .creatures
            .iter()
            .zip(plan)
            .filter_map(|(c, a)| a.map(|k| c.choices[k].cost))
            .sum();
        if cost > 0 {
            return None;
        }
        match r.judge(plan) {
            Ok(()) => {}
            Err(Refusal::Requirements { obeyed, .. }) => return Some(obeyed),
            Err(_) => return None,
        }
        let mut obeyed = 0;
        let mut blocks = vec![0u32; r.attackers.len()];
        for (c, a) in r.creatures.iter().zip(plan) {
            if let Some(k) = a {
                obeyed += c.choices[*k].obeys;
                if let Some(j) = r.attacker_index(c, *k) {
                    blocks[j] += 1;
                }
            }
        }
        for (a, n) in r.attackers.iter().zip(&blocks) {
            if *n > 0 {
                obeyed += a.must_be_blocked;
            }
        }
        Some(obeyed)
    }

    // D-667. Independent enumeration counts each distinct pair and
    // each participating creature separately. Include blocked attackers
    // with positive minimums, limits on creatures and optional costs.
    fn score_blocks(r: &Rules, p: &[Answer]) -> Option<u32> {
        let mut distinct = alloc::collections::BTreeSet::new();
        let mut pairs = alloc::collections::BTreeSet::new();
        let mut paid = 0;
        let mut value = 0;
        for (c, a) in r.creatures.iter().zip(p) {
            let Some(k) = a else { continue };
            let x = &c.choices[*k];
            let OptionDesc::Block { blocker, attacker } = x.option else {
                unreachable!()
            };
            if !pairs.insert((blocker, attacker)) {
                return None;
            }
            let once = c
                .duties
                .iter()
                .filter(|d| matches!(d, Duty::BlocksIfAble { .. }))
                .count() as u32;
            if distinct.insert(blocker) {
                value += once;
                paid += x.cost;
            }
            value += x.obeys - once;
        }
        if distinct.len() == 1
            && r.creatures
                .iter()
                .any(|c| c.alone && distinct.contains(&c.creature))
        {
            return None;
        }
        if paid > r.budget || r.limits.iter().any(|l| distinct.len() > l.max as usize) {
            return None;
        }
        for a in &r.attackers {
            let n = pairs
                .iter()
                .filter(|(_, attack)| *attack == a.attacker)
                .count() as u32;
            if n == 0 {
                continue;
            }
            if n < a.min_blockers || (a.menace && n < 2) || a.max_blockers.is_some_and(|m| n > m) {
                return None;
            }
            value += a.must_be_blocked;
        }
        Some(if paid > 0 { 0 } else { value })
    }

    #[test]
    fn sequential_decline_finishes_one_blocker_and_respects_its_duty() {
        let first = creature(1, vec![blk(1, 9, 0), blk(1, 10, 0)], false);
        let mut r = Rules {
            kind: Kind::Blockers,
            creatures: vec![
                first.clone(),
                first,
                creature(2, vec![blk(2, 10, 0)], false),
            ],
            attackers: [9, 10]
                .map(|a| Attacker {
                    attacker: ObjectId(a),
                    menace: false,
                    min_blockers: 0,
                    max_blockers: None,
                    must_be_blocked: 0,
                })
                .to_vec(),
            budget: 0,
            prices: None,
            limits: Vec::new(),
        };
        assert_eq!(r.legal_next(&[None]).unwrap().choices, vec![false, false]);
        assert!(r.legal_next(&[None]).unwrap().none);
        assert_eq!(r.legal_next(&[None, None]).unwrap().choices, vec![true]);
        assert_eq!(r.legal_next(&[Some(0)]).unwrap().choices, vec![false, true]);
        assert!(r.legal_next(&[None, None, None]).is_none());
        r.attackers[0].must_be_blocked = 1;
        assert!(r.legal(&[], 0).none);
        assert!(!r.legal_next(&[]).unwrap().none);
        assert!(r.legal_next(&[Some(0)]).unwrap().none);
        assert!(!r.legal_next(&[Some(1)]).unwrap().none);
    }

    #[test]
    fn multiple_blocks_agree_with_exhaustive_declarations() {
        let mut seed = 667;
        for round in 0..750 {
            let mut dice = |s| rand(&mut seed) % s;
            let m = 2 + dice(2) as u32;
            let n = 1 + dice(3) as u32;
            let price = u32::from(round % 4 == 1);
            let mut r = Rules {
                kind: Kind::Blockers,
                creatures: vec![],
                attackers: (0..m)
                    .map(|j| Attacker {
                        attacker: ObjectId(100 + j),
                        menace: dice(3) == 0,
                        min_blockers: dice(3) as u32,
                        max_blockers: (dice(3) == 0).then(|| dice(4) as u32),
                        must_be_blocked: dice(2) as u32,
                    })
                    .collect(),
                budget: dice(4) as u32,
                prices: None,
                limits: vec![],
            };
            if round % 2 == 0 {
                r.limits.push(Limit {
                    planeswalker: None,
                    defender: None,
                    max: dice(4) as u32,
                });
            }
            for b in 0..n {
                let once = dice(2) as u32;
                // Preserve the original samples. D-1816 also compares
                // combinations of maximums, costs and cannot-block-alone.
                let mut c = creature(b, vec![], round >= 400 && dice(2) == 0);
                if once == 1 {
                    c.duties.push(Duty::BlocksIfAble {
                        source: ObjectId(70),
                    });
                }
                for j in 0..m {
                    if b != 0 && dice(3) == 0 {
                        continue;
                    }
                    let mut x = blk(b, 100 + j, once + dice(3) as u32);
                    x.cost = price;
                    c.choices.push(x);
                }
                let slots = if b == 0 { 2 } else { 1 + dice(2) as usize };
                r.creatures.extend(core::iter::repeat_n(c, slots));
            }
            let all = every(&r);
            let scores: Vec<_> = all.iter().map(|p| score_blocks(&r, p)).collect();
            let goal = scores.iter().copied().max().unwrap();
            assert_eq!(r.best(&[]), goal, "{round}: {r:?}");
            let legal: Vec<_> = all
                .iter()
                .zip(&scores)
                .filter(|(_, v)| **v == goal)
                .map(|(p, _)| p)
                .collect();
            let pick = legal[dice(legal.len() as u64) as usize];
            assert!(r.judge(pick).is_ok(), "{round}: {pick:?}");
            assert!(legal.contains(&&r.example(&[]).unwrap()));
            let check = dice(all.len() as u64) as usize;
            assert_eq!(r.judge(&all[check]).is_ok(), scores[check] == goal);
            for i in 0..r.creatures.len() {
                let fixed: Vec<_> = pick[..i].iter().copied().map(Some).collect();
                let options = r.legal(&fixed, i);
                let possible = |a| legal.iter().any(|p| p[..i] == pick[..i] && p[i] == a);
                assert_eq!(options.none, possible(None), "{round}: {r:?} {pick:?} {i}");
                for (k, &ok) in options.choices.iter().enumerate() {
                    assert_eq!(ok, possible(Some(k)), "{round}: {r:?} {pick:?} {i} {k}");
                }
            }
        }
    }

    fn rand(s: &mut u64) -> u64 {
        crate::rng::splitmix64(s)
    }

    // The judge against brute force (D-094): on many small random declarations — menace,
    // requirements on blockers and on attackers, "must be blocked", "can't attack alone" —
    // `best` is the most a restriction-keeping declaration obeys, and `legal` offers an
    // answer exactly when some legal declaration agreeing with the answers so far takes it.
    #[test]
    fn the_judge_agrees_with_brute_force() {
        let mut s = 7u64;
        for round in 0..4500 {
            let blockers = round % 2 == 0;
            let n = 1 + (rand(&mut s) % 6) as usize;
            let m = 1 + (rand(&mut s) % 4) as usize;
            let attackers: Vec<Attacker> = if blockers {
                (0..m)
                    .map(|j| Attacker {
                        attacker: ObjectId(100 + j as u32),
                        menace: rand(&mut s).is_multiple_of(2),
                        // Keep the original rounds. Also compare random
                        // bounds, including impossible positive intervals.
                        min_blockers: if round < 1200 {
                            0
                        } else {
                            (rand(&mut s) % 5) as u32
                        },
                        max_blockers: (round >= 1200 && rand(&mut s).is_multiple_of(2))
                            .then(|| (rand(&mut s) % 5) as u32),
                        must_be_blocked: (round % 3 != 0 && rand(&mut s).is_multiple_of(3)) as u32,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let mut creatures = Vec::new();
            for i in 0..n {
                let mut choices = Vec::new();
                for j in 0..m {
                    if round % 3 == 0 || !rand(&mut s).is_multiple_of(3) {
                        let obeys = if round % 3 == 0 {
                            (i % 2) as u32
                        } else {
                            (rand(&mut s) % 3) as u32
                        };
                        let mut c = if blockers {
                            blk(i as u32, 100 + j as u32, obeys)
                        } else {
                            atk(i as u32, 1 + j as u8, obeys)
                        };
                        // Costs to attack (CR 508.1h), now and then.
                        if !blockers && round % 4 == 1 {
                            c.cost = (rand(&mut s) % 3) as u32;
                        }
                        choices.push(c);
                    }
                }
                if choices.is_empty() {
                    continue;
                }
                let alone = (!blockers || round >= 3900) && rand(&mut s).is_multiple_of(3);
                let mut made = creature(i as u32, choices, alone);
                // D-1389. Include conflicting restrictions, taxes and
                // different destinations, preserving prior samples.
                if round >= 3600 && !blockers && rand(&mut s).is_multiple_of(2) {
                    made.duties.push(Duty::CanOnlyAttackAlone {
                        source: made.creature,
                    });
                }
                // A creature that would tap for mana (CR 508.1f), now and then.
                if !blockers && round % 4 == 1 {
                    made.mana = (rand(&mut s) % 3) as u32;
                }
                creatures.push(made);
            }
            let kind = if blockers {
                Kind::Blockers
            } else {
                Kind::Attackers
            };
            let budget = (rand(&mut s) % 5) as u32;
            // D-431. Preserve the original samples, then test
            // global and player-specific caps, alone and together.
            let mut limits = Vec::new();
            if round >= 2400 {
                if blockers || round % 5 != 0 {
                    limits.push(Limit {
                        planeswalker: None,
                        defender: None,
                        max: (rand(&mut s) % 5) as u32,
                    });
                }
                if !blockers {
                    for defender in [PlayerId(1), PlayerId(2)] {
                        limits.push(Limit {
                            planeswalker: None,
                            defender: Some(defender),
                            max: (rand(&mut s) % 3) as u32,
                        });
                    }
                }
            }
            let r = Rules {
                kind,
                creatures,
                attackers,
                budget,
                prices: None,
                limits,
            };
            let all = every(&r);
            let legal_best = all.iter().filter_map(|p| count(&r, p)).max();
            assert_eq!(r.best(&[]), legal_best, "{r:?}");
            let legal: Vec<&Vec<Answer>> = all.iter().filter(|p| r.judge(p).is_ok()).collect();
            // Walk the questions along a random legal declaration, checking each one.
            if legal.is_empty() {
                continue;
            }
            let pick = legal[(rand(&mut s) % legal.len() as u64) as usize].clone();
            for i in 0..r.creatures.len() {
                let fixed: Vec<Option<Answer>> = pick[..i].iter().map(|a| Some(*a)).collect();
                let l = r.legal(&fixed, i);
                let agrees = |p: &&Vec<Answer>, a: Answer| p[..i] == pick[..i] && p[i] == a;
                assert_eq!(l.none, legal.iter().any(|p| agrees(p, None)), "{r:?} {i}");
                assert_eq!(l.choices.len(), r.creatures[i].choices.len(), "{r:?} {i}");
                for (k, &ok) in l.choices.iter().enumerate() {
                    assert_eq!(
                        ok,
                        legal.iter().any(|p| agrees(p, Some(k))),
                        "{r:?} {i} {k}"
                    );
                }
            }
        }
    }
}
