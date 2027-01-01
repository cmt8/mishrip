//! D-1085. The first qualifying event belongs to the player’s turn history.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Valley Nursery";
const WATCH: &str = "Name:Test Valley Nursery\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Dig | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Dig:DB$ Mill | NumCards$ 2 | Defined$ You | Optional$ True\n\
T:Mode$ ChangesZoneAll | ValidCards$ Land.YouOwn+!token | Origin$ Any | Destination$ Graveyard | TriggerZones$ Battlefield | FirstTime$ True | Execute$ Hatch | TriggerDescription$ Text.\n\
SVar:Hatch:DB$ Token | TokenScript$ test_valley_bug | TokenOwner$ You\nOracle:At the beginning of your upkeep, you may mill two cards.\\nWhenever one or more land cards are put into your graveyard from anywhere for the first time each turn, create a 1/1 Insect creature token.";
const BUG: &str = "Name:Test Valley Bug\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:";
const MILL: &str = "Name:Test Valley Survey\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Valley Clear\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | SpellDescription$ Text.\nOracle:Text.";
const COAST: &str = "Name:Test Valley Coast\nManaCost:no cost\nTypes:Land\nOracle:";
const CREATE: &str = "Name:Test Valley Grow\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_valley_coast | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Valley Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Valley Fire\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, MILL, EXILE, CREATE, BREAK, ASH],
            &[("test_valley_bug", BUG), ("test_valley_coast", COAST)],
        ),
        1085,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Valley Survey",
            "Test Valley Survey",
            "Test Valley Clear",
        ],
    );
    sc
}

#[test]
fn one_trigger_for_two_lands_and_no_more_until_next_turn() {
    let mut sc = board();
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Swamp");
    sc.card(A, Hand, "Test Valley Fall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("from anywhere for the first time each turn"),
        "{text}"
    );
    s.cast("Test Valley Survey")
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    assert!(player_view(&s.st, B).players[0].land_entered_graveyard_this_turn);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let start = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Valley Bug").is_some());
        g.cast("Test Valley Clear").pass_all();
        assert!(g.find(A, Graveyard, "Forest").is_none());
        g.cast("Test Valley Survey")
            .pass_all()
            .keep_graveyard_order();
        assert!(g.st.stack.is_empty());
        g.pass_all().pass_all();
        assert_eq!(g.st.turn.active, B);
        assert!(!player_view(&g.st, B).players[0].land_entered_graveyard_this_turn);
        g.pass().cast("Test Valley Fall").target("Swamp").pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
    }
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 2);
    assert_eq!(&s.events[start..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn the_history_precedes_the_watcher_even_when_the_first_cards_leave() {
    let mut sc = board();
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Survey")
        .pass_all()
        .keep_graveyard_order()
        .cast("Test Valley Clear")
        .pass_all()
        .cast(NAME)
        .pass_all()
        .cast("Test Valley Survey")
        .pass_all()
        .keep_graveyard_order();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, "Test Valley Bug").is_none());
}
#[test]
fn another_graveyard_a_land_token_and_exile_instead_do_not_count() {
    let mut sc = board();
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Swamp");
    sc.cards(
        A,
        Hand,
        &["Test Valley Grow", "Test Valley Fall", "Test Valley Fall"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Fall").target("Swamp").pass_all();
    let view = player_view(&s.st, B);
    assert!(view.players[1].land_entered_graveyard_this_turn);
    assert!(!view.players[0].land_entered_graveyard_this_turn);
    assert!(s.st.stack.is_empty());
    s.cast("Test Valley Grow")
        .pass_all()
        .cast("Test Valley Fall")
        .target("Test Valley Coast")
        .pass_all();
    assert!(!player_view(&s.st, B).players[0].land_entered_graveyard_this_turn);
    assert!(s.st.stack.is_empty());
    s.cast("Test Valley Survey").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut sc = board();
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Valley Fire");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Survey").pass_all();
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(s.st.stack.is_empty());
    assert!(!player_view(&s.st, B).players[0].land_entered_graveyard_this_turn);
}
#[test]
fn unsupported_histories_stay_blocked() {
    for card in [
        WATCH.replace("FirstTime$ True", "FirstTime$ False"),
        WATCH.replace("Land.YouOwn+!token", "Creature.YouOwn+!token"),
        WATCH.replace("Land.YouOwn+!token", "Land.OppOwn+!token"),
        WATCH.replace("Origin$ Any", "Origin$ Library"),
        WATCH.replace("FirstTime$ True", "FirstTime$ True | ValidCause$ Spell"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
