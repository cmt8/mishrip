//! Track production, spending restrictions, carried mana and emptying the pool.

use super::*;

pub(super) fn add_mana(
    st: &mut GameState,
    origin: crate::mana::ManaOrigin,
    amount: u32,
    player: PlayerId,
    mana: ManaType,
    source: Option<ObjectId>,
) -> ActionResult {
    let pl = st.player_mut(player);
    let added = amount.min(u32::MAX - pl.mana_pool.amounts[mana.index()]);
    pl.mana_pool.add(mana, added);
    if !origin.is_empty() && added > 0 {
        if let Some(r) = pl
            .origin_mana
            .iter_mut()
            .find(|r| r.mana == mana && r.origin == origin)
        {
            r.amount += added;
        } else {
            pl.origin_mana.push(crate::mana::OriginUnits {
                mana,
                origin,
                amount: added,
            });
        }
    }
    st.emit(if amount == 1 {
        Event::ManaAdded {
            player,
            mana,
            source,
            restricted: false,
        }
    } else {
        Event::ManaBundleAdded {
            player,
            mana,
            amount,
            source,
            restricted: false,
            ability: None,
        }
    });
    ActionResult::Done
}

pub(super) fn pay_mana(
    st: &mut GameState,
    note_for: Option<ObjectId>,
    spell: Option<ObjectId>,
    player: PlayerId,
    requirement: ManaRequirement,
    generic: [u32; 6],
) -> ActionResult {
    let before = st.player(player).mana_pool;
    requirement.pay(&mut st.player_mut(player).mana_pool, &generic);
    // Which mana left the pool, type by type.
    let after = st.player(player).mana_pool;
    if let Some(id) = spell {
        st.object_mut(id).spent_to_cast = crate::mana::ManaPool {
            amounts: core::array::from_fn(|i| before.amounts[i] - after.amounts[i]),
        };
    }
    let mut mana = Vec::new();
    for t in crate::mana::ManaType::ALL {
        for _ in after.amounts[t.index()]..before.amounts[t.index()] {
            mana.push(t);
        }
    }
    if let Some(id) = note_for
        && let [unit] = mana.as_slice()
        && let Some(so) = st.stack.iter_mut().find(|s| s.id == id)
    {
        so.facts.activation_mana = Some(*unit);
    }
    // D-110: units that carry riders are spent only when chosen (before this) or
    // when nothing else of their type was left to pay with: the last noted first.
    let mut spent: Vec<(ManaType, u32, AbilityId)> = Vec::new();
    let pl = st.player_mut(player);
    for t in crate::mana::ManaType::ALL {
        let mut over = pl
            .rider_mana
            .iter()
            .filter(|r| r.mana == t)
            .map(|r| r.amount)
            .chain(
                pl.origin_mana
                    .iter()
                    .filter(|r| r.mana == t)
                    .map(|r| r.amount),
            )
            .sum::<u32>()
            .saturating_sub(pl.mana_pool.amounts[t.index()]);
        // CR 106.3. Uncommitted units can be used only
        // where all of this type were needed.
        for r in pl.origin_mana.iter_mut().rev().filter(|r| r.mana == t) {
            let n = over.min(r.amount);
            r.amount -= n;
            over -= n;
        }
        for r in pl.rider_mana.iter_mut().rev().filter(|r| r.mana == t) {
            let n = over.min(r.amount);
            if n > 0 {
                r.amount -= n;
                over -= n;
                spent.push((t, n, r.ability));
            }
        }
    }
    pl.rider_mana.retain(|r| r.amount > 0);
    pl.origin_mana.retain(|r| r.amount > 0);
    for (mana, amount, ability) in spent {
        st.emit(Event::CarriedManaSpent {
            player,
            mana,
            amount,
            ability,
            on: None,
        });
    }
    st.emit(Event::ManaPaid {
        player,
        amount: requirement.total(),
        mana,
    });
    if spell.is_some() && requirement.total() > 0 {
        crate::triggers::detect_expend(st, player, requirement.total());
    }
    ActionResult::Done
}

pub(super) struct CarriedMana {
    pub(super) origin: crate::mana::ManaOrigin,
    pub(super) amount: u32,
    pub(super) player: PlayerId,
    pub(super) mana: ManaType,
    pub(super) ability: AbilityId,
    pub(super) chosen: Option<card_model::Chosen>,
    pub(super) source: Option<ObjectId>,
}

