//! D-1472. CR 606.4–6. Combine loyalty costs before payment.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario, turn::Step, zones::Zone::Battlefield,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DAIS: &str = "Name:Test Brass Dais\nManaCost:2\nTypes:Artifact\nS:Mode$ RaiseCost | ValidCard$ Planeswalker.YouCtrl | ValidSpell$ Activated.Loyalty | Cost$ AddCounter<1/LOYALTY> | Description$ Text.\nOracle:Text.";
const NAME: &str = "Test Canal Sage";
const LOCK: &str = "Name:Test Rust Cloud\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Planeswalker | Description$ Text.\nOracle:Text.";
fn scene(price: &str, bonus: usize, loyalty: u32, lock: bool) -> (Script, ObjectId) {
    let n = if price.contains("<X/") { "X" } else { "1" };
    let body = format!(
        "Name:{NAME}\nManaCost:2\nTypes:Planeswalker Jace\nLoyalty:3\nA:AB$ GainLife | Cost$ {price} | Planeswalker$ True | LifeAmount$ {n} | SpellDescription$ Text.\n{}Oracle:Text.",
        if n == "X" { "SVar:X:Count$xPaid\n" } else { "" }
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&body, DAIS, LOCK], &[]),
        1472,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let walker = sc.card(A, Battlefield, NAME);
    sc.counters(walker, CounterKind::LOYALTY, loyalty);
    if lock {
        sc.card(B, Battlefield, "Test Rust Cloud");
    }
    for _ in 0..bonus {
        sc.card(A, Battlefield, "Test Brass Dais");
    }
    let other = sc.card(B, Battlefield, "Test Brass Dais");
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(other)).join(" ");
    assert!(
        text.contains("loyalty") && text.contains("additional [+1]"),
        "{text}"
    );
    (s, walker)
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn changes(s: &Script, id: ObjectId) -> Vec<i32> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::CountersPut {
                object,
                kind: CounterKind::LOYALTY,
                n,
            } if *object == id => Some(*n as i32),
            Event::CountersRemoved {
                object,
                kind: CounterKind::LOYALTY,
                n,
            } if *object == id => Some(-(*n as i32)),
            _ => None,
        })
        .collect()
}
#[test]
fn a_single_net_payment_can_cross_zero_but_never_grants_an_activation() {
    for (price, bonus, expected) in [
        ("AddCounter<1/LOYALTY>", 1, 2),
        ("AddCounter<0/LOYALTY>", 1, 1),
        ("SubCounter<2/LOYALTY>", 1, -1),
        ("SubCounter<2/LOYALTY>", 2, 0),
        ("SubCounter<1/LOYALTY>", 2, 1),
        ("SubCounter<1/LOYALTY>", 0, -1),
    ] {
        let (mut s, id) = scene(price, bonus, 3, false);
        s.activate(NAME);
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::LOYALTY) as i32,
            3 + expected
        );
        assert_eq!(
            changes(&s, id),
            if expected == 0 {
                vec![]
            } else {
                vec![expected]
            }
        );
        s.pass_all();
        assert!(!can(&s, id));
    }
}
#[test]
fn only_check_the_resulting_cost_against_available_counters_and_prohibitions() {
    for (price, bonus, n, lock, expected) in [
        ("SubCounter<4/LOYALTY>", 0, 3, false, false),
        ("SubCounter<4/LOYALTY>", 1, 3, false, true),
        ("SubCounter<4/LOYALTY>", 1, 2, false, false),
        ("SubCounter<1/LOYALTY>", 1, 3, true, true),
        ("SubCounter<1/LOYALTY>", 2, 3, true, false),
        ("AddCounter<0/LOYALTY>", 1, 3, true, false),
        ("SubCounter<2/LOYALTY>", 1, 3, true, true),
    ] {
        let (s, id) = scene(price, bonus, n, lock);
        assert_eq!(can(&s, id), expected, "{price} bonus {bonus} lock {lock}");
    }
}
#[test]
fn variable_loyalty_keeps_the_chosen_x_even_after_the_last_counter_leaves() {
    for lock in [false, true] {
        let min = if lock { 2 } else { 0 };
        for x in min..=5 {
            let (mut s, id) = scene("SubCounter<X/LOYALTY>", 2, 3, lock);
            assert!(can(&s, id), "lock {lock} X {x}");
            s.activate(NAME);
            assert_eq!(s.kind(), ChoiceKind::ChooseX);
            assert_eq!(s.decision().prim, Primitive::PickNumber { min, max: 5 });
            let hash = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Number(6)).is_err());
            assert_eq!(s.st.state_hash(), hash);
            let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut again] {
                g.x(x);
                assert_eq!(g.st.stack[0].x, x);
                assert_eq!(
                    changes(g, id),
                    if x == 2 { vec![] } else { vec![2 - x as i32] }
                );
                if x == 5 {
                    assert!(!g.st.zones.battlefield.contains(&id));
                }
                g.pass_all();
                assert_eq!(g.st.player(A).life, 40 + x as i32);
            }
            assert_eq!(s.st.state_hash(), again.st.state_hash());
        }
    }
}
#[test]
fn other_payments_or_sources_do_not_receive_this_change() {
    for bad in [
        DAIS.replace("Planeswalker.YouCtrl", "Planeswalker.OppCtrl"),
        DAIS.replace("AddCounter<1/", "AddCounter<2/"),
        DAIS.replace("Activated.Loyalty", "Activated"),
        DAIS.replace("LOYALTY", "P1P1"),
        DAIS.replace("Description$", "Condition$ PlayerTurn | Description$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
