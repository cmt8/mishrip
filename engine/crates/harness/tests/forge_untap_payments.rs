//! D-534. See docs/rules-notes/d534-untap-payments.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::TapCause,
    mana::ManaType::Green, player_view, testing::Scenario, turn::Step, zones::Zone::Battlefield,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Spare Harness\nManaCost:2\nTypes:Artifact Equipment\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | AddAbility$ Power | Description$ Text.\n\
SVar:Power:AB$ GainLife | Cost$ G Q | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LEAF: &str = "Name:Test Leaf Caller\nManaCost:1\nTypes:Creature Elf\nPT:1/2\n\
A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Crumbled Idol\nManaCost:1\nTypes:Creature Golem\nPT:1/2\n\
A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const JUICE: &str = "Name:Test Glass Juice\nManaCost:1\nTypes:Artifact\n\
A:AB$ GainLife | Cost$ G T untapYType<2/Creature.YouCtrl/creatures> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const COIL: &str = "Name:Test Uncoil\nManaCost:1\nTypes:Creature Cat\nPT:2/2\n\
A:AB$ GainLife | Cost$ T untapYType<1/Creature.YouCtrl/creature> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GRANT, LEAF, DUST, JUICE, COIL], &[]),
        534,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
#[test]
fn cr_302_6_the_granted_symbol_requires_continuous_control() {
    for sick in [false, true] {
        let mut sc = setup();
        let producer = sc.card(A, Battlefield, "Test Leaf Caller");
        let grant = sc.card(A, Battlefield, "Test Spare Harness");
        sc.attach(grant, producer);
        sc.card(A, Battlefield, "Forest");
        sc.tapped(producer);
        sc.counters(producer, card_model::CounterKind::STUN, 1);
        if sick {
            sc.sick(producer);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, producer), !sick);
        if !sick {
            s.activate("Test Leaf Caller").pay().pass_all();
            assert_eq!(s.st.player(A).life, 23);
            assert!(s.st.object(producer).tapped);
            assert_eq!(
                s.st.object(producer)
                    .counters_of(card_model::CounterKind::STUN),
                0
            );
        }
    }
}
#[test]
fn cr_601_2g_tap_for_mana_then_pay_the_written_untap_cost() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Glass Juice");
    let first = sc.card(A, Battlefield, "Test Leaf Caller");
    let second = sc.card(A, Battlefield, "Test Leaf Caller");
    sc.tapped(second);
    sc.sick(second);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Glass Juice").tap("Forest", Green);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.tap("Test Leaf Caller", Green);
    assert_eq!(s.kind(), ChoiceKind::Untap);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(engine_core::Response::Pick(vec![0, 1]))
            .pass_all();
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::Untapped {
                    cause: TapCause::Cost,
                    ..
                }
            )),
            2
        );
        assert!(!g.st.object(first).tapped && !g.st.object(second).tapped);
        assert_eq!(g.st.player(A).life, 24);
        assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_118_3_neither_double_count_nor_untap_a_sacrificed_creature() {
    for add in [false, true] {
        let mut sc = setup();
        let source = sc.card(A, Battlefield, "Test Glass Juice");
        sc.card(A, Battlefield, "Test Leaf Caller");
        if add {
            sc.card(A, Battlefield, "Test Crumbled Idol");
        }
        let s = Script::new(sc.build());
        assert!(!offered(&s, source));
    }
}
#[test]
fn cr_601_2h_pay_the_tap_symbol_before_the_written_untap() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, "Test Uncoil");
    let mut s = Script::new(sc.build());
    s.activate("Test Uncoil")
        .pick(
            "itself",
            |_, o| matches!(o,OptionDesc::Card{card}if *card==source),
        )
        .pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert!(!s.st.object(source).tapped);
}
#[test]
fn reject_variable_or_incompatible_costs() {
    for bad in [
        JUICE.replace("Creature.YouCtrl", "Creature"),
        JUICE.replace("2/Creature", "0/Creature"),
        JUICE.replace("2/Creature", "X/Creature"),
        GRANT.replace("G Q", "G T Q"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
