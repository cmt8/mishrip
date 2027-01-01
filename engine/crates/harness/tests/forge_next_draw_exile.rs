//! D-1605. See docs/rules-notes/d1605-next-draw-exile.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CLOCK:&str="Name:Test Copper Clock
ManaCost:2
Types:Artifact
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | Execute$ Tomorrow | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Tomorrow:DB$ Effect | RememberObjects$ TriggeredPlayer | ReplacementEffects$ Swap | StaticAbilities$ Free | ExileOnMoved$ Exile
SVar:Swap:Event$ Draw | ValidPlayer$ Player.IsRemembered | ReplaceWith$ Shelf | IsPresent$ Card.IsRemembered | PresentZone$ Exile | PresentCompare$ EQ0 | Description$ Text.
SVar:Shelf:DB$ Dig | ConditionDefined$ Remembered | Defined$ ReplacedPlayer | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True
SVar:Free:Mode$ Continuous | MayPlay$ True | MayPlayPlayer$ CardOwner | Affected$ Card.IsRemembered | AffectedZone$ Exile
Oracle:At the beginning of each opponent's upkeep, the next time they would draw a card this turn, instead they exile the top card of their library. They may play it this turn.";
const TWO: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Leaf\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WINTER: &str = "Name:Test Winter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const THEFT: &str = "Name:Test Theft\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
SVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
fn setup(deck: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CLOCK, TWO, ONE, WINTER, THEFT], &[]),
        1605,
    );
    sc.turn(A, Step::End);
    sc.card(A, Battlefield, "Test Copper Clock");
    sc.library(A, "Mountain", 8);
    sc.cards(B, Library, deck);
    sc.cards(B, Hand, &["Test Pair", "Test Winter"]);
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), B);
    s
}
#[test]
fn replacing_a_single_draw_during_upkeep_before_the_draw_step() {
    let mut s = start(setup(&["Island", "Swamp", "Forest", "Test Leaf"]));
    s.cast("Test Winter")
        .target("Test Copper Clock")
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Copper Clock").is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.cast("Test Pair").pay().pass_all();
        assert!(g.find(B, Exile, "Test Leaf").is_some());
        assert!(g.find(B, Hand, "Forest").is_some());
        assert_eq!(g.st.player(B).drawn_this_turn, 1);
        assert!(g.can_cast("Test Leaf"));
        g.cast("Test Leaf").pay().pass_all();
        assert!(g.find(B, Hand, "Swamp").is_some());
        assert!(g.find(B, Graveyard, "Test Leaf").is_some());
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::Draw);
        assert!(g.find(B, Hand, "Island").is_some());
        assert_eq!(g.st.player(B).drawn_this_turn, 3);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_land_obeys_timing_and_uses_the_normal_land_play() {
    let mut sc = setup(&["Island", "Plains"]);
    sc.card(B, Hand, "Swamp");
    sc.card(B, Exile, "Mountain");
    let mut s = start(sc);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    let card = s.find(B, Exile, "Plains").unwrap();
    assert!(!s.options().contains(&OptionDesc::PlayLand { card }));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::PlayLand { .. }))
            .count(),
        2
    );
    s.pick("play from exile", |_, o| {
        *o == OptionDesc::PlayLand { card }
    });
    assert!(s.find(B, Battlefield, "Plains").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}
#[test]
fn permission_expires_at_cleanup() {
    let mut s = start(setup(&["Island", "Test Leaf"]));
    s.pass_all();
    assert!(s.can_cast("Test Leaf"));
    for _ in 0..16 {
        if s.st.turn.active == A {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, A);
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast("Test Leaf"));
    s.pass();
    assert_eq!(s.who(), B);
    assert!(s.find(B, Exile, "Test Leaf").is_some());
    assert!(!s.can_cast("Test Leaf"));
}
#[test]
fn empty_library_replaces_the_first_draw_but_the_next_draw_fails() {
    let mut s = start(setup(&[]));
    s.pass_all();
    assert!(!s.st.is_over());
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    s.cast("Test Pair").pay().pass_all();
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
}
#[test]
fn a_competing_replacement_can_leave_the_next_draw_effect_unspent() {
    let mut sc = setup(&["Island", "Forest"]);
    let theft = sc.card(A, Battlefield, "Test Theft");
    let mut s = start(sc);
    s.cast("Test Pair").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), B);
    s.pick(
        "other player draws",
        |_, o| matches!(o,OptionDesc::Replacement{source,..}if *source==theft),
    );
    assert!(s.find(A, Hand, "Mountain").is_some());
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("exile instead", |_, o| {
        matches!(o, OptionDesc::Lasting { .. })
    });
    assert!(s.find(B, Exile, "Forest").is_some());
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    s.pass_all();
    assert!(s.find(B, Hand, "Island").is_some());
}
#[test]
fn reject_different_players_durations_actions_or_permissions() {
    for bad in [
        CLOCK.replace("ValidPlayer$ Opponent", "ValidPlayer$ You"),
        CLOCK.replace(
            "ExileOnMoved$ Exile",
            "ExileOnMoved$ Exile | Duration$ Permanent",
        ),
        CLOCK.replace("ValidPlayer$ Player.IsRemembered", "ValidPlayer$ You"),
        CLOCK.replace("DigNum$ 1", "DigNum$ 2"),
        CLOCK.replace("MayPlayPlayer$ CardOwner", "MayPlayPlayer$ You"),
        CLOCK.replace("the next time", "each time"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
