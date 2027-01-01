//! Keep acceptance by the compiler, reproducible plays, and assertions on
//! specific interactions independent. A failed probe never hides a row.
use crate::{
    interactions,
    replay::{self, Outcome},
};
use card_db::forge::Library;
use harness::ranked::Compilation;
use std::{
    fmt::{self, Write},
    panic::{UnwindSafe, catch_unwind},
};

pub const HEADER: &str = concat!(
    "edhrec_rank,card,compilation,forge_script,blockers,replay,",
    "seed_1,result_1,position_1,decisions_1,events_1,state_hash_1,event_hash_1,",
    "seed_2,result_2,position_2,decisions_2,events_2,state_hash_2,event_hash_2,",
    "cr_version,decision_version,interaction,assertion,errors\r\n"
);

#[derive(Default)]
pub struct Counts {
    cards: usize,
    compiled: usize,
    replayed: usize,
    checked: usize,
    passed: usize,
    failed: usize,
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} cards, {} compiled, {} replayed on both seeds, {} of {} named interactions passed, {} cards with errors",
            self.cards, self.compiled, self.replayed, self.passed, self.checked, self.failed
        )
    }
}

impl Counts {
    pub fn check(&self, strict: bool, require_checks: bool) -> Result<(), String> {
        if self.cards == 0 {
            return Err("empty report".into());
        }
        if self.failed > 0 {
            return Err("investigate errors in the CSV".into());
        }
        if require_checks && self.passed != self.cards {
            return Err("some named interactions did not run".into());
        }
        if strict && self.replayed != self.cards {
            return Err("some cards did not compile or replay twice".into());
        }
        Ok(())
    }
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

// Script's assertion-based interface is convenient for test drivers. Preserve
// the affected card, position or seed and diagnostics in the report on panic.
fn guard<T>(f: impl FnOnce() -> Result<T, String> + UnwindSafe) -> Result<T, String> {
    catch_unwind(f).unwrap_or_else(|p| {
        let msg = p
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| p.downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        Err(format!("panic: {msg}"))
    })
}

fn trial(seed: u64, outcome: Result<Outcome, String>, errors: &mut Vec<String>) -> (bool, String) {
    let label = match outcome {
        Ok(Outcome::Played(position, t)) => {
            return (
                true,
                format!(
                    "{seed},{},{position:?},{},{},{:016x},{:016x}",
                    t.action, t.decisions, t.events, t.state_hash, t.log_hash
                ),
            );
        }
        Ok(Outcome::Unavailable) => "unavailable",
        Ok(Outcome::Cancelled) => "cancelled",
        Err(e) => {
            errors.push(format!("seed {seed}: {e}"));
            "error"
        }
    };
    (false, format!("{seed},{label},,,,,"))
}

pub fn measure(
    lib: &Library,
    entry: Compilation<'_>,
    rank: Option<u32>,
    name: &str,
    counts: &mut Counts,
) -> String {
    counts.cards += 1;
    let mut row = format!(
        "{},{},{},{},{},",
        rank.map(|n| n.to_string()).unwrap_or_default(),
        quoted(name),
        entry.status(),
        quoted(entry.script().unwrap_or_default()),
        quoted(&entry.blockers())
    );
    let rules = engine_core::CR_VERSION;
    let version = engine_core::DecisionVersion::CURRENT;
    let Compilation::Compiled { key, script } = entry else {
        const SKIPPED_TRIAL: &str = ",not run,,,,,";
        write!(
            row,
            "not run,{SKIPPED_TRIAL},{SKIPPED_TRIAL},{rules},{version:?},not run,\"\",\"\"\r\n"
        )
        .expect("write to String");
        return row;
    };
    counts.compiled += 1;
    let mut errors = Vec::new();
    // Key by the canonical script so moving ranks and alternate printings
    // cannot change which two games are attempted.
    let base = engine_core::hash::stable_hash(script);
    let trials = [base, base.wrapping_add(8011)]
        .map(|seed| trial(seed, guard(|| replay::run(lib, key, seed)), &mut errors));
    let replay = if trials.iter().all(|(ok, _)| *ok) {
        counts.replayed += 1;
        "passed"
    } else if errors.is_empty() {
        "incomplete"
    } else {
        "error"
    };
    let (interaction, label) =
        if let Some(case) = interactions::CASES.iter().find(|c| c.card == script) {
            counts.checked += 1;
            let status = match guard(|| case.run(lib)) {
                Ok(()) => {
                    counts.passed += 1;
                    "passed"
                }
                Err(e) => {
                    errors.push(format!("interaction: {e}"));
                    "failed"
                }
            };
            (status, case.label)
        } else {
            ("untested", "")
        };
    counts.failed += usize::from(!errors.is_empty());
    write!(
        row,
        "{replay},{},{},{rules},{version:?},{interaction},{},{}\r\n",
        trials[0].1,
        trials[1].1,
        quoted(label),
        quoted(&errors.join(" | "))
    )
    .expect("write to String");
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Requires the same two caches as the workspace's Forge integration tests.
    #[test]
    fn cached_interactions_and_plays() {
        let lib = harness::try_forge_library().expect("fetch-forge and fetch-bulk first");
        let mut counts = Counts::default();
        for case in interactions::CASES {
            let row = measure(
                &lib,
                Compilation::lookup(&lib, case.card),
                None,
                case.card,
                &mut counts,
            );
            assert_eq!(counts.cards, counts.replayed, "{row}");
            assert_eq!(counts.cards, counts.passed, "{row}");
        }
        counts.check(true, true).unwrap();
    }

    #[test]
    fn unsupported_cards_remain_in_the_denominator() {
        let mut counts = Counts::default();
        let lib = Library::default();
        let reasons = BTreeSet::from(["one".to_owned(), "two".to_owned()]);
        let row = measure(
            &lib,
            Compilation::Blocked {
                script: "Test A",
                blockers: &reasons,
            },
            Some(4),
            "Test A",
            &mut counts,
        );
        assert_eq!(row.split(',').count(), HEADER.split(',').count());
        assert!(row.contains(&format!(
            ",{},{:?},not run,",
            engine_core::CR_VERSION,
            engine_core::DecisionVersion::CURRENT
        )));
        assert!(row.starts_with("4,\"Test A\",blocked,\"Test A\",\"one | two\",not run,"));
        let missing = measure(
            &lib,
            Compilation::Missing,
            Some(5),
            "Test Name, \"B\"",
            &mut counts,
        );
        assert!(missing.starts_with("5,\"Test Name, \"\"B\"\"\",no script,"));
        assert_eq!(
            (
                counts.cards,
                counts.compiled,
                counts.replayed,
                counts.checked
            ),
            (2, 0, 0, 0)
        );
        assert!(counts.check(false, false).is_ok());
        assert!(counts.check(true, false).is_err());
        assert!(counts.check(false, true).is_err());
    }

    #[test]
    fn a_missing_fixture_does_not_earn_gameplay_credit() {
        let mut counts = Counts::default();
        let lib = Library::build(
            &[(
                "disk".into(),
                "Name:Test Disk\nManaCost:0\nTypes:Artifact\nOracle:".into(),
            )],
            &[],
            None,
        );
        let entry = Compilation::lookup(&lib, "Test Disk");
        let row = measure(&lib, entry, None, "Test Disk", &mut counts);
        assert!(row.contains(",compiled,\"Test Disk\",\"\",error,"));
        assert!(row.contains(",untested,\"\",\"seed "));
        assert_eq!((counts.compiled, counts.replayed, counts.failed), (1, 0, 1));
        assert!(counts.check(false, false).is_err());
    }

    #[test]
    fn cancelled_and_missing_actions_are_distinct_from_replay_errors() {
        let mut errors = Vec::new();
        for (outcome, status) in [
            (Outcome::Unavailable, "unavailable"),
            (Outcome::Cancelled, "cancelled"),
        ] {
            let (pass, trial) = trial(17, Ok(outcome), &mut errors);
            assert!(!pass);
            assert!(trial.contains(status));
            assert_eq!(trial.split(',').count(), 7);
        }
        assert!(errors.is_empty());
        let (pass, _) = trial(19, guard(|| panic!("broken assertion")), &mut errors);
        assert!(!pass);
        assert_eq!(errors, ["seed 19: panic: broken assertion"]);
        assert!(Counts::default().check(false, false).is_err());
    }

    #[test]
    fn a_play_without_a_named_check_remains_untested() {
        let counts = Counts {
            cards: 1,
            compiled: 1,
            replayed: 1,
            ..Counts::default()
        };
        assert!(counts.check(true, false).is_ok());
        assert!(counts.check(false, true).is_err());
        let names: BTreeSet<_> = interactions::CASES.iter().map(|c| c.card).collect();
        assert_eq!(names.len(), interactions::CASES.len());
        assert!(!names.is_empty());
    }
}
