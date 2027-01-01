//! D-1630. See docs/rules-notes/d1630-discover-excess.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Quarry Trail\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Strike | SpellDescription$ Text.\n\
SVar:Strike:DB$ DealDamage | ValidTgts$ Creature | TargetUnique$ True | NumDmg$ X | DamageSource$ ParentTarget | ExcessSVar$ Excess | SubAbility$ Seek\n\
SVar:Seek:DB$ Discover | Num$ Excess | ConditionCheckSVar$ Excess\n\
SVar:X:ParentTargeted$CardPower\nOracle:Target creature you control deals damage equal to its power to another target creature. If excess damage was dealt this way, discover X, where X is the amount of excess damage dealt.";
const BEAST: &str = "Name:Test Quarry Beast\nManaCost:4\nTypes:Creature Beast\nPT:5/4\nOracle:";
const FOX: &str = "Name:Test Quarry Fox\nManaCost:3\nTypes:Creature Fox\nPT:1/2\nOracle:";
const SMALL: &str = "Name:Test Quarry Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Quarry Drop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, BEAST, FOX, SMALL, KILL], &[]),
        1630,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Library,
        &[
            "Test Quarry Mouse",
            "Test Quarry Fox",
            "Test Quarry Beast",
            "Forest",
        ],
    );
    sc.cards(A, Hand, &["Test Quarry Trail", "Test Quarry Drop"]);
    let dealer = sc.card(A, Battlefield, "Test Quarry Beast");
    (sc, dealer)
}
#[test]
fn distinct_friendly_or_opposing_recipient_then_discover_the_actual_excess() {
    for owner in [A, B] {
        let (mut sc, dealer) = scene();
        let other = sc.card(owner, Battlefield, "Test Quarry Fox");
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Quarry Trail").unwrap())).join(" ");
        assert!(
            text.contains("another target creature") && text.contains("discover X, where X is"),
            "{text}"
        );
        s.cast("Test Quarry Trail").target_object(dealer);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(other)
            }]
        );
        s.target_object(other).pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        let [OptionDesc::Card { card }] = s.options() else {
            panic!()
        };
        assert_eq!(s.name(*card), "Test Quarry Fox");
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![]));
            assert_eq!(
                g.count(|e| matches!(
                    e,
                    Event::Discovered {
                        player: A,
                        amount: 3
                    }
                )),
                1
            );
            assert!(g.find(A, Hand, "Test Quarry Fox").is_some());
            assert!(!g.st.still_there(other));
            assert_eq!(g.st.object(dealer).damage_marked, 0);
        }
        assert_eq!(s.events[mark..], replay.events);
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&replay.st, B));
    }
}
#[test]
fn no_discover_even_for_zero_after_prevention_exact_lethal_or_loss_of_either_target() {
    let (sc, _) = scene();
    assert!(!Script::new(sc.build()).can_cast("Test Quarry Trail"));
    for n in 0..4 {
        let (mut sc, dealer) = scene();
        let other = sc.card(B, Battlefield, "Test Quarry Fox");
        match n {
            0 => sc.counters(other, CounterKind::SHIELD, 1),
            1 => sc.counters(other, CounterKind::PlusOne, 3),
            _ => {}
        }
        let mut s = Script::new(sc.build());
        let library = s.st.zones.libraries[0].clone();
        s.cast("Test Quarry Trail")
            .target_object(dealer)
            .target_object(other)
            .pay();
        if n >= 2 {
            s.cast("Test Quarry Drop")
                .target_object(if n == 2 { dealer } else { other })
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Discovered { .. })), 0);
        assert_eq!(s.st.zones.libraries[0], library);
    }
}
#[test]
fn require_the_exact_damage_binding_and_condition() {
    for bad in [
        SPELL.replace("TargetUnique$ True | ", ""),
        SPELL.replace("TargetUnique$ True", "TargetUnique$ False"),
        SPELL.replace("Num$ Excess", "Num$ X"),
        SPELL.replace("ConditionCheckSVar$ Excess", "ConditionCheckSVar$ X"),
        SPELL.replace("ParentTargeted$CardPower", "ParentTargeted$CardToughness"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
