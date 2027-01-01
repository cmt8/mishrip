//! Re-run identical, legal responses on a saved copy, starting immediately
//! before the play. A consistent game in which the requested card was never
//! played is not a replay success.
use crate::fixtures::{A, Position};
use card_db::forge::Library;
use engine_core::{
    Agent, ChoiceKind, Event, GameState, ObjectId, OptionDesc, PendingDecision, Primitive, Response,
};
use harness::script::Script;

const LIMIT: usize = 512;

#[derive(Debug, PartialEq, Eq)]
pub struct Trace {
    pub action: &'static str,
    pub decisions: usize,
    pub events: usize,
    pub state_hash: u64,
    pub log_hash: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Played(Position, Trace),
    Unavailable,
    Cancelled,
}

pub fn run(lib: &Library, key: &str, seed: u64) -> Result<Outcome, String> {
    let mut outcome = Outcome::Unavailable;
    for position in Position::candidates() {
        let (game, id) = position.setup(lib, key, seed)?;
        let attempt =
            attempt(position, game, id, seed).map_err(|e| format!("{position:?}: {e}"))?;
        match attempt {
            Outcome::Played(..) => return Ok(attempt),
            Outcome::Cancelled => outcome = Outcome::Cancelled,
            Outcome::Unavailable => {}
        }
    }
    Ok(outcome)
}

fn reload(st: &GameState) -> Result<GameState, String> {
    let copy = harness::load_json(&harness::save_json(st)).map_err(|e| e.to_string())?;
    if st.state_hash() != copy.state_hash() {
        return Err("save/load changed the state hash".into());
    }
    Ok(copy)
}

fn action(o: &OptionDesc, id: ObjectId) -> bool {
    matches!(o, OptionDesc::CastSpell{card} | OptionDesc::CastFace{card,..} |
        OptionDesc::CastWith{card,..} | OptionDesc::ZoneCast{card,..} | OptionDesc::PlayLand{card} |
        OptionDesc::PlayLandFace{card,..} | OptionDesc::Suspend{card,..} if *card == id)
}

fn attempt(position: Position, game: Script, id: ObjectId, seed: u64) -> Result<Outcome, String> {
    let Script { mut st, next, .. } = game;
    st.check_invariants()?;
    let d = next.ok_or("game ended in fixture setup")?;
    if d.kind != ChoiceKind::Priority || d.player != A {
        return Err(format!(
            "expected priority for player 0, got {:?} for {:?}",
            d.kind, d.player
        ));
    }
    let Some(index) = d.options.iter().position(|o| action(o, id)) else {
        return Ok(Outcome::Unavailable);
    };
    let suspended = matches!(d.options[index], OptionDesc::Suspend { .. });
    let instance = st.object(id).card_instance;
    let mut current = id;
    let mut played = None;
    let mut agent = ai::RandomAgent::new(seed);
    let mut response = Response::Pick(vec![index]);
    let mut copy = reload(&st)?;
    let mut events = 0;
    for decisions in 1..=LIMIT {
        let a = engine_core::step(&mut st, response.clone())
            .map_err(|e| format!("step {decisions}: {e:?}"))?;
        let b = engine_core::step(&mut copy, response)
            .map_err(|e| format!("replay step {decisions}: {e:?}"))?;
        st.check_invariants()?;
        copy.check_invariants()?;
        if a.next != b.next || a.truth != b.truth {
            return Err(format!("event or decision divergence at step {decisions}"));
        }
        if decisions % 31 == 1 {
            copy = reload(&copy)?;
        }
        events += a.truth.len();
        for event in a.truth {
            match event {
                Event::ZoneChange {
                    old,
                    new,
                    card_instance,
                    ..
                } if old == current => {
                    if card_instance != instance {
                        return Err("card instance changed".into());
                    }
                    current = new;
                }
                Event::SpellCast {
                    player: A, spell, ..
                } if spell == current => played = Some("cast"),
                Event::LandPlayed { player: A, land } if land == current => played = Some("land"),
                _ => {}
            }
        }
        let settled = (!suspended || played.is_some())
            && st.stack.is_empty()
            && a.next
                .as_ref()
                .is_some_and(|n| n.kind == ChoiceKind::Priority);
        if a.next.is_none() || settled || decisions % 31 == 1 {
            let state_hash = st.state_hash();
            if state_hash != copy.state_hash() || st.log_hash != copy.log_hash {
                return Err(format!(
                    "state or event hash divergence at step {decisions}"
                ));
            }
            if a.next.is_none() || settled {
                return Ok(match played {
                    Some(action) => Outcome::Played(
                        position,
                        Trace {
                            action,
                            decisions,
                            events,
                            state_hash,
                            log_hash: st.log_hash,
                        },
                    ),
                    None => Outcome::Cancelled,
                });
            }
        }
        let next = a.next.ok_or("missing decision")?;
        response = answer(&st, &next, suspended, &mut agent)?;
    }
    Err(format!("did not settle within {LIMIT} decisions"))
}

fn answer(
    st: &GameState,
    d: &PendingDecision,
    suspended: bool,
    agent: &mut impl Agent,
) -> Result<Response, String> {
    Ok(match (&d.kind, &d.prim) {
        (ChoiceKind::PlayNow { free: true, .. }, _) if suspended => Response::Pick(vec![0]),
        (ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers, _) => Response::Pick(vec![]),
        (ChoiceKind::Priority, _) => Response::Pick(vec![
            d.options
                .iter()
                .position(|o| matches!(o, OptionDesc::Pass))
                .ok_or("priority without a pass option")?,
        ]),
        (_, Primitive::PickNumber { min, max }) => {
            Response::Number((*max).min(min.saturating_add(1)))
        }
        _ => agent.decide(&engine_core::player_view(st, d.player), d),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{GameConfig, testing::Scenario, zones::Zone};

    fn play(name: &str, zone: Zone) -> Outcome {
        let catalog = harness::forge_test_catalog(
            &[
                "Name:Test Disk\nManaCost:0\nTypes:Artifact\nOracle:",
                "Name:Test Moor\nManaCost:no cost\nTypes:Land\nOracle:",
            ],
            &[],
        );
        let mut s = Scenario::new(GameConfig::commander(2), catalog, 123);
        // A different playable copy is always available.
        s.card(A, Zone::Hand, name);
        let id = s.card(A, zone, name);
        attempt(Position::Main, Script::new(s.build()), id, 123).unwrap()
    }

    #[test]
    fn only_a_play_of_the_selected_instance_counts() {
        for (name, expected) in [("Test Disk", "cast"), ("Test Moor", "land")] {
            assert_eq!(play(name, Zone::Graveyard), Outcome::Unavailable);
            let first = play(name, Zone::Hand);
            assert_eq!(first, play(name, Zone::Hand));
            let Outcome::Played(_, trace) = first else {
                panic!("missing {expected}")
            };
            assert_eq!(trace.action, expected);
            assert!(trace.decisions > 0 && trace.events > 0);
        }
    }
}
