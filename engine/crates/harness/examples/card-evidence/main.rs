//! Per-card evidence against real, cached Forge scripts. See docs/coverage.md.
mod fixtures;
mod interactions;
mod replay;
mod report;

use harness::ranked::Compilation;
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

const USAGE: &str = "card-evidence [--from N] [--top N] [--strict]
card-evidence --card NAME [--strict]
card-evidence --checks [--strict]

Default: Commander-legal cards through EDHREC rank 5000. CSV to stdout.
--checks selects every named interaction, regardless of EDHREC rank.
--strict also fails for missing scripts, blockers or incomplete replays.";

#[derive(Debug, PartialEq, Eq)]
enum Selection {
    Ranked { from: u32, top: u32 },
    Card(String),
    Checks,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<(Selection, bool), String> {
    let mut args = args.into_iter();
    let mut from = None;
    let mut top = None;
    let mut other = None;
    let mut strict = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--strict" if !strict => strict = true,
            "--checks" if other.is_none() => other = Some(Selection::Checks),
            "--card" if other.is_none() => {
                let name = args
                    .next()
                    .filter(|s| !s.trim().is_empty() && !s.starts_with("--"))
                    .ok_or("--card needs a name")?;
                other = Some(Selection::Card(name));
            }
            "--from" | "--top" => {
                let n = args
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .filter(|&n| n > 0)
                    .ok_or_else(|| format!("{arg} needs a positive integer"))?;
                let dest = if arg == "--from" { &mut from } else { &mut top };
                if dest.replace(n).is_some() {
                    return Err(format!("repeated {arg}"));
                }
            }
            _ => return Err(format!("unknown or repeated option {arg}")),
        }
    }
    match other {
        Some(_) if from.is_some() || top.is_some() => {
            Err("choose either ranks or a named selection".into())
        }
        Some(sel) => Ok((sel, strict)),
        None => {
            let (from, top) = (from.unwrap_or(1), top.unwrap_or(5000));
            if from > top {
                return Err("--from exceeds --top".into());
            }
            Ok((Selection::Ranked { from, top }, strict))
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    if args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return Ok(());
    }
    let (selection, strict) = parse(args).map_err(|e| format!("{e}\n{USAGE}"))?;
    let mut rows: Vec<(Option<u32>, String)> = match &selection {
        Selection::Ranked { from, top } => card_db::scryfall::load_bulk_ranks()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|(_, r)| (from..=top).contains(&r))
            .map(|(name, r)| (Some(r), name))
            .collect(),
        Selection::Card(name) => vec![(None, name.clone())],
        Selection::Checks => interactions::CASES
            .iter()
            .map(|c| (None, c.card.into()))
            .collect(),
    };
    if rows.is_empty() {
        return Err("no cards in the selection".into());
    }
    rows.sort();
    let lib = harness::try_forge_library()?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut counts = report::Counts::default();
    write!(out, "{}", report::HEADER).map_err(|e| e.to_string())?;
    for (rank, name) in rows {
        let entry = Compilation::lookup(&lib, &name);
        let row = report::measure(&lib, entry, rank, &name, &mut counts);
        out.write_all(row.as_bytes()).map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    eprintln!("{counts}");
    counts.check(strict, selection == Selection::Checks)
}

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("card-evidence: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_nonempty_selections() {
        for args in [
            vec!["--top", "0"],
            vec!["--top", "-1"],
            vec!["--from", "11", "--top", "10"],
            vec!["--card"],
            vec!["--card", "--strict"],
            vec!["--card", " "],
            vec!["--checks", "--from", "2"],
            vec!["--top", "1", "--top", "2"],
            vec!["--checks", "--card", "A"],
            vec!["--stric"],
        ] {
            assert!(
                parse(args.iter().map(|s| s.to_string())).is_err(),
                "{args:?}"
            );
        }
        assert_eq!(
            parse(["--strict", "--top", "9000", "--from", "5001"].map(String::from)),
            Ok((
                Selection::Ranked {
                    from: 5001,
                    top: 9000
                },
                true
            ))
        );
    }
}
