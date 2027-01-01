//! Mana pools, cost requirements and exact payment feasibility (CR 106, 601.2g–h).

use alloc::vec;
use alloc::vec::Vec;
use card_model::{ManaCost, ManaSymbol};
use serde::{Deserialize, Serialize};

pub use card_model::ManaType;

/// CR 106.3. Retain the source's types at production. A
/// creature Treasure qualifies both ways (D-509).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaOrigin {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub artifact: bool,
    pub creature: bool,
    pub treasure: bool,
    /// D-828. Only an object already public on the battlefield.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::ObjectId>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub snow: bool,
}

/// Public catalog observations, independent of all hidden zones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ObservedOrigins {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    artifact: bool,
    creature: bool,
    treasure: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    exact: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    snow: bool,
}
impl ObservedOrigins {
    pub(crate) fn is_empty(&self) -> bool {
        !self.artifact && !self.creature && !self.treasure && !self.exact && !self.snow
    }

    /// D-509. Only the public rules catalog can make two
    /// otherwise equivalent units distinguishable. Never ask
    /// whether a player actually owns, drew or plans to cast a card.
    pub(crate) fn observed(catalog: &card_model::CardCatalog) -> Self {
        use card_model::{AbilityDef, Condition};
        let mut observed = Self::default();
        for def in &catalog.defs {
            for a in def.abilities.iter().chain(&def.granted) {
                observed.snow |= a.snow_mana_amounts() > 0;
                match a {
                    _ if let Some(source) = a.activation_dice_source() => match source {
                        card_model::PaidSource::Artifact => observed.artifact = true,
                        card_model::PaidSource::Creature => observed.creature = true,
                        card_model::PaidSource::Treasure => observed.treasure = true,
                    },
                    _ if a.first_treasure_grant().is_some() => observed.treasure = true,
                    _ if a.artifact_mana_grant() => observed.artifact = true,
                    AbilityDef::Replacement {
                        with: card_model::ReplaceWith::EntersWithSourceMana { source, .. },
                        ..
                    } => match source {
                        card_model::PaidSource::Artifact => observed.artifact = true,
                        card_model::PaidSource::Creature => observed.creature = true,
                        card_model::PaidSource::Treasure => observed.treasure = true,
                    },
                    AbilityDef::Triggered {
                        intervening_if: Some(Condition::CastCreatureMana(_)),
                        ..
                    } => observed.creature = true,
                    AbilityDef::Triggered {
                        intervening_if: Some(Condition::CastTreasureMana),
                        ..
                    } => observed.treasure = true,
                    AbilityDef::Triggered {
                        intervening_if: Some(Condition::CastWithManaFromThis),
                        ..
                    } => observed.exact = true,
                    _ => {}
                }
            }
        }
        observed
    }
}
impl ManaOrigin {
    pub(crate) fn at(
        st: &crate::state::GameState,
        src: crate::ObjectId,
        old: Option<&crate::layers::Characteristics>,
    ) -> Self {
        let kinds = st.observed_mana_origins;
        if kinds.is_empty() {
            return Self::default();
        }
        let classify = |c: &crate::layers::Characteristics| Self {
            artifact: kinds.artifact && c.is(card_model::CardType::Artifact),
            creature: kinds.creature && c.is(card_model::CardType::Creature),
            treasure: kinds.treasure && c.has_subtype("Treasure"),
            snow: kinds.snow && c.supertypes.contains(&card_model::Supertype::Snow),
            source: None,
        };
        if !st.still_there(src) {
            return old.map(classify).unwrap_or_default();
        }
        if st.object(src).zone == crate::zones::Zone::Battlefield {
            let mut origin = classify(&crate::layers::chars(st, src));
            origin.source = kinds.exact.then_some(src);
            origin
        } else if kinds.snow {
            // CR 106.3, 107.4h. A spell can be a snow source.
            // Retain no identity or permanent types outside play.
            Self {
                snow: classify(&crate::layers::chars(st, src)).snow,
                ..Default::default()
            }
        } else {
            Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.artifact && !self.creature && !self.treasure && !self.snow && self.source.is_none()
    }
}

/// Unrestricted mana with a known source class. These are
/// units of the ordinary pool, separate from the rider units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginUnits {
    pub mana: ManaType,
    pub origin: ManaOrigin,
    pub amount: u32,
}

