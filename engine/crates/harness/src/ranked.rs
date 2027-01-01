//! `forge-coverage --ranked`: how much of what Commander players actually play compiles,
//! and what blocks the rest. Pure data in, a struct out; printing is separate.

use std::collections::{BTreeMap, BTreeSet};

/// The tiers of the table: the top 100, 300, … cards by EDHREC rank.
pub const TIERS: [u32; 6] = [100, 300, 1000, 2000, 5000, 10000];
/// How many blockers each list shows, and how many blocked cards.
pub const LIST_BLOCKERS: usize = 40;
pub const LIST_CARDS: usize = 60;

#[derive(Debug, PartialEq, Eq)]
pub struct Tier {
    pub top: u32,
    /// Cards in the tier that Forge has a script for.
    pub cards: usize,
    pub compiled: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ranked {
    pub tiers: Vec<Tier>,
    /// The tier the rest describes: rank <= `top`.
    pub top: u32,
    pub blocked: usize,
    /// Blocked cards with exactly one distinct blocker.
    pub one_blocker: usize,
    /// (blocker, cards it alone blocks), most first, ties by name.
    pub alone: Vec<(String, usize)>,
    /// (blocker, cards whose list has it), most first, ties by name.
    pub any: Vec<(String, usize)>,
    /// (rank, card, its blockers) of the most played blocked cards.
    pub worst: Vec<(u32, String, Vec<String>)>,
}

/// `name` as the scripts know it: the full name first, then the front face
/// (Scryfall names two-faced cards "Front // Back").
fn script_name<'a>(name: &'a str, known: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    if known(name) {
        return Some(name);
    }
    let front = name.split(" // ").next().unwrap_or(name);
    (front != name && known(front)).then_some(front)
}

/// Printing aliases apply to both supported and blocked scripts. The export
/// retains the original name even when the script is filed under another one.
pub fn printing_name<'a>(name: &'a str, aliases: &'a BTreeMap<String, String>) -> &'a str {
    aliases
        .get(name)
        .or_else(|| aliases.get(name.split(" // ").next()?))
        .map_or(name, String::as_str)
}

/// One lookup for the catalog check, ranked CSV and per-card gameplay probes.
/// A compiled script only says that the compiler accepted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Compilation<'a> {
    Compiled {
        /// Name a deck would request, which may be a printing alias.
        key: &'a str,
        script: &'a str,
    },
    Blocked {
        script: &'a str,
        blockers: &'a BTreeSet<String>,
    },
    Missing,
}

impl<'a> Compilation<'a> {
    pub fn lookup(lib: &'a card_db::forge::Library, name: &'a str) -> Self {
        compilation(
            name,
            &lib.printing_names,
            &|s| lib.cards.contains_key(s),
            &lib.blocked,
        )
    }

    pub fn status(&self) -> &'static str {
        match self {
            Self::Compiled { .. } => "compiled",
            Self::Blocked { .. } => "blocked",
            Self::Missing => "no script",
        }
    }

    pub fn script(&self) -> Option<&'a str> {
        match self {
            Self::Compiled { script, .. } | Self::Blocked { script, .. } => Some(script),
            Self::Missing => None,
        }
    }

    pub fn blockers(&self) -> String {
        match self {
            Self::Blocked { blockers, .. } => blockers
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" | "),
            _ => String::new(),
        }
    }
}

fn compilation<'a>(
    name: &'a str,
    aliases: &'a BTreeMap<String, String>,
    compiled: &dyn Fn(&str) -> bool,
    blocked: &'a BTreeMap<String, BTreeSet<String>>,
) -> Compilation<'a> {
    let known = |s: &str| {
        let script = aliases.get(s).map_or(s, String::as_str);
        compiled(script) || blocked.contains_key(script)
    };
    let Some(key) = script_name(name, &known) else {
        return Compilation::Missing;
    };
    let script = aliases.get(key).map_or(key, String::as_str);
    if compiled(script) {
        Compilation::Compiled { key, script }
    } else {
        Compilation::Blocked {
            script,
            blockers: &blocked[script],
        }
    }
}

