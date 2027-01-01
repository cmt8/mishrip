//! D-1321. Actual draws, distinct groups of counters and spell identity.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Bead Jar";
const JAR:&str="Name:Test Bead Jar
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Share | TriggerDescription$ Text.
SVar:Share:DB$ Draw | ValidTgts$ Opponent | TgtPrompt$ Choose | TargetMin$ 0 | TargetMax$ Other | RememberDrawn$ AllReplaced | SubAbility$ Place
SVar:Place:DB$ PutCounter | Defined$ Self | CounterType$ BEAD | CounterNum$ 1 | SubAbility$ Put
SVar:Put:DB$ PutCounter | Defined$ Self | CounterType$ BEAD | CounterNum$ HowMany | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:HowMany:Remembered$Amount
SVar:Other:PlayerCountOpponents$Amount
T:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Stamp | TriggerDescription$ Text.
SVar:Stamp:DB$ Effect | RememberObjects$ TriggeredCard | SetChosenNumber$ Beads | ReplacementEffects$ Arrival | ExileOnMoved$ Stack
SVar:Arrival:Event$ Moved | ValidCard$ Card.IsRemembered | Destination$ Battlefield | ReplaceWith$ Grow | ReplacementResult$ Updated
SVar:Grow:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ P1P1 | ETB$ True | CounterNum$ Count$ChosenNumber
SVar:Beads:Count$CardCounters.BEAD
Oracle:Text.";
const FOX: &str = "Name:Test Wire Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const EXTRA:&str="Name:Test Extra Page\nManaCost:0\nTypes:Enchantment
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Twice | Description$ Text.
SVar:Twice:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const VEIL: &str = "Name:Test Bead Veil\nManaCost:0\nTypes:Enchantment\nK:Flash
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Empty Jar\nManaCost:0\nTypes:Instant
A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Tangle Wire\nManaCost:0\nTypes:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn begin(double: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[JAR, FOX, EXTRA, VEIL, ERASE, STOP], &[]),
        1321,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Wire Fox",
            "Test Wire Fox",
            "Test Empty Jar",
            "Test Tangle Wire",
        ],
    );
    sc.card(B, Hand, "Test Bead Veil");
    if double {
        sc.card(B, Battlefield, "Test Extra Page");
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    let jar = s.find(A, Battlefield, NAME).unwrap();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(
        s.options(),
        [B, C, D].map(|p| OptionDesc::Target {
            target: Target::Player(p)
        })
    );
    (s, jar)
}
fn beads(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id)
        .counters_of(CounterKind::Named(CounterName::new("bead").unwrap()))
}
#[test]
fn replaced_draws_are_counted_separately_in_turn_order_and_survive_save() {
    let (mut s, jar) = begin(true);
    let text = rules_text(s.st.card_def(jar)).join(" ").to_lowercase();
    for part in [
        "any number of target opponents",
        "bead counter",
        "for each card drawn",
        "creature spell",
        "additional +1/+1 counter",
    ] {
        assert!(text.contains(part), "{text}");
    }
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![2, 0])).pass_all();
        let draws: Vec<_> = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player, .. } => Some(*player),
                _ => None,
            })
            .collect();
        assert_eq!(draws, [B, B, D]);
        assert_eq!(beads(g, jar), 4);
        let groups: Vec<_> = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::CountersPut { object, n, .. } if *object == jar => Some(*n),
                _ => None,
            })
            .collect();
        assert_eq!(groups, [1, 3]);
    }
    assert_eq!(save_json(&s.st), save_json(&restored.st));
}
#[test]
fn choosing_none_is_distinct_from_losing_all_targets_or_just_one() {
    for (targets, want) in [(vec![], 1), (vec![0], 0), (vec![0, 2], 2)] {
        let (mut s, jar) = begin(false);
        let hide = !targets.is_empty();
        s.respond(Response::Pick(targets));
        if hide {
            s.pass().cast("Test Bead Veil").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(beads(&s, jar), want);
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: B, .. })), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: D, .. })),
            usize::from(want == 2)
        );
    }
}
#[test]
fn use_last_known_or_locked_count_only_for_that_spell() {
    for early in [true, false] {
        let (mut s, jar) = begin(false);
        s.respond(Response::Pick(vec![1, 2])).pass_all();
        assert_eq!(beads(&s, jar), 3);
        s.cast("Test Wire Fox").pay();
        assert_eq!(s.st.stack.len(), 2);
        if !early {
            s.pass_all();
        }
        s.cast("Test Empty Jar").target_object(jar).pay().pass_all();
        assert!(!s.st.still_there(jar));
        if early {
            s.pass_all();
        }
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            let fox = g.find(A, Battlefield, "Test Wire Fox").unwrap();
            assert_eq!(g.st.object(fox).counters_of(CounterKind::PlusOne), 3);
            g.cast("Test Wire Fox").pay().pass_all();
            let others: Vec<_> =
                g.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|id| *id != fox && g.name(*id) == "Test Wire Fox")
                    .collect();
            assert_eq!(others.len(), 1);
            assert_eq!(g.st.object(others[0]).counters_of(CounterKind::PlusOne), 0);
        }
        assert_eq!(save_json(&s.st), save_json(&copy.st));
    }
}
#[test]
fn a_countered_spell_cannot_give_its_entry_counters_to_a_later_one() {
    let (mut s, _) = begin(false);
    s.respond(Response::Pick(vec![]))
        .pass_all()
        .cast("Test Wire Fox")
        .pay()
        .pass_all();
    s.cast("Test Tangle Wire")
        .respond(Response::Pick(vec![0]))
        .pay()
        .pass_all();
    s.cast("Test Wire Fox").pay().pass_all().pass_all();
    let fox = s.find(A, Battlefield, "Test Wire Fox").unwrap();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn altered_draw_memory_count_or_spell_scope_remains_blocked() {
    for (before, after) in [
        ("RememberDrawn$ AllReplaced", "RememberDrawn$ True"),
        ("Remembered$Amount", "Remembered$Power"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("ExileOnMoved$ Stack", "ExileOnMoved$ Hand"),
        ("Count$ChosenNumber", "Count$YourLifeTotal"),
        ("Defined$ ReplacedCard", "Defined$ Self"),
    ] {
        assert!(
            !forge_test_blockers(&JAR.replace(before, after)).is_empty(),
            "{before}"
        );
    }
}