/// CR 601.2h. Count actual units of each origin, not
/// permanents or mana abilities that produced them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaidFrom {
    #[serde(default, skip_serializing_if = "zero")]
    pub artifact: u32,
    pub creature: u32,
    pub treasure: u32,
    /// Relevant only on the trigger that observed its own source.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub from_this: bool,
    #[serde(default, skip_serializing_if = "zero")]
    pub snow: u32,
}
fn zero(n: &u32) -> bool {
    *n == 0
}
impl PaidFrom {
    pub(crate) fn units(&self, source: card_model::PaidSource) -> u32 {
        match source {
            card_model::PaidSource::Artifact => self.artifact,
            card_model::PaidSource::Treasure => self.treasure,
            card_model::PaidSource::Creature => self.creature,
        }
    }

    pub(crate) fn record(
        &mut self,
        origin: ManaOrigin,
        n: u32,
        sources: &mut Vec<crate::ObjectId>,
    ) {
        if n > 0
            && let Some(id) = origin.source
            && !sources.contains(&id)
        {
            sources.push(id);
        }
        if origin.artifact {
            self.artifact = self.artifact.saturating_add(n);
        }
        if origin.creature {
            self.creature = self.creature.saturating_add(n);
        }
        if origin.snow {
            self.snow = self.snow.saturating_add(n);
        }
        if origin.treasure {
            self.treasure = self.treasure.saturating_add(n);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.artifact == 0
            && self.creature == 0
            && self.treasure == 0
            && self.snow == 0
            && !self.from_this
    }
}

/// A set of mana types, as a bit mask over `ManaType::index()`.
pub type ManaMask = u8;

pub fn mask_of(types: &[ManaType]) -> ManaMask {
    types.iter().fold(0, |m, t| m | (1 << t.index()))
}

pub fn types_in(mask: ManaMask) -> Vec<ManaType> {
    ManaType::ALL
        .iter()
        .copied()
        .filter(|t| mask & (1 << t.index()) != 0)
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaPool {
    pub amounts: [u32; 6],
}

impl ManaPool {
    pub fn add(&mut self, t: ManaType, n: u32) {
        self.amounts[t.index()] = self.amounts[t.index()].saturating_add(n);
    }

    pub fn total(&self) -> u32 {
        self.amounts.iter().copied().fold(0, u32::saturating_add)
    }

    /// CR 106.1a–b. Colorless is a type but does not add a color.
    pub fn colors(&self) -> u32 {
        ManaType::ALL
            .into_iter()
            .filter(|&t| t != ManaType::Colorless && self.amounts[t.index()] != 0)
            .count() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// CR 601.2b (2026-11-06): how all symbols of one pair of mana types are to
/// be paid, in the stable order of [`HYBRID_PAIRS`]. For {W/U}{W/U},
/// {W}{U} is a single option regardless of which symbol each unit pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HybridChoice {
    pub colors: [ManaType; 2],
    pub amounts: [u32; 2],
}

impl HybridChoice {
    pub fn units(self) -> impl Iterator<Item = ManaType> {
        self.colors
            .into_iter()
            .zip(self.amounts)
            .flat_map(|(t, n)| core::iter::repeat_n(t, n as usize))
    }
}

/// CR 107.4f, 601.2b: the split for every occurrence of one color's
/// Phyrexian symbol. `life` is the amount of life, two per symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhyrexianChoice {
    pub color: card_model::Color,
    pub mana: u32,
    pub life: u32,
}

impl PhyrexianChoice {
    /// A mana-only requirement starts with the full colored cost.
    pub(crate) fn announce(self, req: &mut ManaRequirement) {
        req.specific[ManaType::from_color(self.color).index()] -= self.life / 2;
    }
}

/// An unpaid mana requirement: generic plus per-type specific requirements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaRequirement {
    pub generic: u32,
    /// Indexed by `ManaType::index()`; the colorless slot means `{C}`.
    pub specific: [u32; 6],
    /// Hybrid symbols still to be announced (CR 107.4e), indexed by
    /// [`HYBRID_PAIRS`]. Mana abilities choose the paying types in their own frame.
    #[serde(default, with = "hybrid_counts")]
    pub hybrid: [u32; 15],
}

// D-1438. Preserve the original wire format and stable hashes for
// requirements without colorless hybrids.
mod hybrid_counts {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(counts: &[u32; 15], s: S) -> Result<S::Ok, S::Error> {
        let (old, extra) = counts.split_first_chunk::<10>().unwrap();
        if extra == [0; 5] {
            old.serialize(s)
        } else {
            counts.serialize(s)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; 15], D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Counts {
            All([u32; 15]),
            TwoColor([u32; 10]),
        }
        Ok(match Counts::deserialize(d)? {
            Counts::All(all) => all,
            Counts::TwoColor(old) => {
                let mut all = [0; 15];
                all[..10].copy_from_slice(&old);
                all
            }
        })
    }
}

/// Ten two-color pairs followed by the five pairs with colorless mana.
pub const HYBRID_PAIRS: [(usize, usize); 15] = [
    (0, 1),
    (0, 2),
    (0, 3),
    (0, 4),
    (1, 2),
    (1, 3),
    (1, 4),
    (2, 3),
    (2, 4),
    (3, 4),
    (0, 5),
    (1, 5),
    (2, 5),
    (3, 5),
    (4, 5),
];

impl ManaRequirement {
    /// The requirement for `cost` with `{X}` = `x` (CR 107.3a).
    pub fn from_cost(cost: &ManaCost, x: u32) -> Self {
        let mut r = ManaRequirement::default();
        for s in &cost.symbols {
            match s {
                ManaSymbol::Generic(n) => r.generic += n,
                // CR 107.4f, 601.2b. Start with the mana equivalent.
                // Each announced payment of life removes exactly its own units.
                ManaSymbol::Colored(c)
                | ManaSymbol::MonocoloredHybrid(c)
                | ManaSymbol::Phyrexian(c) => r.specific[ManaType::from_color(*c).index()] += 1,
                ManaSymbol::Colorless => r.specific[ManaType::Colorless.index()] += 1,
                ManaSymbol::X => r.generic += x,
                ManaSymbol::Hybrid(a, _)
                | ManaSymbol::HybridPhyrexian(a, _)
                | ManaSymbol::ColorlessHybrid(a) => {
                    let a = ManaType::from_color(*a).index();
                    let b = if let ManaSymbol::Hybrid(_, b) | ManaSymbol::HybridPhyrexian(_, b) = s
                    {
                        ManaType::from_color(*b)
                    } else {
                        ManaType::Colorless
                    }
                    .index();
                    let pair = (a.min(b), a.max(b));
                    let i = HYBRID_PAIRS
                        .iter()
                        .position(|p| *p == pair)
                        .expect("a pair");
                    r.hybrid[i] += 1;
                }
            }
        }
        r
    }

