//! D-1650. A reflexive trigger depends on searching, not finding.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Scout Route";
const SEARCH: &str = "Name:Test Scout Route\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic,Town | ChangeNum$ 1 | Tapped$ True | RememberSearcher$ True | SubAbility$ After | SpellDescription$ Text.\n\
 SVar:After:DB$ ImmediateTrigger | Execute$ Reward | ConditionCheckSVar$ Count$RememberedSize | SubAbility$ Clear | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 2 | ValidTgts$ Creature.YouCtrl\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Search. When you do, put two +1/+1 counters on target creature you control.";
const SCOUT: &str = "Name:Test Pond Guide\nManaCost:G\nTypes:Creature Frog Scout\nPT:2/2\nOracle:";
const TOWN: &str =
    "Name:Test Walking Town\nManaCost:no cost\nTypes:Land Creature Town Frog\nPT:1/2\nOracle:";
const WALL: &str = "Name:Test Archive Wall\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Archive Veil\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ LimitSearchLibrary | Description$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEARCH, SCOUT, TOWN, WALL, VEIL], &[]),
        1650,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}

#[test]
fn cr_603_12_choose_the_target_after_the_land_enters_and_the_library_is_shuffled() {
    let mut sc = scene();
    let land = sc.card(A, Library, "Test Walking Town");
    sc.card(A, Library, "Test Pond Guide");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    let words = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        words.contains("When you search your library this way")
            && words.contains("target creature"),
        "{words}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 9);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "living land",
            |_, o| matches!(o,engine_core::OptionDesc::Card{card} if *card==land),
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        let fresh = g.find(A, Battlefield, "Test Walking Town").unwrap();
        assert!(g.st.object(fresh).tapped);
        assert!(g.find(A, Graveyard, NAME).is_some());
        g.target_object(fresh);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.object(fresh).counters_of(PlusOne), 0);
        g.pass_all();
        assert_eq!(g.st.object(fresh).counters_of(PlusOne), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_701_23b_and_f_a_restricted_search_that_finds_nothing_is_still_a_search() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Archive Veil");
    let guide = sc.card(A, Battlefield, "Test Pond Guide");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.options().len(), 4);
    s.respond(Response::Pick(vec![]))
        .target_object(guide)
        .pass_all();
    assert_eq!(s.st.object(guide).counters_of(PlusOne), 2);
}

#[test]
fn no_trigger_after_a_prohibited_search_and_no_target_required_on_cast() {
    for prohibited in [true, false] {
        let mut sc = scene();
        if prohibited {
            sc.card(B, Battlefield, "Test Archive Wall");
            sc.card(A, Battlefield, "Test Pond Guide");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        if !prohibited {
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            usize::from(!prohibited)
        );
    }
}

#[test]
fn mismatched_search_records_are_rejected() {
    // The one-card blocker probe has no additional Town definition.
    let probe = SEARCH.replace("Land.Basic,Town", "Land.Basic");
    assert!(
        forge_test_blockers(&probe).is_empty(),
        "{:?}",
        forge_test_blockers(&probe)
    );
    for (old, new) in [
        ("Count$RememberedSize", "Count$Valid Creature"),
        ("RememberSearcher$ True", "RememberSearcher$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Origin$ Library", "Origin$ Graveyard"),
        ("ChangeNum$ 1", "ChangeNum$ 1 | Optional$ True"),
    ] {
        assert!(
            !forge_test_blockers(&probe.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