/// Verify every eligible card, including those with no script. Require
/// deck-facing names to resolve to the compiled definition in one catalog
/// with all referenced tokens. An empty snapshot is not a passing check.
pub fn verify_ranked(
    lib: &card_db::forge::Library,
    ranks: impl IntoIterator<Item = (String, u32)>,
    top: u32,
) -> Result<usize, Vec<String>> {
    let mut rows: Vec<_> = ranks
        .into_iter()
        .filter(|(_, rank)| *rank <= top)
        .map(|(name, rank)| (rank, name))
        .collect();
    rows.sort();
    if rows.is_empty() {
        return Err(vec![format!("No eligible cards through rank {top}")]);
    }
    let mut errors = Vec::new();
    let mut entries = Vec::new();
    for (rank, name) in &rows {
        match Compilation::lookup(lib, name) {
            Compilation::Compiled { key, script } => entries.push((rank, name, key, script)),
            blocked @ Compilation::Blocked { .. } => {
                errors.push(format!("#{rank} {name}: {}", blocked.blockers()))
            }
            Compilation::Missing => errors.push(format!("#{rank} {name}: no script")),
        }
    }

    // Start without built-in cards so they cannot mask a missing import.
    let catalog = lib.catalog_for(
        &card_model::CardCatalog::default(),
        entries.iter().map(|x| x.2),
    )?;
    for (rank, name, key, primary) in entries {
        if !catalog.find(key).is_some_and(|id| {
            let def = catalog.get(id);
            !def.token && def.name == primary && catalog.find(primary) == Some(id)
        }) {
            errors.push(format!(
                "#{rank} {name}: catalog lookup of {key} did not resolve to {primary}"
            ));
        }
    }
    if errors.is_empty() {
        Ok(rows.len())
    } else {
        Err(errors)
    }
}

/// CSV of the local Commander-legal EDHREC snapshot. Keep unscripted cards
/// visible here even though the scripted-card percentages exclude them.
pub fn ranked_csv(
    ranks: impl IntoIterator<Item = (String, u32)>,
    aliases: &BTreeMap<String, String>,
    compiled: &dyn Fn(&str) -> bool,
    blocked: &BTreeMap<String, BTreeSet<String>>,
    top: u32,
) -> String {
    use std::fmt::Write;
    let mut rows: Vec<_> = ranks
        .into_iter()
        .filter(|(_, rank)| *rank <= top)
        .map(|(name, rank)| (rank, name))
        .collect();
    rows.sort();
    let mut out = String::from("edhrec_rank,card,status,forge_script,blockers\r\n");
    let escape = |s: &str| s.replace('"', "\"\"");
    for (rank, name) in rows {
        let entry = compilation(&name, aliases, compiled, blocked);
        let status = entry.status();
        write!(
            out,
            "{rank},\"{}\",{status},\"{}\",\"{}\"\r\n",
            escape(&name),
            escape(entry.script().unwrap_or_default()),
            escape(&entry.blockers())
        )
        .expect("write to String");
    }
    out
}

fn sorted(counts: BTreeMap<&str, usize>, n: usize) -> Vec<(String, usize)> {
    let mut rows: Vec<(&str, usize)> = counts.into_iter().collect();
    rows.sort_by_key(|&(name, c)| (std::cmp::Reverse(c), name));
    rows.into_iter()
        .take(n)
        .map(|(b, c)| (b.to_string(), c))
        .collect()
}

/// `ranks`: (Scryfall name, EDHREC rank) of Commander-legal cards. `compiled`: whether a
/// script name compiles. `blocked`: script name -> what blocks it. Cards with neither a
/// compiled nor a blocked script are left out. `n`: the tier to break down.
pub fn ranked(
    ranks: impl IntoIterator<Item = (String, u32)>,
    compiled: &dyn Fn(&str) -> bool,
    blocked: &BTreeMap<String, BTreeSet<String>>,
    n: u32,
) -> Ranked {
    let mut tiers: Vec<Tier> = TIERS
        .iter()
        .map(|&top| Tier {
            top,
            cards: 0,
            compiled: 0,
        })
        .collect();
    let mut r = Ranked {
        top: n,
        ..Default::default()
    };
    let known = |s: &str| compiled(s) || blocked.contains_key(s);
    let mut ranks: Vec<(u32, String)> = ranks.into_iter().map(|(n, r)| (r, n)).collect();
    ranks.sort();
    let (mut alone, mut any): (BTreeMap<&str, usize>, BTreeMap<&str, usize>) = Default::default();
    for (rank, name) in &ranks {
        let Some(script) = script_name(name, &known) else {
            continue;
        };
        let ok = compiled(script);
        for t in tiers.iter_mut().filter(|t| *rank <= t.top) {
            t.cards += 1;
            t.compiled += usize::from(ok);
        }
        if ok || *rank > n {
            continue;
        }
        let Some(blockers) = blocked.get(script) else {
            continue;
        };
        r.blocked += 1;
        if blockers.len() == 1 {
            r.one_blocker += 1;
        }
        for b in blockers {
            *any.entry(b.as_str()).or_default() += 1;
            if blockers.len() == 1 {
                *alone.entry(b.as_str()).or_default() += 1;
            }
        }
        if r.worst.len() < LIST_CARDS {
            r.worst
                .push((*rank, name.clone(), blockers.iter().cloned().collect()));
        }
    }
    r.tiers = tiers;
    r.alone = sorted(alone, LIST_BLOCKERS);
    r.any = sorted(any, LIST_BLOCKERS);
    r
}