    pub fn total(&self) -> u32 {
        self.generic + self.specific.iter().sum::<u32>() + self.hybrid_units()
    }

    /// How many hybrid symbols it has.
    pub fn hybrid_units(&self) -> u32 {
        self.hybrid.iter().sum()
    }

    /// The types each hybrid symbol can be paid with, in [`HYBRID_PAIRS`] order.
    pub fn hybrid_masks(&self) -> Vec<ManaMask> {
        let mut out = Vec::new();
        for (i, &(a, b)) in HYBRID_PAIRS.iter().enumerate() {
            for _ in 0..self.hybrid[i] {
                out.push((1 << a) | (1 << b));
            }
        }
        out
    }

    /// With each hybrid symbol paid by the type chosen for it (in [`HYBRID_PAIRS`]
    /// order): a requirement of specific and generic mana only.
    pub fn with_hybrid(&self, choices: &[ManaType]) -> ManaRequirement {
        debug_assert_eq!(choices.len() as u32, self.hybrid_units());
        let mut r = *self;
        r.hybrid = Default::default();
        for t in choices {
            r.specific[t.index()] += 1;
        }
        r
    }

    /// All distinct splits of the next pair. The cast frame tests each against
    /// the *whole* remaining cost, including later pairs and nonmana costs.
    pub(crate) fn next_hybrid(&self) -> impl Iterator<Item = HybridChoice> {
        HYBRID_PAIRS
            .into_iter()
            .zip(self.hybrid)
            .find(|(_, n)| *n != 0)
            .into_iter()
            .flat_map(|((a, b), n)| {
                (0..=n).map(move |k| HybridChoice {
                    colors: [ManaType::ALL[a], ManaType::ALL[b]],
                    amounts: [n - k, k],
                })
            })
    }

