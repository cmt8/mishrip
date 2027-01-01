//! D-2009. A printed counter-removal trigger is independent of suspend.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Alpine Deer";
const DEER: &str = "Name:Test Alpine Deer\nManaCost:4\nTypes:Creature Elk\nPT:3/2\nK:Suspend:2:0\n\
 T:Mode$ CounterRemoved | ValidCard$ Card.Self | TriggerZones$ Exile | CounterType$ TIME | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ Token | TokenScript$ test_fawn | TokenOwner$ You\nOracle:Text.";
const FAWN: &str =
    "Name:Test Alpine Fawn\nManaCost:no cost\nColors:green\nTypes:Creature Elk\nPT:1/1\nOracle:";
const SHIFT: &str = "Name:Test Shift\nManaCost:0\nTypes:Instant\n\
 A:SP$ AddOrRemoveCounter | ValidTgts$ Permanent.inZoneBattlefield,Card.suspended | TgtZone$ Battlefield,Exile | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(deer: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[deer, SHIFT], &[("test_fawn", FAWN)]),
        2009,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(A, Hand, &["Test Shift", "Test Shift"]);
    sc
}
fn remove(s: &mut Script, id: ObjectId) {
    s.cast("Test Shift")
        .target_object(id)
        .pass_all()
        .pick("remove", |_, o| {
            *o == OptionDesc::AdjustCounter {
                object: id,
                kind: K::TIME,
                add: false,
            }
        });
}
#[test]
fn cr_113_7a_and_702_62a_the_owner_orders_the_two_abilities_and_keeps_both_results() {
    for reverse in [false, true] {
        let mut sc = scene(DEER);
        let id = sc.card(B, Exile, NAME);
        sc.counters(id, K::TIME, 2);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Whenever a time counter") && text.contains("while it's exiled"),
            "{text}"
        );
        remove(&mut s, id);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, B);
        s.pass_all();
        assert!(s.find(B, Battlefield, "Test Alpine Fawn").is_some());
        remove(&mut s, id);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderTriggers, B));
        assert_eq!(s.options().len(), 2);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.respond(Response::Order(if reverse {
                vec![1, 0]
            } else {
                vec![0, 1]
            }));
            for _ in 0..4 {
                if matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }) {
                    assert_eq!(g.who(), B);
                    g.respond(Response::Pick(vec![0])).pay();
                }
                if g.st.stack.is_empty() {
                    break;
                }
                g.pass_all();
            }
            assert!(g.st.stack.is_empty());
            assert!(g.find(B, Battlefield, NAME).is_some());
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&o| g.name(o) == "Test Alpine Fawn" && g.st.object(o).controller == B)
                    .count(),
                2
            );
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_603_2c_count_actual_removals_in_exile_only_and_distinguish_last() {
    for last in [false, true] {
        let base = DEER.replace("K:Suspend:2:0\n", "");
        let text = if last {
            base.replace("Execute$ Grow", "NewCounterAmount$ 0 | Execute$ Grow")
        } else {
            base
        };
        let mut sc = scene(&text);
        let [id, other] = [Exile, Battlefield].map(|zone| {
            let id = sc.card(B, zone, NAME);
            sc.counters(id, K::TIME, 3);
            sc.counters(id, K::CHARGE, 1);
            id
        });
        let mut s = Script::new(sc.build());
        for (object, kind, n, expected) in [
            (other, K::TIME, 3, 0),
            (id, K::CHARGE, 1, 0),
            (id, K::TIME, 2, if last { 0 } else { 2 }),
            (id, K::TIME, 4, if last { 1 } else { 3 }),
            (id, K::TIME, 1, if last { 1 } else { 3 }),
        ] {
            execute(&mut s.st, GameAction::RemoveCounters { object, kind, n });
            assert_eq!(s.st.pending_triggers.len(), expected);
        }
    }
}
#[test]
fn reject_other_zones_removers_and_unsupported_counts() {
    for bad in [
        DEER.replace("TriggerZones$ Exile", "TriggerZones$ Battlefield"),
        DEER.replace("Card.Self", "Card"),
        DEER.replace("CounterType$ TIME", "CounterType$ CHARGE"),
        DEER.replace("Execute$ Grow", "NewCounterAmount$ 1 | Execute$ Grow"),
        DEER.replace("Execute$ Grow", "ValidPlayer$ You | Execute$ Grow"),
        DEER.replace("Execute$ Grow", "ActivationLimit$ 1 | Execute$ Grow"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
