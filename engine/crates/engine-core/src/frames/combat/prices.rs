//! D-899. Payability after attackers tap, for prices with Phyrexian symbols.
//! Generic-only declarations keep the small D-099 budget calculation.

use super::super::{cast, mana};
use crate::declaration::{AttackPrices, Demand, Rules};
use crate::{GameState, ObjectId, PlayerId};
use alloc::collections::BTreeMap;

/// Same work bound as the mana planner's alternatives. Index by aggregate
/// symbols and counts of interchangeable mana creatures, never by complete
/// declarations. No unpaid declaration depends on this table.
const MAX_QUOTES: usize = 4096;

pub(super) fn prices(st: &GameState, player: PlayerId, rules: &Rules) -> Option<AttackPrices> {
    // The common single tax case needs no table when even the most
    // expensive declaration can be paid entirely with life.
    if rules
        .creatures
        .iter()
        .all(|c| c.choices.iter().all(|x| x.cost == 0))
    {
        let symbols: usize = rules
            .creatures
            .iter()
            .map(|c| {
                c.choices
                    .iter()
                    .map(|x| x.phyrexian.len())
                    .max()
                    .unwrap_or(0)
            })
            .sum();
        if let Ok(life) = i32::try_from(symbols.saturating_mul(2))
            && crate::players::can_pay_life(st, player, life as u32)
        {
            return None;
        }
    }
    let groups = mana::attack_groups(st, player, &rules.creatures);
    let source = rules.creatures[0].creature;
    // Bound the generic search separately for each possible set of
    // symbols. Leaving a creature home always keeps the existing row.
    let mut needed = BTreeMap::from([(Demand::default(), 0u32)]);
    for (c, group) in rules.creatures.iter().zip(&groups) {
        if group.is_none() && !c.choices.iter().any(crate::declaration::Choice::taxed) {
            continue;
        }
        let mut next = needed.clone();
        for (d, generic) in needed {
            for x in &c.choices {
                let mut d = d.clone();
                d.add(*group, x);
                let cap = next.entry(d).or_insert(0);
                *cap = (*cap).max(generic.saturating_add(x.cost).min(rules.budget));
                // Adding attackers only increases a demand. Keeping the
                // smallest keys therefore also keeps every prefix of any
                // quoted attack. No extension of a discarded demand can
                // enter the table later.
                if next.len() > MAX_QUOTES {
                    next.pop_last();
                }
            }
        }
        needed = next;
    }

    // A single representative of each tap profile suffices. Reuse it
    // while testing different symbol counts and life/mana splits.
    let mut preview = None;
    let mut last = alloc::vec::Vec::new();
    let mut rows = alloc::vec::Vec::new();
    for (d, cap) in needed {
        if d.symbols == [0; 5] && cap == 0 {
            rows.push((d, 0));
            continue;
        }
        if d.tapped != last {
            let mut counts = d.tapped.clone();
            let mut next = st.clone();
            for (c, g) in rules.creatures.iter().zip(&groups) {
                if let Some(n) = g.and_then(|i| counts.get_mut(i))
                    && *n > 0
                {
                    *n -= 1;
                    next.object_mut(c.creature).tapped = true;
                }
            }
            next.generation += 1;
            next.layer_cache.invalidate();
            preview = Some(next);
            last.clone_from(&d.tapped);
        }
        if let Some(limit) = budget(preview.as_ref().unwrap_or(st), player, source, &d, cap) {
            rows.push((d, limit));
        }
    }
    Some(AttackPrices { groups, rows })
}

/// For these particular colored symbols the affordable generic amounts
/// form an interval. Binary search the last one with the real planner.
fn budget(st: &GameState, player: PlayerId, source: ObjectId, d: &Demand, cap: u32) -> Option<u32> {
    let fits = |n| {
        cast::can_pay(
            st,
            player,
            source,
            &card_model::Cost {
                mana: Some(d.cost(n)),
                ..Default::default()
            },
        )
    };
    if fits(cap) {
        return Some(cap);
    }
    if cap == 0 || !fits(0) {
        return None;
    }
    let (mut lo, mut hi) = (0, cap);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(lo)
}
