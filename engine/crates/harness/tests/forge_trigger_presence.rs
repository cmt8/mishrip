//! D-2102. A source filter and a separate battlefield count at trigger time.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHOIR: &str = "Name:Test Undersea Choir\nManaCost:2\nTypes:Enchantment Shrine\n\
 S:Mode$ Panharmonicon | ValidCard$ Shrine.Other+YouCtrl | IsPresent$ Shrine.YouCtrl | PresentCompare$ GE3 | Description$ Text.\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Find | TriggerDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Battlefield | ChangeType$ Shrine.YouOwn | Optional$ True\n\
 Oracle:At the beginning of your upkeep, you may search your library and/or graveyard for a Shrine card and put it onto the battlefield. If you search your library this way, shuffle.";
const CHIME: &str = "Name:Test Undersea Chime\nManaCost:0\nTypes:Enchantment Shrine\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Ring | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const VOICE: &str = "Name:Test Undersea Voice\nManaCost:1\nTypes:Enchantment Shrine\nOracle:";
const STORM: &str = "Name:Test High Waves\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Low Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CHOIR, CHIME, VOICE, STORM, LIFT], &[]),
        2102,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Undersea Choir");
    sc.card(B, Battlefield, "Test Undersea Voice");
    sc
}
fn order(s: &mut Script, n: usize) {
    if n > 1 {
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order((0..n).collect()));
    }
    assert_eq!(s.st.stack.len(), n);
}
#[test]
fn entering_permanent_and_grantor_count_once_and_losing_the_threshold_is_not_retroactive() {
    for (extra, times) in [(0, 1), (1, 2), (2, 2)] {
        let mut sc = board();
        for _ in 0..extra {
            sc.card(A, Battlefield, "Test Undersea Voice");
        }
        sc.cards(A, Hand, &["Test Undersea Chime", "Test Low Tide"]);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Undersea Choir").unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("another Shrine you control") && words.contains("three or more Shrines"),
            "{words}"
        );
        s.cast("Test Undersea Chime").pass_all();
        order(&mut s, times);
        s.cast("Test Low Tide").target_object(id).pass_all();
        for _ in 0..times {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 40 + times as i32 * 2);
    }
}
#[test]
fn a_joint_departure_uses_the_whole_battlefield_before_the_event() {
    for (player, expected) in [(A, 2), (B, 1)] {
        let mut sc = board();
        sc.card(A, Battlefield, "Test Undersea Voice");
        sc.card(A, Battlefield, "Test Undersea Voice");
        sc.card(player, Battlefield, "Test Undersea Chime");
        sc.card(A, Hand, "Test High Waves");
        let mut s = Script::new(sc.build());
        s.cast("Test High Waves").pass_all().keep_graveyard_order();
        order(&mut s, expected);
        for _ in 0..expected {
            s.pass_all();
        }
        assert_eq!(s.st.player(player).life, 40 + expected as i32 * 2);
    }
}
#[test]
fn grantor_cannot_double_its_own_upkeep_and_the_new_trigger_uses_the_new_count() {
    let mut sc = board();
    sc.turn(B, Step::End);
    for _ in 0..2 {
        sc.card(A, Battlefield, "Test Undersea Voice");
    }
    sc.card(A, Graveyard, "Test Undersea Chime");
    let mut s = Script::new(sc.build());
    s.pass_all();
    order(&mut s, 1);
    let mut decline = Script::new(load_json(&save_json(&s.st)).unwrap());
    decline
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(decline.kind(), ChoiceKind::Priority);
    assert!(decline.find(A, Graveyard, "Test Undersea Chime").is_some());
    s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::SearchZones);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![1]));
        order(g, 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn unsupported_comparisons_zones_and_conditions_fail_closed() {
    for bad in [
        CHOIR.replace("GE3", "LE3"),
        CHOIR.replace("GE3", "GE3 | PresentZone$ Graveyard"),
        CHOIR.replace("Shrine.YouCtrl", "Shrine.OppCtrl"),
        CHOIR.replace("GE3", "GE3 | ValidMode$ Attacks | ValidCause$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
