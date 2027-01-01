//! State-based actions (CR 704 (2026-11-06); verbatim text in docs/rules-notes/704-sba.md).
//!
//! `gather` looks at ONE snapshot of the game and returns every applicable SBA as proposed
//! events (plus legend-rule groups that need a choice). `frames::StateCheckFrame` asks the
//! legend-rule choices, then performs everything simultaneously as one event batch through
//! the replacement pipeline (CR 704.3; destruction is replaceable, 704.5g). SBAs are never
//! checked during resolution: only when a player would receive priority (CR 117.5) and in
//! the cleanup step (CR 514.3a).
//!
//! Implemented: 704.5a, b, d, f, g, h, i, j, k, m, n, q, s.

use crate::actions::{GameAction, execute};
use crate::events::{Event, LossReason};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::chars;
use crate::replacement::{MoveCause, Proposed};
use crate::state::{GameResult, GameState};
use crate::zones::Zone;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use card_model::{CardType, CounterKind, Supertype};

#[derive(Debug, Default)]
pub(crate) struct Gathered {
    /// Something was done directly (an Equipment became unattached): check again.
    pub changed: bool,
    pub events: Vec<Proposed>,
    /// CR 903.9a: commanders whose owner may move them to the command zone.
    pub commander: Vec<ObjectId>,
    /// CR 704.5j: (controller, legendary permanents sharing a name).
    pub legend: Vec<(PlayerId, Vec<ObjectId>)>,
    /// CR 704.5x-y. Controller, permanent, eligible players.
    pub protectors: Vec<(PlayerId, ObjectId, Vec<PlayerId>)>,
}

