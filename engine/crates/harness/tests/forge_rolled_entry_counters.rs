//! D-1869. Resolve an as-enters roll before committing the permanent.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Drake";
const DRAKE: &str = "Name:Test Mist Drake\nManaCost:X X G\nTypes:Creature Drake\nPT:0/0\n\
K:ETBReplacement:Other:Roll\n\
SVar:Roll:DB$ RollDice | Amount$ X | ETB$ True | ResultSVar$ Total | SubAbility$ Add | SpellDescription$ Text.\n\
SVar:Add:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ Total | ETB$ True\n\
SVar:X:Count$xPaid\nOracle:As this creature enters, roll X d6. It enters with that many +1/+1 counters.";
const MORE: &str = "Name:Test Mist Wind\nManaCost:1\nTypes:Artifact\n\
R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const DOUBLE: &str = "Name:Test Mist Dew\nManaCost:1\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const TRIGGER: &str = "T:Mode$ RolledDie | ValidPlayer$ You | ValidResult$ GE1 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\n";
const RETURN: &str = "Name:Test Mist Return\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(drake: &str) -> Scenario {
    let watcher =
        format!("Name:Test Mist Watch\nManaCost:1\nTypes:Artifact\n{TRIGGER}Oracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[drake, MORE, DOUBLE, RETURN, &watcher], &[]),
        1869,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc
}
fn faces(s: &Script) -> Vec<u32> {
    s.events
        .iter()
        .find_map(|e| {
            if let Event::DiceRolled {
                player: A, natural, ..
            } = e
            {
                Some(natural.clone())
            } else {
                None
            }
        })
        .unwrap_or_default()
}
#[test]
fn cr_107_3m_roll_the_announced_x_once_regardless_of_the_number_of_x_symbols() {
    for x in [0, 1, 3] {
        let mut sc = scene(DRAKE);
        let source = sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("As this creature enters, roll X d6")
                && text.contains("total")
                && text.contains("+1/+1 counters"),
            "{text}"
        );
        s.cast(NAME).x(x).pay().pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Resolved { .. })), 1);
        assert_eq!(faces(&s).len(), x as usize);
        assert_eq!(
            s.count(|e| matches!(e, Event::DiceRolled { .. })),
            usize::from(x != 0)
        );
        assert!(s.st.stack.is_empty());
        if x == 0 {
            assert!(s.find(A, Graveyard, NAME).is_some());
        } else {
            let entrant = s.find(A, Battlefield, NAME).unwrap();
            assert_eq!(
                s.st.object(entrant).counters_of(CounterKind::PlusOne),
                faces(&s).iter().sum::<u32>()
            );
        }
    }
}

#[test]
fn cr_706_6_tied_faces_suspend_entry_and_counter_replacements_see_the_retained_total() {
    let drake = DRAKE
        .replace("Amount$ X", "Amount$ X | Sides$ 1")
        .replace("Oracle:", &format!("{TRIGGER}Oracle:"));
    let mut sc = scene(&drake);
    sc.card(A, Hand, NAME);
    sc.cards(
        A,
        Battlefield,
        &["Test Mist Wind", "Test Mist Dew", "Test Mist Watch"],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).x(1).pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::IgnoreLowest, A));
    assert_eq!(s.options().len(), 2);
    assert!(s.find(A, Battlefield, NAME).is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(faces(g), [1]);
        assert_eq!(g.count(|e| matches!(e, Event::DieIgnored { .. })), 1);
        let entrant = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(entrant).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_noncast_entry_with_no_x_does_not_roll_even_with_an_extra_die_replacement() {
    let mut sc = scene(&DRAKE.replace("PT:0/0", "PT:1/1"));
    sc.card(A, Battlefield, "Test Mist Wind");
    sc.card(A, Hand, "Test Mist Return");
    sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Return").target(NAME).pay().pass_all();
    assert!(faces(&s).is_empty());
    let entrant = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(entrant).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn reject_missing_x_mismatched_results_and_other_entry_operations() {
    assert!(forge_test_blockers(DRAKE).is_empty());
    for bad in [
        DRAKE.replace("X X G", "1 G"),
        DRAKE.replace("Count$xPaid", "Count$Valid Creature.YouCtrl"),
        DRAKE.replace("Amount$ X", "Amount$ X | Sides$ 0"),
        DRAKE.replace("Amount$ X", "Amount$ X | EvenOddResults$ True"),
        DRAKE.replace("ETB$ True", "ETB$ False"),
        DRAKE.replace("CounterNum$ Total", "CounterNum$ X"),
        DRAKE.replace("Defined$ Self", "Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
