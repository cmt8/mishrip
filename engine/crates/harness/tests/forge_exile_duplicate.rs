//! D-472. See docs/rules-notes/d472-exile-duplicate.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    client::Seat,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Survey";
const SPELL:&str="Name:Test Survey
ManaCost:0
Types:Instant
A:SP$ Repeat | RepeatSubAbility$ Start | RepeatCheckSVar$ Taken | RepeatSVarCompare$ EQ0 | RepeatDefined$ Imprinted | RepeatPresent$ Card.sharesNameWith Remembered | RepeatCompare$ EQ0 | SubAbility$ End
SVar:Start:DB$ Pump | RememberObjects$ Imprinted | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearImprinted$ True | SubAbility$ Next
SVar:Next:DB$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | Imprint$ True | SubAbility$ Keep
SVar:Keep:DB$ ChangeZone | ConditionCheckSVar$ Match | ConditionSVarCompare$ EQ0 | Origin$ Exile | Destination$ Hand | Defined$ Imprinted | Optional$ True | SubAbility$ Exhausted
SVar:Exhausted:DB$ StoreSVar | SVar$ Taken | Type$ Number | Expression$ 1 | ConditionCheckSVar$ Empty | ConditionSVarCompare$ EQ0
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True | SubAbility$ Reset
SVar:Reset:DB$ StoreSVar | SVar$ Taken | Type$ Number | Expression$ 0
SVar:Taken:Count$ValidHand Card.IsImprinted
SVar:Match:Imprinted$Valid Card.sharesNameWith Remembered
SVar:Empty:Count$ValidLibrary Card.YouOwn";

fn run(library: &[&str], extra: &[&str]) -> Script {
    let mut cards = vec![SPELL];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        472,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Mountain", 6);
    sc.card(A, Exile, "Island");
    sc.cards(A, Library, library);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s
}

fn names(s: &Script, z: Zone) -> Vec<String> {
    s.st.zones.list(z, A).iter().map(|&id| s.name(id)).collect()
}

fn offered(s: &Script, name: &str) {
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::KeepExiled);
    let [OptionDesc::Card { card }, OptionDesc::Decline] = s.options() else {
        panic!()
    };
    assert_eq!(s.name(*card), name);
    assert_eq!(s.st.object(*card).zone, Exile);
    for seat in [Seat::Player(B), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert!(v.decision.is_none() && v.revealed.is_empty());
        assert!(v.exile.iter().any(|o| o.id == *card));
    }
}

#[test]
fn unrelated_exiles_do_not_count_and_the_last_card_can_be_kept() {
    let mut s = run(&["Plains", "Island"], &[]);
    offered(&s, "Island");
    assert_eq!(names(&s, Library), ["Plains"]);
    s.respond(Response::Pick(vec![1]));
    offered(&s, "Plains");
    s.respond(Response::Pick(vec![0]));
    assert_eq!(names(&s, Hand), ["Plains"]);
    assert_eq!(names(&s, Exile), ["Island", "Island"]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.in_game(A));
}

#[test]
fn a_duplicate_ends_resolution_without_an_offer_even_after_reload() {
    let mut s = run(&["Mountain", "Island", "Swamp", "Island"], &[]);
    s.respond(Response::Pick(vec![1]));
    offered(&s, "Swamp");
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for run in [&mut s, &mut loaded] {
        run.respond(Response::Pick(vec![1]));
        assert_eq!(run.kind(), ChoiceKind::Priority);
        assert_eq!(names(run, Library), ["Mountain"]);
        assert!(names(run, Hand).is_empty());
        assert_eq!(names(run, Exile), ["Island", "Island", "Swamp", "Island"]);
    }
    assert_eq!(save_json(&s.st), save_json(&loaded.st));
}

#[test]
fn the_first_accepted_card_ends_the_search_immediately() {
    let mut s = run(&["Plains", "Island"], &[]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(names(&s, Hand), ["Island"]);
    assert_eq!(names(&s, Library), ["Plains"]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn exhausting_the_library_does_not_attempt_a_draw() {
    for count in [0, 1] {
        let mut s = run(&["Plains"; 1][..count], &[]);
        if count == 1 {
            s.respond(Response::Pick(vec![1]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.in_game(A) && names(&s, Hand).is_empty());
    }
}

#[test]
fn the_import_requires_exact_conditions_and_cleanup() {
    for (a, b) in [
        ("DigNum$ 1", "DigNum$ 2"),
        ("RepeatCompare$ EQ0", "RepeatCompare$ LE1"),
        ("Card.IsImprinted", "Card.IsRemembered"),
        ("Card.YouOwn", "Card"),
        ("Optional$ True", "Optional$ False"),
        ("Expression$ 1", "Expression$ 2"),
        ("Destination$ Hand", "Destination$ Hand | Tapped$ True"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("SVar$ Taken", "SVar$ Other"),
        ("Match:Imprinted", "Match:Remembered"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}

#[test]
fn sharing_only_one_half_of_a_split_card_is_enough() {
    const LEFT: &str = "Name:Test Ridge
ManaCost:U
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
AlternateMode:Split
Oracle:Text.

ALTERNATE

Name:Test Plain
ManaCost:R
Types:Instant
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
    let right = LEFT.replace("Test Ridge", "Test Glen");
    let mut s = run(
        &[
            "Forest",
            "Test Ridge // Test Plain",
            "Test Glen // Test Plain",
        ],
        &[LEFT, &right],
    );
    offered(&s, "Test Glen // Test Plain");
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(names(&s, Library), ["Forest"]);
    assert_eq!(
        names(&s, Exile),
        [
            "Island",
            "Test Glen // Test Plain",
            "Test Ridge // Test Plain"
        ]
    );
}