pub(crate) fn gather(st: &mut GameState) -> Gathered {
    let mut g = Gathered::default();
    for p in &st.players {
        if p.has_lost {
            continue;
        }
        // CR 704.3. A prohibited loss can't cause another check.
        // Check the remaining reasons even at nonpositive life.
        let allowed = |reason| crate::players::can_lose_game(st, p.id, reason);
        if p.life <= 0 && allowed(LossReason::ZeroLife) {
            // CR 704.5a
            g.events.push(Proposed::LoseGame {
                player: p.id,
                reason: LossReason::ZeroLife,
            });
        } else if p.drew_from_empty_library && allowed(LossReason::DrewFromEmptyLibrary) {
            // CR 704.5b
            g.events.push(Proposed::LoseGame {
                player: p.id,
                reason: LossReason::DrewFromEmptyLibrary,
            });
        } else if p.commander_damage.values().any(|d| *d >= 21)
            && allowed(LossReason::CommanderDamage)
        {
            // CR 704.6c / 903.10a
            g.events.push(Proposed::LoseGame {
                player: p.id,
                reason: LossReason::CommanderDamage,
            });
        } else if p.counters_of(card_model::CounterKind::POISON) >= 10
            && allowed(LossReason::Poison)
        {
            // CR 704.5c / 122.1f: ten or more poison counters (Commander keeps ten: 903
            // says nothing of poison).
            g.events.push(Proposed::LoseGame {
                player: p.id,
                reason: LossReason::Poison,
            });
        }
    }
    // 704.5b and 704.5h look back only to the previous check.
    for p in &mut st.players {
        p.drew_from_empty_library = false;
    }
    // CR 903.9a: a commander in a graveyard or exile that was put there since SBAs were last
    // checked (still there, as the same object).
    g.commander = core::mem::take(&mut st.commander_moved)
        .into_iter()
        .filter(|id| {
            st.objects
                .get(id)
                .is_some_and(|o| matches!(o.zone, Zone::Graveyard | Zone::Exile))
        })
        .collect();

    // CR 704.5d: a token in a zone other than the battlefield ceases to exist (a phased-out
    // one is still on the battlefield, 702.26d). CR 704.5e: a copy of a spell anywhere but on
    // the stack too.
    for o in st.objects.values() {
        let on_battlefield = matches!(o.zone, Zone::Battlefield | Zone::PhasedOut);
        if (o.is_token && !on_battlefield)
            || (o.spell_copy && o.zone != Zone::Stack
            // CR 723.3c. A prepared permanent keeps its copy in exile.
            && !(o.zone == Zone::Exile && st.prepared_source(o.id).is_some()))
        {
            g.events.push(Proposed::CeaseToExist { object: o.id });
        }
    }

    let mut legends: BTreeMap<(PlayerId, String), Vec<ObjectId>> = BTreeMap::new();
    let mut worlds = Vec::new();
    let mut roles = BTreeMap::<(ObjectId, PlayerId), Vec<ObjectId>>::new();
    let mut dt_flags: Vec<ObjectId> = Vec::new();
    let mut starting = Vec::new();
    let mut unattach: Vec<ObjectId> = Vec::new();
    for &id in &st.zones.battlefield {
        let c = chars(st, id);
        let o = st.object(id);
        // CR 704.5aa. Even a permanent that is leaving
        // during this same check grants its controller speed.
        if c.has(card_model::Keyword::StartYourEngines)
            && st.in_game(c.controller)
            && st.player(c.controller).speed == 0
            && !starting.contains(&c.controller)
        {
            starting.push(c.controller);
            g.events.push(Proposed::IncreaseSpeed {
                player: c.controller,
            });
        }
        if o.deathtouch_damage {
            dt_flags.push(id);
        }
        if c.is(CardType::Creature) {
            let toughness = c.toughness.unwrap_or(0);
            if toughness <= 0 {
                // CR 704.5f
                g.events
                    .push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
            } else if (o.damage_marked >= toughness as u32
                // CR 704.5h: dealt damage by a deathtouch source — marked or not (infect
                // damage puts -1/-1 counters instead, CR 120.3d, but was dealt).
                || o.deathtouch_damage)
                // CR 702.12b: a permanent with indestructible ignores this check.
                && !c.has(card_model::Keyword::Indestructible)
            {
                // CR 704.5g lethal damage / 704.5h deathtouch: destroyed.
                g.events.push(Proposed::moving(
                    id,
                    Zone::Graveyard,
                    MoveCause::DestroyByRule,
                ));
            }
        }
        // CR 704.5i, 306.9: a planeswalker with loyalty 0 goes to its owner's graveyard.
        if c.is(CardType::Planeswalker)
            && o.counters_of(CounterKind::LOYALTY) == 0
            && !crate::players::keep_zero_loyalty(st, c.controller)
        {
            g.events
                .push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
        }
        // CR 310.11, 704.5x-y. Protection is a designation. A
        // departing defender is replaced once the attack is over.
        if c.is(CardType::Battle) {
            let siege = c.has_subtype("Siege");
            let attacking = st.combat.as_ref().is_some_and(|combat| {
                combat
                    .attackers
                    .iter()
                    .any(|a| a.battle == Some(id) && !a.destination_left)
            });
            let replace = match o.protector {
                Some(p) if st.in_game(p) => (p == c.controller) == siege,
                _ => !attacking,
            };
            if replace {
                let players = if siege {
                    st.opponents(c.controller)
                } else {
                    alloc::vec![c.controller]
                };
                if players.is_empty() {
                    g.events
                        .push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
                } else {
                    g.protectors.push((c.controller, id, players));
                }
            }
        }
        // CR 704.5v-w. A Siege waits for *any* triggered ability it
        // sourced, including one not yet on the stack. Merely having
        // zero defense doesn't trigger defeat.
        if c.is(CardType::Battle) && o.counters_of(CounterKind::DEFENSE) == 0 {
            let waiting = c.has_subtype("Siege")
                && (st.pending_triggers.iter().any(|t| t.source == id)
                    || st.stack.iter().any(|s| {
                        matches!(s.kind, crate::stack::StackKind::Ability {
                        source, triggered: true, ..
                    } if source == id)
                    }));
            if !waiting {
                g.events
                    .push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
            }
        }
        // CR 201.2a. Two nameless permanents don't share a name.
        if !c.name.is_empty() && c.supertypes.contains(&Supertype::Legendary) {
            legends
                .entry((c.controller, c.name.clone()))
                .or_default()
                .push(id);
        }
        if c.supertypes.contains(&Supertype::World) {
            worlds.push((id, o.world_since.unwrap_or(o.timestamp)));
        }
        // CR 704.5m / 303.4c: an Aura attached to an illegal object, or to nothing, goes to
        // its owner's graveyard (judged by `attach::may_enchant`).
        if crate::attach::kind(&c) == crate::attach::Kind::Aura {
            if c.has_subtype("Role")
                && let Some(host) = o.attached_to
            {
                roles.entry((host, c.controller)).or_default().push(id);
            }
            let enchant = crate::attach::enchant(st, id);
            let legal = o
                .attached_to
                .is_some_and(|t| crate::attach::may_enchant(st, Some(id), &c, &enchant, t))
                || o.attached_player
                    .is_some_and(|p| crate::attach::may_enchant_player(st, &c, &enchant, p));
            if !legal
                && st
                    .continuous
                    .iter()
                    .any(|ci| ci.source == id && ci.expiry == Some(crate::effects::Expiry::Bestow))
            {
                // CR 702.103f. Keep the same permanent, end bestow.
                unattach.push(id);
            } else if !legal {
                let cause = if o
                    .attached_to
                    .is_some_and(|host| !st.objects.contains_key(&host))
                {
                    MoveCause::UnattachedAura
                } else {
                    MoveCause::Rule
                };
                g.events.push(Proposed::moving(id, Zone::Graveyard, cause));
            }
        } else if o.attached_player.is_some() {
            unattach.push(id);
        } else if let Some(host) = o.attached_to {
            // CR 704.5n,p. Reconfigure permits the initial attachment
            // (301.5c). If a later effect makes the Equipment a
            // creature again, even reconfigure cannot keep it attached.
            if c.is(CardType::Creature) || !crate::attach::may_equip(st, id, &c, host) {
                unattach.push(id);
            }
        }
        // CR 704.5q: +1/+1 and -1/-1 counters annihilate.
        let n = o
            .counters_of(CounterKind::PlusOne)
            .min(o.counters_of(CounterKind::MinusOne));
        if n > 0 {
            for kind in [CounterKind::PlusOne, CounterKind::MinusOne] {
                g.events.push(Proposed::RemoveCounters {
                    object: id,
                    kind,
                    n,
                });
            }
        }
    }
    // CR 101.1, 704.3, 704.5j. A rule exception can apply
    // to some but not all members of a same-name group. Use
    // this snapshot even if the source will leave in this batch.
    for ((player, _), mut ids) in legends {
        if ids.len() < 2 {
            continue;
        }
        // CR 611.2c. A resolving ability can suspend the legend
        // rule for its controller, including later arrivals.
        if crate::effects::lasting_abilities(st).any(|(e, _, a)| {
            e.controller == player && matches!(a, card_model::AbilityDef::IgnoreLegendRule(_))
        }) {
            continue;
        }
        let view = crate::layers::view(st);
        ids.retain(|&id| {
            !st.zones.battlefield.iter().any(|&source| {
                let c = &view[&source];
                c.abilities.iter().any(|&ability| {
                    matches!(st.catalog.ability(ability),
                        card_model::AbilityDef::IgnoreLegendRule(filter)
                        if crate::layers::matches(st, filter, &view[&id], st.object(id), source, c.controller))
                })
            })
        });
        if ids.len() > 1 {
            g.legend.push((player, ids));
        }
    }
    // CR 303.7a, 704.5z. Compare each player's Roles on each host.
    // An illegal newest Aura still counts for this simultaneous check.
    for group in roles.values().filter(|v| v.len() > 1) {
        let newest = group.iter().max_by_key(|&&id| st.object(id).timestamp);
        for &id in group {
            if Some(&id) != newest
                && !g
                    .events
                    .iter()
                    .any(|ev| matches!(ev, Proposed::Move { object, .. } if *object == id))
            {
                g.events
                    .push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
            }
        }
    }
    // CR 704.5k (2026-11-06). Across all players, only the most recently
    // acquired world survives. A tie for newest puts every world in a graveyard.
    if worlds.len() > 1 {
        let latest = worlds.iter().map(|&(_, since)| since).max().unwrap();
        let tied = worlds.iter().filter(|&&(_, since)| since == latest).count() > 1;
        for (id, since) in worlds {
            if tied || since != latest {
                g.events
                    .push(Proposed::moving(id, Zone::Graveyard, MoveCause::Rule));
            }
        }
    }
    // CR 704.5t. Any outstanding room trigger from this visit,
    // even an earlier room's, defers completion of the dungeon.
    for player in st.apnap_order() {
        if let Some(visit)=st.player(player).undercity
            && visit.room.final_room()
            && !st.pending_triggers.iter().any(|t| t.source==visit.object)
            && !st.stack.iter().any(|s|matches!(s.kind,crate::stack::StackKind::Ability{source,triggered:true,..} if source==visit.object))
        {
            execute(st,GameAction::CompleteDungeon{player});
            g.changed=true;
        }
    }
    // CR 704.5s: a Saga past its final chapter is sacrificed.
    g.events.extend(crate::sagas::sacrifices(st));
    for id in dt_flags {
        st.object_mut(id).deathtouch_damage = false;
    }
    if !unattach.is_empty() {
        execute(st, GameAction::UnattachTogether { objects: unattach });
        g.changed = true;
    }
    g
}

/// After a batch that made players lose: end the game if at most one player remains
/// (CR 104.2a / 104.4a); otherwise each loser leaves the game (CR 800.4a).
pub(crate) fn settle_losses(
    st: &mut GameState,
    lost: Vec<PlayerId>,
    sticker_recipients: Option<&alloc::collections::BTreeMap<ObjectId, crate::CardInstanceId>>,
) {
    let remaining: Vec<PlayerId> = st
        .players
        .iter()
        .filter(|p| !p.has_lost)
        .map(|p| p.id)
        .collect();
    match remaining.as_slice() {
        [] => finish(st, None),
        [w] => finish(st, Some(*w)),
        _ => {
            for player in lost {
                crate::actions::execute_move(
                    st,
                    GameAction::LeaveGame { player },
                    crate::actions::MoveContext {
                        countered: false,
                        before: None,
                        sticker_recipients,
                    },
                );
            }
        }
    }
}

/// CR 104.1. Shared with a direct instruction that a player wins.
pub(crate) fn finish(st: &mut GameState, winner: Option<PlayerId>) {
    if st.result.is_none() {
        crate::actions::reveal_face_down(st, None);
        st.result = Some(GameResult { winner });
        st.emit(Event::GameOver { winner });
    }
}
