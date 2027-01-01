//! How much searching declarations take in real games (D-099). Ignored by default (it plays
//! hundreds of games): `cargo test --release -p harness --test declaration_work -- --ignored
//! --nocapture`. For every declaration of attackers or blockers it repeats, from the view
//! the deciding seat gets, the check the engine makes at each question
//! (`Rules::legal_with_work`, the same pure function on the same rules), and sums the work and
//! the wall time per declaration.

use engine_core::declaration::Work;
use engine_core::{Agent, ChoiceKind, PlayerId};
use harness::{Agents, Setup};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Stats {
    declarations: Vec<(Work, Duration, String)>,
}

fn play(
    mut st: engine_core::GameState,
    seed: u64,
    agents: Agents,
    label: &str,
    max: usize,
) -> Stats {
    let n = st.num_players() as u8;
    let mut bots: Vec<Box<dyn Agent>> = (0..n).map(|s| agents.make(seed, s, &st.catalog)).collect();
    let mut out = engine_core::start(&mut st);
    let mut stats = Stats::default();
    let mut current: Option<((PlayerId, ChoiceKind), Work, Duration)> = None;
    let mut decisions = 0;
    while let Some(d) = out.next.clone() {
        if decisions >= max {
            break;
        }
        let v = engine_core::player_view(&st, d.player);
        if matches!(
            d.kind,
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers
        ) && let Some(p) = &v.declaration_rules
        {
            let key = (d.player, d.kind);
            let fixed: Vec<_> = p.answered.iter().map(|a| Some(*a)).collect();
            let t = Instant::now();
            let (_, w) = p.rules.legal_with_work(&fixed, p.answered.len());
            let dt = t.elapsed();
            let same = current
                .as_ref()
                .is_some_and(|(k, _, _)| k.0 == key.0 && k.1 == key.1 && !p.answered.is_empty());
            if !same {
                if let Some((_, w0, t0)) = current.take() {
                    stats
                        .declarations
                        .push((w0, t0, format!("{label} seed {seed}")));
                }
                current = Some((key, Work::default(), Duration::ZERO));
            }
            let c = current.as_mut().unwrap();
            c.1 += w;
            c.2 += dt;
        } else if let Some((_, w0, t0)) = current.take() {
            stats
                .declarations
                .push((w0, t0, format!("{label} seed {seed}")));
        }
        let r = bots[d.player.index()].decide(&v, &d);
        out = engine_core::step(&mut st, r).expect("legal");
        decisions += 1;
    }
    stats
}

/// Each player's creatures for the requirement games (the same kinds as in
/// `client_boundary.rs`: every requirement and restriction built).
fn duty_cards() -> Vec<&'static str> {
    vec![
        "Name:Test Work Berserker\nManaCost:1 R\nTypes:Creature Berserker\nPT:2/2\n\
        S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ CARDNAME attacks each combat if able.\n\
        Oracle:This creature attacks each combat if able.",
        "Name:Test Work Companion\nManaCost:1 W\nTypes:Creature Hyena\nPT:3/2\n\
        K:CARDNAME can't attack alone.\nOracle:This creature can't attack alone.",
        "Name:Test Work Sentry\nManaCost:1 W\nTypes:Creature Soldier\nPT:1/3\n\
        S:Mode$ MustBlock | ValidCreature$ Card.Self | Description$ CARDNAME blocks each combat if able.\n\
        Oracle:This creature blocks each combat if able.",
        "Name:Test Work Brute\nManaCost:2 B\nTypes:Creature Ogre\nPT:3/3\nK:Menace\nOracle:Menace",
        "Name:Test Work Lure\nManaCost:2 G\nTypes:Creature Beast\nPT:2/2\n\
        K:All creatures able to block CARDNAME do so.\nOracle:All creatures able to block this creature do so.",
        "Name:Test Work Decoy\nManaCost:2 G\nTypes:Creature Beast\nPT:2/2\n\
        K:CARDNAME must be blocked if able.\nOracle:This creature must be blocked if able.",
        "Name:Test Work Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:",
    ]
}

fn duty_game(seed: u64, copies: usize) -> engine_core::GameState {
    let cards = duty_cards();
    let names: Vec<String> = cards
        .iter()
        .map(|c| {
            c.lines()
                .next()
                .unwrap()
                .trim_start_matches("Name:")
                .to_string()
        })
        .collect();
    let cat = harness::forge_test_catalog(&cards, &[]);
    let mut sc =
        engine_core::testing::Scenario::new(engine_core::GameConfig::commander(4), cat, seed);
    for p in 0..4u8 {
        sc.library(PlayerId(p), "Forest", 30);
        for _ in 0..copies {
            for name in &names {
                sc.card(PlayerId(p), engine_core::zones::Zone::Battlefield, name);
            }
        }
    }
    sc.turn(
        PlayerId((seed % 4) as u8),
        engine_core::turn::Step::PrecombatMain,
    );
    sc.build()
}

fn report(what: &str, mut d: Vec<(Work, Duration, String)>) {
    if d.is_empty() {
        println!("{what}: no declarations");
        return;
    }
    let n = d.len();
    let pct = |v: &mut Vec<u64>, q: f64| {
        v.sort_unstable();
        v[((v.len() as f64 - 1.0) * q).round() as usize]
    };
    let mut nodes: Vec<u64> = d.iter().map(|x| x.0.nodes).collect();
    let mut flows: Vec<u64> = d.iter().map(|x| x.0.flows).collect();
    d.sort_by_key(|x| x.1);
    let worst = d.last().unwrap();
    println!(
        "{what}: {n} declarations; nodes p99 {} max {}; flows p99 {} max {}; slowest {:?} ({}, {:?}); median {:?}",
        pct(&mut nodes, 0.99),
        nodes.last().unwrap(),
        pct(&mut flows, 0.99),
        flows.last().unwrap(),
        worst.1,
        worst.2,
        worst.0,
        d[n / 2].1,
    );
}

fn parallel<F: Fn(u64) -> Stats + Sync>(
    seeds: std::ops::RangeInclusive<u64>,
    f: F,
) -> Vec<(Work, Duration, String)> {
    let seeds: Vec<u64> = seeds.collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut all = Vec::new();
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..5)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&seed) = seeds.get(i) else {
                            break mine;
                        };
                        mine.extend(f(seed).declarations);
                    }
                })
            })
            .collect();
        for h in hs {
            all.extend(h.join().unwrap());
        }
    });
    all
}

#[test]
#[ignore]
fn declaration_work() {
    let forge = Setup::parse("forge-4p").unwrap();
    report(
        "forge-4p random, seeds 1-200",
        parallel(1..=200, |s| {
            play(
                forge.game(s),
                s,
                Agents::Random,
                "forge-4p random",
                usize::MAX,
            )
        }),
    );
    report(
        "forge-4p heuristic, seeds 1-150",
        parallel(1..=150, |s| {
            play(
                forge.game(s),
                s,
                Agents::Heuristic,
                "forge-4p heuristic",
                usize::MAX,
            )
        }),
    );
    for copies in [1, 3] {
        report(
            &format!("requirement games, {copies} of each of 7 creatures per player, random"),
            parallel(1..=20, |s| {
                play(
                    duty_game(s, copies),
                    s,
                    Agents::Random,
                    "duty random",
                    3_000,
                )
            }),
        );
        report(
            &format!("requirement games, {copies} of each of 7 creatures per player, heuristic"),
            parallel(1..=20, |s| {
                play(
                    duty_game(s, copies),
                    s,
                    Agents::Heuristic,
                    "duty heuristic",
                    3_000,
                )
            }),
        );
    }
}
