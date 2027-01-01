//! Run the same match through the host, the seat API and the replay reader.

use super::{Result, product, resolve};
use engine_core::{Event, GameConfig, PlayerId};
use harness::{Agents, PlayOptions, REAL_DECKS, Replay, Setup};
use mishrip_bridge::{DeckCard, PrintingIndex, Session};
use mishrip_core::{Finish, Product, Pull};
use std::collections::BTreeSet;

const SEED: u64 = 1019;
const SAMPLE: [(&str, u64, &str, Finish); 3] = [
    ("4ed", 10, "Birds of Paradise", Finish::Nonfoil),
    ("6ed", 2, "Birds of Paradise", Finish::Nonfoil),
    ("fdn-collector", 359, "Llanowar Elves", Finish::Fracture),
];

pub(super) fn samples(products: &[Product]) -> Result<Vec<(&Product, Pull)>> {
    SAMPLE
        .into_iter()
        .map(|(id, seed, name, finish)| {
            let p = product(products, id)?;
            let pack = p.open_with(seed);
            let pull = p
                .omens
                .iter()
                .find(|o| o.seed == seed)
                .and_then(|o| o.find(&pack))
                .ok_or_else(|| format!("stale {id} omen {seed}"))?;
            if p.cards[pull.card].name != name || pull.finish != finish {
                return Err(format!("unexpected {id} pull for seed {seed}").into());
            }
            Ok((p, *pull))
        })
        .collect()
}

fn templates() -> Vec<Vec<DeckCard>> {
    REAL_DECKS[..2]
        .iter()
        .map(|file| {
            harness::precon_list(file)
                .cards
                .into_iter()
                .flat_map(|(n, name)| std::iter::repeat_n(DeckCard::named(&name), n as usize))
                .collect()
        })
        .collect()
}

pub(super) fn verify(products: &[Product]) -> Result<()> {
    let pulls = samples(products)?;
    let rows = resolve(pulls.iter().map(|(p, pull)| &p.cards[pull.card]))?;
    let setup = Setup::Real { players: 2 };
    let game = setup.game(SEED);
    let catalog = game.catalog.clone();
    let mut decks = templates();
    let mut index = PrintingIndex::default();
    let mut expected = BTreeSet::new();
    for ((p, pull), row) in pulls.iter().zip(rows) {
        let card = &p.cards[pull.card];
        row.register(&mut index, card)?;
        let resolved = index.resolve(p, pull)?;
        let id = resolved.definition(&catalog)?;
        // Only fill an existing slot of that definition. Neither deck order nor
        // the identity of a replayed card can be changed by its illustration.
        let slot = decks[0]
            .iter_mut()
            .find(|slot| slot.printing().is_none() && slot.definition(&catalog) == Ok(id))
            .ok_or_else(|| format!("no matching slot for {}", card.name))?;
        if catalog.get(id).name != card.name || !expected.insert(card.image.id.clone()) {
            return Err(format!("incorrect or repeated printing: {}", card.image.id).into());
        }
        println!(
            "{} {} #{} ({}) -> {} [{}]",
            card.set,
            card.name,
            card.number,
            pull.finish.label(),
            catalog.get(id).name,
            card.image.id
        );
        *slot = resolved;
    }

    let agents = Agents::HeuristicVsRandom;
    let reference = harness::play_from(
        game,
        SEED,
        PlayOptions {
            setup,
            agents,
            check_invariants: true,
            ..Default::default()
        },
    )?;
    let mut table = Session::new(GameConfig::constructed_1v1(), catalog.clone(), &decks, SEED)?;
    let mut bots = [
        agents.make(SEED, 0, &catalog),
        agents.make(SEED, 1, &catalog),
    ];
    let mut held = BTreeSet::new();
    let mut cast = BTreeSet::new();
    let mut resolved = BTreeSet::new();
    for (i, response) in reference.responses.iter().enumerate() {
        let seat = table.pending_player().ok_or("session ended early")?;
        let view = table.view(seat).ok_or("no seat view")?;
        let decision = view.player.decision.as_ref().ok_or("no decision")?;
        if decision != &reference.decisions[i]
            || &bots[seat.index()].decide(&view.player, decision) != response
        {
            return Err(format!("choice {i} diverged from APNAP").into());
        }
        let owner = table.view(PlayerId(0)).unwrap();
        let opponent = table.view(PlayerId(1)).unwrap();
        for object in &owner.player.hand {
            if let Some(print) = owner.printings.get(&object.id) {
                if opponent.printings.contains_key(&object.id) {
                    return Err("the opposing seat saw a private printing".into());
                }
                held.insert(print.image.id.clone());
            }
        }
        for event in owner.events {
            if let Event::SpellCast { spell, .. } = event
                && let Some(print) = owner.printings.get(spell)
            {
                if opponent.printings.get(spell) != Some(print) {
                    return Err("a public printing differed across seats".into());
                }
                cast.insert(print.image.id.clone());
            }
        }
        for object in &owner.player.battlefield {
            if let Some(print) = owner.printings.get(&object.id) {
                resolved.insert(print.image.id.clone());
            }
        }
        table.respond(seat, response.clone())?;
    }
    if held != expected || cast != expected || resolved != expected {
        return Err(format!(
            "incomplete proof: held {held:?}, cast {cast:?}, resolved {resolved:?}"
        )
        .into());
    }
    let hashes = (reference.log_hash, reference.state_hash);
    if table.final_hashes() != Some(hashes) {
        return Err("the bridge changed the final event or state hash".into());
    }
    let replay = Replay::from_json(&serde_json::to_string(&reference.replay())?)?;
    let (end, events) = harness::run_replay(&replay)?;
    if events != reference.events || (end.log_hash, end.state_hash()) != hashes {
        return Err("replay diverged".into());
    }
    println!(
        "Seed {SEED}: {} decisions in {} turns, {:?}",
        reference.decisions.len(),
        reference.turns,
        reference.result
    );
    println!(
        "All {} physical pulls were privately held, cast in public and resolved.",
        cast.len()
    );
    println!(
        "APNAP, bridge and replay agree: log {:016x}, state {:016x}.",
        hashes.0, hashes.1
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulls_are_distinct_physical_copies_in_two_real_decks() {
        let products = mishrip_core::catalog();
        let pulls = samples(&products).unwrap();
        let ids: BTreeSet<_> = pulls
            .iter()
            .map(|(p, x)| &p.cards[x.card].image.id)
            .collect();
        assert_eq!(ids.len(), 3);
        assert_eq!(
            templates().iter().map(Vec::len).collect::<Vec<_>>(),
            [60, 60]
        );
    }
}
