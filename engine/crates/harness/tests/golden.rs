//! Golden hashes (spec §10.3). Pin each decision protocol. Regenerate
//! the current set only via `cargo run -p harness -- bless` and review the diff.
//! Each archived set is independent of the regeneration command.
use engine_core::DecisionVersion;
use harness::{PlayOptions, Setup, golden_line, play_from};

fn verify(text: &str, version: DecisionVersion) {
    let mut cases = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        let mut parts = line.split_whitespace();
        let setup = Setup::parse(parts.next().unwrap()).expect("setup label");
        let seed: u64 = parts.next().unwrap().parse().expect("seed");
        let opts = PlayOptions {
            setup,
            ..Default::default()
        };
        let rec = play_from(setup.game_with_decision_version(seed, version), seed, opts).unwrap();
        assert_eq!(
            golden_line(&rec),
            line,
            "golden hash changed for {} seed {seed} under {version:?}",
            setup.label()
        );
        cases.push((setup, seed));
    }
    assert_eq!(cases, harness::GOLDEN);
}

#[test]
fn golden_hashes() {
    verify(include_str!("golden/games.txt"), DecisionVersion::CURRENT);
}

#[test]
fn original_decision_hashes() {
    verify(include_str!("golden/games-v1.txt"), DecisionVersion::V1);
}

#[test]
fn battlefield_order_decision_hashes() {
    verify(include_str!("golden/games-v2.txt"), DecisionVersion::V2);
}
