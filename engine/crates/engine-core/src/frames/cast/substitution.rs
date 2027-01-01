//! D-1535, D-2607. CR 609.4b. Keep actual mana types so spending
//! restrictions and mana-spent triggers see exactly what was used.
use super::{ManaPool, ManaRequirement, ManaType, Primitive, after_symbols};
use alloc::{vec, vec::Vec};

const COLORS: usize = 5;

fn shift(price: &mut ManaRequirement, i: usize, n: u32, source: ManaType) {
    price.specific[i] -= n;
    price.specific[source.index()] = price.specific[source.index()].saturating_add(n);
}

pub(super) fn apply(
    mut price: ManaRequirement,
    chosen: &[u32],
    source: ManaType,
) -> ManaRequirement {
    for (i, &n) in chosen.iter().enumerate() {
        shift(&mut price, i, n, source);
    }
    price
}

/// Minimize the ordinary mana needed after the already fixed colors.
/// First reserve the substitute for unavoidable deficits. Each remaining
/// symbol-only substitute can free one ordinary unit for generic.
/// Further substitutions only trade one ordinary unit for another.
pub(super) fn best(
    mut price: ManaRequirement,
    start: usize,
    pool: &ManaPool,
    symbols: &ManaPool,
    source: ManaType,
) -> ManaRequirement {
    for i in (start..COLORS).filter(|&i| i != source.index()) {
        let need =
            price.specific[i].saturating_sub(pool.amounts[i].saturating_add(symbols.amounts[i]));
        shift(&mut price, i, need, source);
    }
    let mut spare = symbols.amounts[source.index()].saturating_sub(price.specific[source.index()]);
    for i in (start..COLORS).filter(|&i| i != source.index()) {
        let n = spare.min(price.specific[i].saturating_sub(symbols.amounts[i]));
        shift(&mut price, i, n, source);
        spare -= n;
    }
    price
}

/// Feasible amounts form an integer interval. A unit can be reassigned
/// along a payment path one at a time. Search outward from a known
/// completion to avoid iterating over an unbounded X.
fn bounds(
    price: ManaRequirement,
    i: usize,
    pool: &ManaPool,
    symbols: &ManaPool,
    source: ManaType,
) -> (u32, u32) {
    let feasible = |n| {
        let mut trial = price;
        shift(&mut trial, i, n, source);
        after_symbols(
            best(trial, i + 1, pool, symbols, source),
            price.generic,
            symbols,
        )
        .payable_from(pool)
    };
    let n = price.specific[i];
    let pivot = n - best(price, i, pool, symbols, source).specific[i];
    debug_assert!(feasible(pivot));
    let (mut low, mut high) = (0, pivot);
    while low < high {
        let mid = low + (high - low) / 2;
        if feasible(mid) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    let min = low;
    (low, high) = (pivot, n);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if feasible(mid) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    (min, low)
}

/// Ask only when both choices can finish. A resumed frame has already
/// applied its prefix and will not offer those units a second time.
pub(super) fn choose(
    mut price: ManaRequirement,
    chosen: &mut Vec<u32>,
    pool: &ManaPool,
    symbols: &ManaPool,
    source: ManaType,
) -> Result<ManaRequirement, (ManaType, Primitive)> {
    while chosen.len() < COLORS {
        let i = chosen.len();
        let n = price.specific[i];
        if n == 0 || i == source.index() {
            chosen.push(0);
            continue;
        }
        let (lo, hi) = bounds(price, i, pool, symbols, source);
        if lo != hi {
            return Err((
                ManaType::ALL[i],
                Primitive::Allocate {
                    total: n,
                    per_min: vec![n - hi, lo],
                    per_max: vec![n - lo, hi],
                },
            ));
        }
        shift(&mut price, i, lo, source);
        chosen.push(lo);
    }
    Ok(price)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_all_small_two_color_payments_and_legal_splits() {
        for source in [ManaType::Colorless, ManaType::Green] {
            check_source(source);
        }
    }
    fn check_source(source: ManaType) {
        // Two colors, mandatory units of the substitute and generic mana. Independently
        // vary unrestricted and symbol-only supplies from zero to two.
        for mut code in 0..3_u32.pow(10) {
            let mut digit = || {
                let n = code % 3;
                code /= 3;
                n
            };
            let counts = |a, b, n| {
                let mut v = [a, b, 0, 0, 0, 0];
                v[source.index()] = n;
                v
            };
            let want = counts(digit(), digit(), digit());
            let generic = digit();
            let pool = ManaPool {
                amounts: counts(digit(), digit(), digit()),
            };
            let symbols = ManaPool {
                amounts: counts(digit(), digit(), digit()),
            };
            let price = ManaRequirement {
                generic,
                specific: want,
                ..Default::default()
            };
            let legal = |a: u32, b: u32| {
                let cost = counts(want[0] - a, want[1] - b, want[source.index()] + a + b);
                let mut remaining = 0;
                for (i, n) in cost.into_iter().enumerate() {
                    let ordinary = n.saturating_sub(symbols.amounts[i]);
                    if ordinary > pool.amounts[i] {
                        return false;
                    }
                    remaining += pool.amounts[i] - ordinary;
                }
                remaining >= generic
            };
            let can = |a| (0..=want[1]).any(|b| legal(a, b));
            let mut splits = (0..=want[0]).filter(|a| can(*a));
            let min = splits.next();
            let covered = after_symbols(best(price, 0, &pool, &symbols, source), generic, &symbols)
                .payable_from(&pool);
            assert_eq!(covered, min.is_some(), "{price:?} {pool:?} {symbols:?}");
            if let Some(min) = min {
                let max = splits.next_back().unwrap_or(min);
                assert_eq!(bounds(price, 0, &pool, &symbols, source), (min, max));
                for a in min..=max {
                    let fixed = apply(price, &[a], source);
                    let (lo, hi) = bounds(fixed, 1, &pool, &symbols, source);
                    for b in 0..=want[1] {
                        assert_eq!(legal(a, b), (lo..=hi).contains(&b));
                    }
                }
            }
        }
    }
}
