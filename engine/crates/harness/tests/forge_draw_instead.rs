//! D-650. See docs/rules-notes/d650-draw-instead.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DRAW: &str = "Name:Test Turning Leaves\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SEASONS: &str = "Name:Test Many Seasons\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Draw | ValidPlayer$ You | ActiveZones$ Battlefield | Optional$ True | ReplaceWith$ NameKind | Description$ Text.\n\
SVar:NameKind:DB$ GenericChoice | Defined$ You | Choices$ Soil,Fruit\n\
SVar:Soil:DB$ DigUntil | Valid$ Card.Land | FoundDestination$ Hand | RevealedDestination$ Library | RevealedLibraryPosition$ -1\n\
SVar:Fruit:DB$ DigUntil | Valid$ Card.nonLand | FoundDestination$ Hand | RevealedDestination$ Library | RevealedLibraryPosition$ -1\nOracle:If you would draw a card, you may instead choose land or nonland and reveal cards from the top of your library until a match.";
const SIEVE: &str = "Name:Test Copper Sieve\nManaCost:0\nTypes:Artifact\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Sort | Description$ Text.\n\
SVar:Sort:DB$ Dig | DigNum$ 3 | ChangeNum$ 1 | ChangeValid$ Card | DestinationZone2$ Graveyard | NoReveal$ True\nOracle:Text.";
const LEAVES: &str = "Test Turning Leaves";
const SOIL: &str = "Test Many Seasons";
const SCREEN: &str = "Test Copper Sieve";
fn play(n: u32, permanents: &[&str], deck: &[&str]) -> Script {
    let draw = DRAW.replace("NumCards$ 1", &format!("NumCards$ {n}"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&draw, SEASONS, SIEVE], &[]),
        650,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, deck);
    sc.library(B, "Forest", 10);
    sc.cards(A, Battlefield, permanents);
    sc.card(A, Hand, LEAVES);
    let mut s = Script::new(sc.build());
    s.cast(LEAVES).pass_all();
    s
}
fn replace(s: &mut Script, index: u8) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("replace draw", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    s.pick(
        "land or nonland",
        |_, o| matches!(o,OptionDesc::Instruction{index:i,..} if *i==index),
    );
}
#[test]
fn finish_one_reveal_before_asking_to_replace_the_next_draw() {
    let mut s = play(2, &[SOIL], &["Island", "Forest", SCREEN, LEAVES]);
    replace(&mut s, 0);
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    assert_eq!(s.options().len(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==3)),
        1
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.kind(), ChoiceKind::MayAbility);
        assert!(g.find(A, Hand, "Forest").is_some());
        assert_eq!(g.st.player(A).drawn_this_turn, 0);
        g.pick("ordinary draw", |_, o| *o == OptionDesc::Decline);
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        assert!(g.find(A, Hand, "Island").is_some());
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_nonland_match_or_no_match_at_all() {
    let mut s = play(1, &[SOIL], &[SCREEN, "Forest"]);
    replace(&mut s, 1);
    assert!(s.find(A, Hand, SCREEN).is_some());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    let mut s = play(1, &[SOIL], &["Swamp", "Island"]);
    replace(&mut s, 1);
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    s.respond(Response::Order(vec![0, 1]));
    assert!(s.st.zones.hands[0].is_empty());
    assert_eq!(s.st.zones.libraries[0].len(), 2);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
#[test]
fn the_private_choice_moves_one_to_hand_and_the_rest_to_graveyard() {
    let mut s = play(1, &[SCREEN], &["Mountain", "Island", "Plains", "Forest"]);
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.who(), A);
    let other = player_view(&s.st, B);
    assert!(other.decision.is_none() && other.revealed.is_empty());
    assert_eq!(
        s.count(|e| matches!(e,Event::LookedAt{player:A,cards} if cards.len()==3)),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick(
            "plains",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Plains"),
        );
        if matches!(g.decision().prim, Primitive::Order) {
            g.respond(Response::Order(vec![1, 0]));
        }
        assert!(g.find(A, Hand, "Plains").is_some());
        assert!(g.find(A, Graveyard, "Forest").is_some());
        assert!(g.find(A, Graveyard, "Island").is_some());
        assert!(g.find(A, Library, "Mountain").is_some());
        assert_eq!(g.st.player(A).drawn_this_turn, 0);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn choosing_then_declining_does_not_skip_a_mandatory_replacement() {
    let mut s = play(1, &[SOIL, SCREEN], &["Plains", "Forest"]);
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let id = s.find(A, Battlefield, SOIL).unwrap();
    s.pick(
        "first effect",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
    );
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    s.pick(
        "forest",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
    );
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert!(s.find(A, Graveyard, "Plains").is_some());
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==id)),
        0
    );
}
#[test]
fn replacing_an_empty_draw_does_not_lose_the_game() {
    let mut s = play(1, &[SOIL], &[]);
    replace(&mut s, 0);
    assert!(s.st.result.is_none() && s.st.stack.is_empty());
    let s = play(1, &[SCREEN], &[]);
    assert!(s.st.result.is_none() && s.st.stack.is_empty());
}
#[test]
fn unsupported_changes_must_block() {
    for bad in [
        SEASONS.replace("Optional$ True | ", ""),
        SEASONS.replace("Card.nonLand", "Card.Creature"),
        SEASONS.replace("RevealedLibraryPosition$ -1", "RevealedLibraryPosition$ 0"),
        SIEVE.replace("DigNum$ 3", "DigNum$ 4"),
        SIEVE.replace("NoReveal$ True", "NoReveal$ False"),
        SIEVE.replace("Graveyard", "Exile"),
        SIEVE.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-652. An empty draw can instead require a creature return.
const GATE: &str = "Name:Test Silent Gate\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | IsPresent$ Card.YouOwn | PresentZone$ Library | PresentCompare$ EQ0 | ReplaceWith$ Raise | Description$ Text.\n\
SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | ChangeNum$ 1 | Mandatory$ True | Hidden$ True | RememberChanged$ True | SubAbility$ Fail\n\
SVar:Fail:DB$ LosesGame | Defined$ You | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:If you would draw a card while your library has no cards in it, instead return a creature card from your graveyard to the battlefield. If you can't, you lose the game.";
const BIRD: &str = "Name:Test Gate Wren\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const FISH: &str = "Name:Test Gate Fish\nManaCost:0\nTypes:Creature Fish\nPT:2/3\nOracle:";
const CAGE: &str = "Name:Test Locked Wall\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\nOracle:Creature cards in graveyards and libraries can't enter the battlefield.";
const GUARD: &str = "Name:Test Last Light\nManaCost:0\nTypes:Artifact\nR:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\nOracle:Text.";

fn gate(n: u32, library: usize, dead: &[&str], ward: Option<&str>) -> Script {
    let draw = DRAW.replace("NumCards$ 1", &format!("NumCards$ {n}"));
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&draw, GATE, BIRD, FISH, GUARD, CAGE], &[]),
        652,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Silent Gate");
    if let Some(name) = ward {
        sc.card(A, Battlefield, name);
    }
    sc.library(B, "Forest", 10);
    sc.library(A, "Forest", library);
    sc.cards(A, Graveyard, dead);
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Test Gate Fish");
    sc.card(A, Hand, LEAVES);
    let mut s = Script::new(sc.build());
    s.cast(LEAVES).pass_all();
    s
}
#[test]
fn check_the_library_before_each_draw_and_finish_each_return_first() {
    let mut s = gate(3, 1, &["Test Gate Wren", "Test Gate Fish"], None);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "first",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Gate Wren"),
        );
        assert!(g.find(A, Battlefield, "Test Gate Wren").is_some());
        assert!(g.find(A, Battlefield, "Test Gate Fish").is_some());
        assert!(g.find(B, Graveyard, "Test Gate Fish").is_some());
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        assert!(g.st.result.is_none() && g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_creature_means_direct_loss_unless_prohibited() {
    let s = gate(1, 0, &[], None);
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
    let s = gate(2, 0, &["Test Gate Wren"], None);
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
    // D-653. The creatures are present, but neither can legally enter.
    let s = gate(
        1,
        0,
        &["Test Gate Wren", "Test Gate Fish"],
        Some("Test Locked Wall"),
    );
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
    let s = gate(1, 0, &[], Some("Test Last Light"));
    assert!(s.st.result.is_none() && s.st.stack.is_empty());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
#[test]
fn refuse_a_different_return_or_loss_condition() {
    for bad in [
        GATE.replace("Mandatory$ True", "Mandatory$ False"),
        GATE.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        GATE.replace("Creature.YouOwn", "Artifact.YouOwn"),
        GATE.replace("ConditionCompare$ EQ0", "ConditionCompare$ GE1"),
        GATE.replace("Defined$ You", "Defined$ Opponent"),
        GATE.replace("PresentCompare$ EQ0", "PresentCompare$ LE1"),
        GATE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