impl std::fmt::Display for Ranked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "\nCommander-legal cards by EDHREC rank (with a Forge script): cards / compile"
        )?;
        for t in &self.tiers {
            let percent = 100.0 * t.compiled as f64 / t.cards.max(1) as f64;
            // One decimal would round the last few blocked entries to 100%.
            let display = if percent >= 99.95 && t.compiled < t.cards {
                format!("{:.2}", percent.min(99.99))
            } else {
                format!("{percent:.1}")
            };
            writeln!(
                f,
                "  top {:6}: {:6} cards, {:6} compile ({display}%)",
                t.top, t.cards, t.compiled
            )?;
        }
        writeln!(
            f,
            "\nin the top {}: {} blocked, {} of them by exactly one blocker",
            self.top, self.blocked, self.one_blocker
        )?;
        writeln!(f, "\nblockers that alone block the most cards")?;
        for (b, c) in &self.alone {
            writeln!(f, "  {c:6}  {b}")?;
        }
        writeln!(f, "\nblockers in the most cards' lists")?;
        for (b, c) in &self.any {
            writeln!(f, "  {c:6}  {b}")?;
        }
        writeln!(f, "\nthe most played blocked cards")?;
        for (rank, name, blockers) in &self.worst {
            writeln!(f, "#{rank} {name}: {}", blockers.join(" | "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn sample() -> Ranked {
        let ranks = vec![
            ("Test Alpha".to_string(), 1),
            ("Test Beta".to_string(), 2),
            ("Test Gamma // Test Delta".to_string(), 100),
            ("Test Epsilon".to_string(), 101),
            ("Test Zeta".to_string(), 3),
            ("Test Eta".to_string(), 4),
            ("Test Theta // Test Iota".to_string(), 5),
            ("Test Unscripted".to_string(), 6),
        ];
        let ok = ["Test Alpha", "Test Gamma"];
        let mut blocked = BTreeMap::new();
        blocked.insert("Test Beta".to_string(), set(&["b:x"]));
        blocked.insert("Test Epsilon".to_string(), set(&["b:x"]));
        blocked.insert("Test Zeta".to_string(), set(&["b:y", "b:x"]));
        blocked.insert("Test Eta".to_string(), set(&["b:y"]));
        // A split card is known by its full name.
        blocked.insert("Test Theta // Test Iota".to_string(), set(&["b:z"]));
        ranked(ranks, &|s| ok.contains(&s), &blocked, 100)
    }

    #[test]
    fn csv_keeps_names_and_reports_the_same_scripts_as_the_table() {
        let aliases = BTreeMap::from([("Test Aka".into(), "Test Primary".into())]);
        let blocked = BTreeMap::from([("Test Primary".into(), set(&["b:z", "b:\"quoted\""]))]);
        let names = [
            ("Test Unknown".to_owned(), 5),
            ("Test Aka // Back".into(), 3),
            ("Test, \"One\" // Test Back".into(), 1),
            ("Test Outside".into(), 6),
            ("Test Split // Pair".into(), 3),
        ];
        let ok = |s: &str| s == "Test, \"One\"" || s == "Test Split // Pair";
        let csv = ranked_csv(names.clone(), &aliases, &ok, &blocked, 5);
        assert_eq!(
            csv,
            concat!(
                "edhrec_rank,card,status,forge_script,blockers\r\n",
                "1,\"Test, \"\"One\"\" // Test Back\",compiled,\"Test, \"\"One\"\"\",\"\"\r\n",
                "3,\"Test Aka // Back\",blocked,\"Test Primary\",\"b:\"\"quoted\"\" | b:z\"\r\n",
                "3,\"Test Split // Pair\",compiled,\"Test Split // Pair\",\"\"\r\n",
                "5,\"Test Unknown\",no script,\"\",\"\"\r\n"
            )
        );
        let table = ranked(
            names
                .into_iter()
                .map(|(s, r)| (printing_name(&s, &aliases).to_owned(), r)),
            &ok,
            &blocked,
            5,
        );
        assert_eq!(table.tiers[0].compiled, 2);
        assert_eq!(table.tiers[0].cards, 3);
        assert_eq!(table.blocked, 1);
    }

    #[test]
    fn catalog_check_requires_every_eligible_card_including_unscripted_names() {
        let lib = card_db::forge::Library::build(&[
            ("1".into(),"Name:Test Primary\nVariant:UniversesWithin:FlavorName:Test Printing\nManaCost:1\nTypes:Artifact\nOracle:".into()),
            ("2".into(),"Name:Test Front\nManaCost:1\nTypes:Artifact\nOracle:".into()),
            ("3".into(),"Name:Test Blocked\nManaCost:1\nTypes:Sorcery\nA:SP$ Subgame | SpellDescription$ Text.\nOracle:Text.".into()),
        ], &[], None);
        let ranks = [
            ("Test Front // Test Back".to_owned(), 3),
            ("Test Printing".into(), 1),
            ("Test Unknown".into(), 5),
            ("Test Blocked".into(), 4),
        ];
        assert_eq!(verify_ranked(&lib, ranks.clone(), 3), Ok(2));
        let errors = verify_ranked(&lib, ranks, 5).unwrap_err();
        assert_eq!(errors.len(), 2);
        assert!(errors[0].starts_with("#4 Test Blocked: ") && errors[0].contains("Subgame"));
        assert_eq!(errors[1], "#5 Test Unknown: no script");
        assert!(verify_ranked(&lib, [], 5000).is_err());
        let mut wrong = lib;
        wrong.cards.get_mut("Test Front").unwrap().def.name = "Test Different".into();
        assert!(verify_ranked(&wrong, [("Test Front".into(), 1)], 1).is_err());
    }

    #[test]
    fn rounded_percentages_never_hide_incomplete_tiers() {
        let r = Ranked {
            tiers: vec![
                Tier {
                    top: 5000,
                    cards: 4989,
                    compiled: 4988,
                },
                Tier {
                    top: 10000,
                    cards: 9988,
                    compiled: 9988,
                },
            ],
            ..Default::default()
        };
        let printed = r.to_string();
        assert!(printed.contains("4988 compile (99.98%)"), "{printed}");
        assert!(printed.contains("9988 compile (100.0%)"), "{printed}");
    }

    #[test]
    fn tiers_count_scripted_cards_and_compiled() {
        let r = sample();
        // Unscripted card is left out; rank 101 is outside the top 100.
        assert_eq!(
            r.tiers[0],
            Tier {
                top: 100,
                cards: 6,
                compiled: 2
            }
        );
        assert_eq!(r.tiers[1].cards, 7);
        assert_eq!(r.tiers[1].compiled, 2);
    }

    #[test]
    fn blocked_and_exactly_one_blocker() {
        let r = sample();
        // Beta, Zeta, Eta, Theta (Epsilon is rank 101).
        assert_eq!(r.blocked, 4);
        assert_eq!(r.one_blocker, 3);
    }

    #[test]
    fn lists_break_ties_by_name_and_matching_uses_full_or_front() {
        let r = sample();
        assert_eq!(
            r.alone,
            vec![
                ("b:x".to_string(), 1),
                ("b:y".to_string(), 1),
                ("b:z".to_string(), 1)
            ]
        );
        assert_eq!(
            r.any,
            vec![
                ("b:x".to_string(), 2),
                ("b:y".to_string(), 2),
                ("b:z".to_string(), 1)
            ]
        );
        let names: Vec<&str> = r.worst.iter().map(|w| w.1.as_str()).collect();
        assert_eq!(
            names,
            [
                "Test Beta",
                "Test Zeta",
                "Test Eta",
                "Test Theta // Test Iota"
            ]
        );
        assert_eq!(r.worst[1].2, vec!["b:x".to_string(), "b:y".to_string()]);
    }
}