    /// Commit one pair to its announced colors, leaving other pairs flexible.
    pub(crate) fn announce(&mut self, choice: HybridChoice) {
        let [a, b] = choice.colors.map(ManaType::index);
        let i = HYBRID_PAIRS
            .iter()
            .position(|p| *p == (a, b))
            .expect("a hybrid pair");
        let [x, y] = choice.amounts;
        debug_assert_eq!(self.hybrid[i], x + y);
        self.hybrid[i] = 0;
        self.specific[a] += x;
        self.specific[b] += y;
    }

    /// Whether `pool` alone can pay the whole requirement.
    pub fn payable_from(&self, pool: &ManaPool) -> bool {
        self.feasible(pool, &[])
    }

    /// Whether the pool plus sources making one unit each can pay. Set aside
    /// exact matches from the pool first. Match the remaining specific and
    /// hybrid symbols to sources and unused pool units by augmenting paths,
    /// then any remaining units can pay generic. No enumeration of the 2^N
    /// ways to pay N hybrid symbols.
    pub fn feasible(&self, pool: &ManaPool, sources: &[ManaMask]) -> bool {
        if u64::from(pool.total()) + (sources.len() as u64) < u64::from(self.total()) {
            return false;
        }
        let mut units: Vec<ManaMask> = Vec::new();
        let hybrids = self.hybrid_units();
        let mut available = sources.to_vec();
        for (t, (&need, &have)) in self.specific.iter().zip(&pool.amounts).enumerate() {
            let used = need.min(have);
            units.extend(core::iter::repeat_n(1 << t, (need - used) as usize));
            // Excess of this type can only help a hybrid, or pay generic.
            available.extend(core::iter::repeat_n(
                1 << t,
                (have - used).min(hybrids) as usize,
            ));
        }
        units.extend(self.hybrid_masks());
        if units.len() > available.len() {
            return false;
        }
        let mut owner = vec![None; available.len()];
        for u in 0..units.len() {
            let mut seen = vec![false; available.len()];
            if !augment(u, &units, &available, &mut owner, &mut seen) {
                return false;
            }
        }
        true
    }

    /// After specific symbols are paid from `pool`, how much of each type is left to put
    /// toward generic. Caller must have checked `payable_from`.
    pub fn generic_candidates(&self, pool: &ManaPool) -> [u32; 6] {
        let mut left = [0u32; 6];
        for (t, l) in left.iter_mut().enumerate() {
            *l = pool.amounts[t] - self.specific[t];
        }
        left
    }

    /// CR 601.2h: the player chooses which mana pays generic only if that is ambiguous.
    /// Returns the forced allocation (per type) or `None` if the player must choose.
    pub fn forced_generic(&self, pool: &ManaPool) -> Option<[u32; 6]> {
        let left = self.generic_candidates(pool);
        let kinds = left.iter().filter(|n| **n > 0).count();
        let available: u32 = left.iter().sum();
        if self.generic == 0 {
            Some([0; 6])
        } else if available == self.generic {
            Some(left)
        } else if kinds == 1 {
            let mut a = [0u32; 6];
            for t in 0..6 {
                a[t] = left[t].min(self.generic);
            }
            Some(a)
        } else {
            None
        }
    }

