//! D-1755. See docs/rules-notes/d1755-graveyard-shuffle-draw.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TURN: &str = "Name:Test Moss Return\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Pump | IsCurse$ True | ValidTgts$ Player | SubAbility$ Gather | SpellDescription$ Text.\n\
SVar:Gather:DB$ ChangeZone | ValidTgts$ Card | TargetMin$ 0 | TargetMax$ 2 | TargetsWithDefinedController$ ParentTarget | Origin$ Graveyard | Destination$ Library | Shuffle$ True | SubAbility$ Replace\n\
SVar:Replace:DB$ Draw | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Library | Destination$ Graveyard | Execute$ Cycle | TriggerDescription$ Text.\n\
SVar:Cycle:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Library | ChangeType$ Card.YouOwn | Shuffle$ True | SpellDescription$ Text.\n\
Oracle:Text.\\nWhen Test Moss Return goes to your graveyard from your library, shuffle your graveyard into your library.";
const NAME: &str = "Test Moss Return";
const MILL: &str = "Name:Test Moss Mill\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Moss Ice\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const REPLACE: &str = "Name:Test Moss Ash\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
Oracle:If a card or token would be put into a graveyard from anywhere, exile it instead.";
const MASK: &str = "Name:Test Moss Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TURN, MILL, EXILE, REPLACE, MASK], &[]),
        1755,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn shuffles(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Shuffled{player} if *player==B))
}
#[test]
fn draw_after_shuffle_and_no_trigger_from_the_stack() {
    let mut sc = setup();
    let card = sc.card(A, Hand, NAME);
    let chosen = sc.card(B, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("shuffles up to two target cards")
            && text.contains("your graveyard from your library")
            && text.contains("shuffle your graveyard into your library"),
        "{text}"
    );
    s.cast(NAME)
        .target_player(B)
        .target_object(chosen)
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(shuffles(&s), 1);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Hand, "Forest").is_some());
    assert!(s.find(B, Library, "Island").is_some());
}
#[test]
fn one_legal_card_keeps_the_draw_when_the_player_is_illegal() {
    for choose in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, NAME);
        sc.card(B, Hand, "Test Moss Veil");
        let card = sc.card(B, Graveyard, "Island");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_player(B);
        if choose {
            s.target_object(card);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass().cast("Test Moss Veil").pass_all().pass_all();
        assert_eq!(shuffles(&s), 0);
        assert_eq!(s.st.object(card).zone, Graveyard);
        assert_eq!(s.find(A, Hand, "Forest").is_some(), choose);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!choose)
        );
    }
}
#[test]
fn milling_creates_a_respondable_trigger_that_sees_the_current_graveyard() {
    let mut sc = setup();
    sc.card(B, Library, NAME);
    sc.card(B, Graveyard, "Island");
    sc.cards(
        A,
        Hand,
        &["Test Moss Mill", "Test Moss Ice", "Test Moss Mill"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Mill").target_player(B).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    let card = s.find(B, Graveyard, NAME).unwrap();
    s.cast("Test Moss Ice").target_object(card).pass_all();
    s.cast("Test Moss Mill").target_player(B).pass_all();
    assert_eq!(s.st.zones.list(Graveyard, B).len(), 2);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        assert_eq!(shuffles(g), 1);
        assert!(g.st.zones.list(Graveyard, B).is_empty());
        assert_eq!(g.st.zones.list(Library, B).len(), 6);
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 3);
        assert!(g.find(B, Exile, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn replacement_to_exile_prevents_the_trigger() {
    let mut sc = setup();
    sc.card(B, Library, NAME);
    sc.card(A, Battlefield, "Test Moss Ash");
    sc.card(A, Hand, "Test Moss Mill");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Mill").target_player(B).pass_all();
    assert!(s.find(B, Exile, NAME).is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(shuffles(&s), 0);
}
#[test]
fn unsupported_qualifiers_stay_blocked() {
    for bad in [
        TURN.replace("DB$ Draw", "DB$ Draw | Defined$ Targeted"),
        TURN.replace("DB$ Draw", "DB$ Draw | Optional$ True"),
        TURN.replace("Origin$ Library", "Origin$ Hand"),
        TURN.replace("Card.YouOwn", "Creature.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