pub(super) fn add_carried_mana(st: &mut GameState, details: CarriedMana) -> ActionResult {
    let CarriedMana {
        origin,
        amount,
        player,
        mana,
        ability,
        chosen,
        source,
    } = details;
    // CR 106.6: restricted mana is kept apart; mana whose spending only does
    // something more joins the pool, its units noted (D-110).
    let (restricted, keeps_source, persistent) = match st.catalog.ability(ability) {
        AbilityDef::Mana { spend, riders, .. } => (
            spend.is_some(),
            riders.when_spent.is_some() || riders.haste.is_some() || riders.counters.is_some(),
            false,
        ),
        other => {
            let m = other.persistent_mana().expect("mana producer");
            (m.spend.is_some(), false, !m.empties_normally)
        }
    };
    let from = if keeps_source { source } else { None };
    let pl = st.player_mut(player);
    if !restricted {
        pl.mana_pool.add(mana, amount);
    }
    let list = if restricted {
        &mut pl.restricted_mana
    } else {
        &mut pl.rider_mana
    };
    match list.iter_mut().find(|r| {
        r.mana == mana
            && r.origin == origin
            && r.ability == ability
            && r.persistent == persistent
            && r.chosen == chosen
            && r.source == from
            && r.source_lki.is_none()
    }) {
        Some(r) => r.amount = r.amount.saturating_add(amount),
        None => list.push(crate::state::CarriedMana {
            origin,
            persistent,
            mana,
            amount,
            ability,
            chosen,
            source: from,
            source_lki: None,
        }),
    }
    if amount == 1 {
        st.emit(Event::ManaAdded {
            player,
            mana,
            source,
            restricted,
        });
        st.emit(Event::ManaCarries {
            player,
            mana,
            ability,
        });
    } else {
        st.emit(Event::ManaBundleAdded {
            player,
            mana,
            amount,
            source,
            restricted,
            ability: Some(ability),
        });
    }
    ActionResult::Done
}

pub(super) fn release_restricted_mana(
    st: &mut GameState,
    player: PlayerId,
    entry: u32,
    amount: u32,
    on: Option<ObjectId>,
) -> ActionResult {
    let pl = st.player_mut(player);
    let r = &mut pl.restricted_mana[entry as usize];
    debug_assert!(r.amount >= amount);
    r.amount -= amount;
    let (mana, ability) = (r.mana, r.ability);
    pl.mana_pool.add(mana, amount);
    pl.restricted_mana.retain(|r| r.amount > 0);
    st.emit(Event::CarriedManaSpent {
        player,
        mana,
        amount,
        ability,
        on,
    });
    ActionResult::Done
}

pub(super) fn spend_origin_mana(
    st: &mut GameState,
    player: PlayerId,
    entry: u32,
    amount: u32,
) -> ActionResult {
    let list = &mut st.player_mut(player).origin_mana;
    let r = &mut list[entry as usize];
    debug_assert!(r.amount >= amount);
    r.amount -= amount;
    if r.amount == 0 {
        list.remove(entry as usize);
    }
    ActionResult::Done
}

pub(super) fn spend_rider_mana(
    st: &mut GameState,
    player: PlayerId,
    entry: u32,
    amount: u32,
    on: Option<ObjectId>,
) -> ActionResult {
    let pl = st.player_mut(player);
    let r = &mut pl.rider_mana[entry as usize];
    debug_assert!(r.amount >= amount);
    r.amount -= amount;
    let (mana, ability) = (r.mana, r.ability);
    pl.rider_mana.retain(|r| r.amount > 0);
    st.emit(Event::CarriedManaSpent {
        player,
        mana,
        amount,
        ability,
        on,
    });
    ActionResult::Done
}

pub(super) fn empty_mana_pool(
    st: &mut GameState,
    player: PlayerId,
    keep: [bool; 6],
    convert: Option<ManaType>,
) -> ActionResult {
    if st.player(player).mana_pool.total() == 0 && st.player(player).restricted_mana.is_empty() {
        return ActionResult::Done;
    }
    // CR 511.2, 702.189a. End only this combat's retention.
    // The usual pool rules still see any independent permission.
    if st.turn.step == crate::turn::Step::EndOfCombat {
        let p = &mut st.players[player.index()];
        for entry in p.rider_mana.iter_mut().chain(&mut p.restricted_mana) {
            if entry.persistent
                && st
                    .catalog
                    .ability(entry.ability)
                    .persistent_mana()
                    .is_some_and(|m| m.until_combat_end)
            {
                entry.persistent = false;
            }
        }
    }
    let p = st.player_mut(player);
    // CR 106.6. Keep the records for converted units, including
    // their origin, restriction, riders, and linked choices.
    let change = |t: &mut ManaType| {
        if keep[t.index()] {
            true
        } else if let Some(to) = convert {
            *t = to;
            true
        } else {
            false
        }
    };
    let mut amount = 0u32;
    p.restricted_mana.retain_mut(|r| {
        if !r.persistent && !keep[r.mana.index()] && Some(r.mana) != convert {
            amount = amount.saturating_add(r.amount);
        }
        r.persistent || change(&mut r.mana)
    });
    // Unrestricted mana with riders is already part of the
    // pool. Exclude only individually retained units.
    let mut lost = p.mana_pool;
    for r in &p.rider_mana {
        if r.persistent {
            let n = &mut lost.amounts[r.mana.index()];
            *n = n.saturating_sub(r.amount);
        }
    }
    p.origin_mana.retain_mut(|r| change(&mut r.mana));
    p.rider_mana
        .retain_mut(|r| r.persistent || change(&mut r.mana));
    for t in ManaType::ALL {
        if keep[t.index()] || Some(t) == convert {
            continue;
        }
        let n = lost.amounts[t.index()];
        amount = amount.saturating_add(n);
        p.mana_pool.amounts[t.index()] -= n;
        if let Some(to) = convert {
            p.mana_pool.add(to, n);
        }
    }
    st.layer_cache.invalidate();
    if amount > 0 {
        st.emit(match convert {
            Some(mana) => Event::ManaConverted {
                player,
                mana,
                amount,
            },
            None => Event::ManaEmptied { player, amount },
        });
    }
    ActionResult::Done
}