    /// Remove the specific symbols plus `generic_alloc` from `pool`.
    pub fn pay(&self, pool: &mut ManaPool, generic_alloc: &[u32; 6]) {
        debug_assert_eq!(generic_alloc.iter().sum::<u32>(), self.generic);
        for (t, g) in generic_alloc.iter().enumerate() {
            pool.amounts[t] -= self.specific[t] + g;
        }
    }
}

fn augment(
    u: usize,
    units: &[ManaMask],
    sources: &[ManaMask],
    owner: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for s in 0..sources.len() {
        if sources[s] & units[u] == 0 || seen[s] {
            continue;
        }
        seen[s] = true;
        if owner[s].is_none_or(|v| augment(v, units, sources, owner, seen)) {
            owner[s] = Some(u);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(text: &str) -> ManaRequirement {
        ManaRequirement::from_cost(&ManaCost::parse(text).unwrap(), 0)
    }

    const G: ManaMask = 1 << 4;
    const R: ManaMask = 1 << 3;
    const ANY: ManaMask = 0b11111;

    #[test]
    fn feasibility_with_single_and_multi_type_sources() {
        let pool = ManaPool::default();
        assert!(req("{1}{G}").feasible(&pool, &[G, R]));
        assert!(!req("{G}{G}").feasible(&pool, &[G, R]));
        // A dual (R|G) must be saved for the second G: matching finds it.
        assert!(req("{G}{R}").feasible(&pool, &[R | G, G]));
        assert!(req("{G}{G}{R}").feasible(&pool, &[R | G, G, ANY]));
        assert!(!req("{G}{G}{R}").feasible(&pool, &[R | G, G]));
    }

    // CR 107.4e, 601.2h. Compare the matcher with explicitly paying every
    // symbol from distinct units. Includes shortages, overlaps and excess mana.
    #[test]
    fn hybrid_matches_exhaustive_assignments() {
        fn can_pay(wants: &[ManaMask], have: &mut [ManaMask]) -> bool {
            let Some((&want, rest)) = wants.split_first() else {
                return true;
            };
            (0..have.len()).any(|i| {
                let t = have[i];
                if t & want == 0 {
                    return false;
                }
                have[i] = 0;
                let ok = can_pay(rest, have);
                have[i] = t;
                ok
            })
        }
        const U: ManaMask = 1 << 1;
        for (cost, wants) in [
            ("{G/U}{R/G}", &[G | U, R | G][..]),
            ("{1}{G/U}{R/G}", &[ANY, G | U, R | G]),
            ("{G}{G/U}{G/U}", &[G, G | U, G | U]),
            ("{1}{U}{G/U}{R/G}", &[ANY, U, G | U, R | G]),
        ] {
            let r = req(cost);
            for n in 0..27 {
                let mut pool = ManaPool::default();
                let mut floating = Vec::new();
                for (i, t) in [ManaType::Green, ManaType::Red, ManaType::Blue]
                    .into_iter()
                    .enumerate()
                {
                    let count = n / 3u32.pow(i as u32) % 3;
                    pool.add(t, count);
                    floating.extend(core::iter::repeat_n(1 << t.index(), count as usize));
                }
                assert_eq!(r.payable_from(&pool), can_pay(wants, &mut floating));
                for a in [G, R, U, G | R, G | U, R | U, ANY] {
                    for b in [G, R, U, G | R, G | U, R | U, ANY] {
                        let mut all = floating.clone();
                        all.extend([a, b]);
                        assert_eq!(
                            r.feasible(&pool, &[a, b]),
                            can_pay(wants, &mut all),
                            "{cost}, {all:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn x_adds_generic() {
        let r = ManaRequirement::from_cost(&ManaCost::parse("{X}{R}").unwrap(), 3);
        assert_eq!(r.total(), 4);
        assert!(r.feasible(&ManaPool::default(), &[R, G, G, G]));
        assert!(!r.feasible(&ManaPool::default(), &[R, G, G]));
    }

    #[test]
    fn generic_choice_only_when_ambiguous() {
        let mut p = ManaPool::default();
        p.add(ManaType::Green, 2);
        p.add(ManaType::Red, 1);
        let r = req("{1}{G}");
        assert!(r.payable_from(&p));
        assert_eq!(r.forced_generic(&p), None, "G or R could pay the {{1}}");
        let mut p2 = ManaPool::default();
        p2.add(ManaType::Green, 3);
        assert!(r.forced_generic(&p2).is_some());
        let mut alloc = [0; 6];
        alloc[ManaType::Red.index()] = 1;
        r.pay(&mut p, &alloc);
        assert_eq!(p.amounts[ManaType::Green.index()], 1);
        assert_eq!(p.total(), 1);
    }
}
