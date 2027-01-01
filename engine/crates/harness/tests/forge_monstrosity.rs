//! D-995. See docs/rules-notes/d995-monstrosity.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, view::player_view,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OLD: &str = "Name:Test Moss Stag\nManaCost:0\nTypes:Creature Elk\nPT:1/3\n\
 A:AB$ PutCounter | Cost$ 1 | Monstrosity$ 3\nOracle:Text.";
const X: &str = "Name:Test Moss Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/4\n\
 A:AB$ PutCounter | Cost$ X X G | Monstrosity$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const MANY: &str = "Name:Test Moss Hare\nManaCost:0\nTypes:Creature Rabbit\nPT:2/2\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.YouCtrl+Other | CounterType$ P1P1 | CounterNum$ Count$CardPower\n\
 A:AB$ PutCounter | Cost$ G | Monstrosity$ K\nSVar:K:Count$Valid Creature.YouCtrl$CardCounters.ALL\nOracle:Boost another target creature you control.";
const LOCK: &str = "Name:Test Moss Shade\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Moss Crystal\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Each | Description$ Text.\n\
 SVar:Each:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const SHED: &str = "Name:Test Moss Shed\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Moss Mist\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[OLD, X, MANY, LOCK, DOUBLE, SHED, BLINK], &[]),
        995,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.cards(A, Hand, &["Test Moss Shed", "Test Moss Mist"]);
    sc
}
fn check(s: &Script, id: ObjectId, status: Option<u32>, plus: u32) {
    let obj = s.st.object(id);
    assert_eq!(obj.monstrosity, status);
    assert_eq!(obj.counters_of(C::PlusOne), plus);
    assert_eq!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .monstrosity,
        status
    );
}
#[test]
fn only_the_first_resolution_counts_even_if_the_counters_go_away() {
    let mut sc = game();
    let id = sc.card(A, Battlefield, "Test Moss Stag");
    sc.counters(id, C::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("Monstrosity 3"), "{text}");
    s.activate("Test Moss Stag")
        .pay()
        .activate("Test Moss Stag")
        .pay()
        .pass_all();
    check(&s, id, Some(3), 4);
    s.cast("Test Moss Shed")
        .target_object(id)
        .pass_all()
        .pass_all();
    check(&s, id, Some(3), 0);
    s.activate("Test Moss Stag").pay().pass_all();
    check(&s, id, Some(3), 0);
    assert_eq!(s.count(|e| matches!(e, Event::BecameMonstrous { .. })), 1);
}
#[test]
fn the_number_survives_zero_prohibition_and_doubling() {
    for (other, x, total) in [
        (None, 0, 0),
        (Some("Test Moss Shade"), 2, 0),
        (Some("Test Moss Crystal"), 2, 4),
    ] {
        let mut sc = game();
        let id = sc.card(A, Battlefield, "Test Moss Owl");
        if let Some(other) = other {
            sc.card(A, Battlefield, other);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Moss Owl").x(x).pay().pass_all();
        check(&s, id, Some(x), total);
        assert_eq!(
            s.count(
                |e| matches!(e,Event::BecameMonstrous{object,amount} if *object==id && *amount==x)
            ),
            1
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.activate("Test Moss Owl").x(0).pay().pass_all();
            check(g, id, Some(x), total);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn zone_changes_reset_the_designation_and_an_old_activation_cannot_follow() {
    let mut sc = game();
    let id = sc.card(A, Battlefield, "Test Moss Stag");
    let mut s = Script::new(sc.build());
    s.activate("Test Moss Stag")
        .pay()
        .pass_all()
        .activate("Test Moss Stag")
        .pay();
    s.cast("Test Moss Mist")
        .target_object(id)
        .pass_all()
        .pass_all();
    let new = s.find(A, Battlefield, "Test Moss Stag").unwrap();
    assert_ne!(new, id);
    check(&s, new, None, 0);
    s.activate("Test Moss Stag").pay().pass_all();
    check(&s, new, Some(3), 3);
}
#[test]
fn count_all_kinds_on_your_creatures_at_resolution_then_read_new_power() {
    let mut sc = game();
    let id = sc.card(A, Battlefield, "Test Moss Hare");
    let ally = sc.card(A, Battlefield, "Test Moss Stag");
    let foe = sc.card(B, Battlefield, "Test Moss Stag");
    sc.counters(id, C::PlusOne, 1);
    sc.counters(ally, C::CHARGE, 2);
    sc.counters(ally, C::PlusOne, 4);
    sc.counters(foe, C::PlusOne, 6);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("number of counters on creatures you control"),
        "{text}"
    );
    s.activate("Test Moss Hare")
        .pay()
        .cast("Test Moss Shed")
        .target_object(ally)
        .pass_all()
        .pass_all();
    check(&s, id, Some(3), 4);
    s.pass_all().target_object(ally).pass_all();
    check(&s, ally, None, 6);
}
#[test]
fn ambiguous_counter_instructions_stay_blocked() {
    for extra in [
        "Adapt$ 2",
        "CounterType$ CHARGE",
        "Defined$ Opponent",
        "CounterNum$ 7",
    ] {
        let text = OLD.replace("Monstrosity$ 3", &format!("Monstrosity$ 3 | {extra}"));
        assert!(!forge_test_blockers(&text).is_empty(), "{extra}");
    }
}
