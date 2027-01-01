//! D-1035. CR 603.10a looks back separately at the source and each other death.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Last Scout";
const WATCH:&str="Name:Test Last Scout
ManaCost:2
Types:Creature Elf Scout
PT:2/3
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+HasCounters,Creature.Other+YouCtrl+HasCounters | TriggerZones$ Battlefield | Execute$ Share | TriggerDescription$ Text.
SVar:Share:DB$ PutCounter | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Creature | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy
Oracle:Text.";
const FOX: &str = "Name:Test Last Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const CAT: &str =
    "Name:Test Last Cat\nManaCost:2\nTypes:Creature Cat\nPT:1/1\nK:Indestructible\nOracle:Text.";
const CUT: &str = "Name:Test Last Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ALL: &str = "Name:Test Last Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, FOX, CAT, CUT, ALL], &[]),
        1035,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &["Test Last Cut", "Test Last Storm"]);
    sc
}
#[test]
fn simultaneous_deaths_supply_distinct_counters_and_ignore_unmarked_or_opposing_creatures() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let other = sc.card(A, Battlefield, "Test Last Fox");
    let foe = sc.card(B, Battlefield, "Test Last Fox");
    sc.card(A, Battlefield, "Test Last Fox");
    let to = sc.card(B, Battlefield, "Test Last Cat");
    sc.counters(source, C::PlusOne, 2);
    sc.counters(source, C::CHARGE, 1);
    sc.counters(other, C::of_keyword(Keyword::Flying).unwrap(), 1);
    sc.counters(foe, C::CHARGE, 4);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("counter on it")
            && text.contains("another creature you control")
            && text.contains("up to one target creature"),
        "{text}"
    );
    s.cast("Test Last Storm").pay().pass_all();
    if s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order(vec![0, 1, 2]));
    }
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![0, 1]))
        .target_object(to)
        .target_object(to);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert!(chars(&g.st, to).has(Keyword::Flying));
        assert_eq!(g.st.object(to).counters_of(C::PlusOne), 2);
        assert_eq!(g.st.object(to).counters_of(C::CHARGE), 1);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_automatic_self_trigger_without_counters_and_no_automatic_recipient() {
    for marked in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let other = sc.card(A, Battlefield, "Test Last Fox");
        if marked {
            sc.counters(source, C::CHARGE, 3);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Last Cut")
            .target_object(source)
            .pay()
            .pass_all();
        if marked {
            s.respond(Response::Pick(vec![])).pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(other).counters_of(C::CHARGE), 0);
    }
}
#[test]
fn reject_inconsistent_branches_and_non_death_events() {
    for bad in [
        WATCH.replace("YouCtrl+HasCounters", "YouCtrl"),
        WATCH.replace("Creature.Other+YouCtrl", "Creature.YouCtrl"),
        WATCH.replace("Destination$ Graveyard", "Destination$ Hand"),
        WATCH.replace("Card.Self+HasCounters", "Card.Self+!HasCounters"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
