//! D-687. See docs/rules-notes/d687-repeat-mill.md.
use card_model::CounterKind;
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Marsh Walker";
const WALKER: &str = "Name:Test Marsh Walker\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ Repeat | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | RepeatSubAbility$ Start | RepeatCheckSVar$ Found | RepeatSVarCompare$ EQ1 | SubAbility$ End | SpellDescription$ Text. | StackDescription$ SpellDescription\n\
 SVar:Start:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Spawn\n\
 SVar:Spawn:DB$ Token | TokenScript$ test_marsh_bug | TokenOwner$ You | Planeswalker$ True | SubAbility$ Sink | SpellDescription$ Text.\n\
 SVar:Sink:DB$ Mill | Defined$ You | NumCards$ 1 | RememberMilled$ True | SubAbility$ Bonus\n\
 SVar:Bonus:DB$ PutCounter | Defined$ Self | CounterType$ LOYALTY | CounterNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card.Insect | ConditionCompare$ EQ1\n\
 SVar:Found:Remembered$Valid Card.Insect\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BUG: &str = "Name:Test Marsh Wasp\nManaCost:B\nTypes:Creature Insect\nPT:2/1\nOracle:";
const LOST: &str = "Name:Test Marsh Fly\nManaCost:B\nTypes:Creature Insect\nPT:1/1\n\
 R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Instead | Description$ Text.\n\
 SVar:Instead:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this creature would be put into a graveyard from anywhere, exile it instead.";
const FALL: &str = "Name:Test Marsh Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
const TOKEN: (&str, &str) = (
    "test_marsh_bug",
    "Name:Test Marsh Bug\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nColors:black\nOracle:",
);
const MORE: &str = "Name:Test Rising Tide\nManaCost:1\nTypes:Enchantment\nR:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ Extra | Description$ Text.\nSVar:Extra:DB$ ReplaceEffect | VarName$ Number | VarValue$ X\nSVar:X:ReplaceCount$Number/Twice\nOracle:Text.";
fn scene(cards: &[&str]) -> Script {
    start(cards, false)
}
fn start(cards: &[&str], double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALKER, BUG, LOST, FALL, MORE], &[TOKEN]),
        687,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Marsh Fall"]);
    sc.cards(A, Library, cards);
    if double {
        sc.card(B, Battlefield, "Test Rising Tide");
    }
    sc.library(B, "Forest", 3);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s.activate(NAME).pay();
    s
}
fn loyalty(s: &Script) -> u32 {
    s.st.object(s.find(A, Battlefield, NAME).unwrap())
        .counters_of(CounterKind::LOYALTY)
}
fn tokens(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::TokenCreated { controller: A, .. }))
}
#[test]
fn test_only_the_current_mill_and_stop_on_the_first_miss() {
    let mut s = scene(&[
        "Test Marsh Wasp",
        "Forest",
        "Test Marsh Wasp",
        "Test Marsh Wasp",
    ]);
    assert_eq!(loyalty(&s), 4);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut other] {
        g.pass_all();
        assert_eq!(tokens(g), 3);
        assert_eq!(loyalty(g), 6);
        assert_eq!(g.st.zones.graveyards[A.index()].len(), 3);
        assert!(g.find(A, Library, "Test Marsh Wasp").is_some());
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), other.st.state_hash());
    let wording =
        card_model::describe::rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap()))
            .join(" ");
    assert!(
        wording.contains("then mill a card. If an Insect card was milled this way"),
        "{wording}"
    );
}
#[test]
fn an_empty_library_still_gets_a_final_token() {
    for n in 0..3 {
        let mut s = scene(&vec!["Test Marsh Wasp"; n]);
        s.pass_all();
        assert_eq!(tokens(&s), n + 1);
        assert_eq!(loyalty(&s), 4 + n as u32);
        assert_eq!(s.st.zones.graveyards[A.index()].len(), n);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn a_milled_card_in_a_public_replacement_zone_can_match() {
    let mut s = scene(&["Forest", "Test Marsh Fly"]);
    s.pass_all();
    assert!(s.find(A, Exile, "Test Marsh Fly").is_some());
    assert_eq!(tokens(&s), 2);
    assert_eq!(loyalty(&s), 5);
}
#[test]
fn removing_the_source_stops_counters_but_not_the_repeat() {
    let mut s = scene(&["Forest", "Test Marsh Wasp"]);
    let walker = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Marsh Fall")
        .target_object(walker)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(tokens(&s), 2);
    assert!(s.find(A, Graveyard, "Forest").is_some());
}
#[test]
fn two_matches_in_one_mill_still_make_one_bonus_and_one_repeat() {
    for second in ["Test Marsh Wasp", "Forest"] {
        let mut s = start(&["Forest", "Forest", second, "Test Marsh Wasp"], true);
        s.pass_all();
        while s.kind() == engine_core::ChoiceKind::OrderGraveyard {
            s.respond(engine_core::Response::Order(
                (0..s.options().len()).rev().collect(),
            ));
        }
        assert_eq!(tokens(&s), 2);
        assert_eq!(loyalty(&s), 5);
        assert_eq!(s.st.zones.graveyards[A.index()].len(), 4);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn require_matching_tests_and_a_complete_loop() {
    for bad in [
        WALKER.replace("Card.Insect |", "Card.Bird |"),
        WALKER.replace("RepeatSVarCompare$ EQ1", "RepeatSVarCompare$ GE2"),
        WALKER.replace("NumCards$ 1", "NumCards$ 2"),
        WALKER.replace("True | SubAbility$ Spawn", "False | SubAbility$ Spawn"),
        WALKER.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        WALKER.replace("CounterNum$ 1", "CounterNum$ 2"),
        WALKER.replace("SubAbility$ End", "SubAbility$ Spawn"),
        WALKER.replace(
            "ConditionCompare$ EQ1",
            "ConditionCompare$ EQ1 | SubAbility$ End",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
