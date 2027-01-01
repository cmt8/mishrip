//! D-1583. See docs/rules-notes/d1583-goaded-combatant.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEEPER: &str = "Name:Test Flock Keeper\nManaCost:2\nTypes:Creature Elf\nPT:2/4\n\
S:Mode$ Continuous | Affected$ Creature.powerLTP+OppCtrl | Goad$ True | Description$ Text.\n\
SVar:P:Count$CardPower\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.attacking+IsGoaded,Creature.blocking+IsGoaded | Execute$ Gain | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const CROW: &str = "Name:Test Small Crow\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const SWEEP: &str = "Name:Test Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WEAKEN: &str = "Name:Test Wilt\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
const TAUNT: &str = "Name:Test Whistle\nManaCost:0\nTypes:Instant\nA:SP$ Goad | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Away\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[KEEPER, CROW, SWEEP, WEAKEN, TAUNT, EXILE], &[]),
        1583,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, "Test Storm");
    sc
}
fn check(s: &Script, id: ObjectId, by: &[PlayerId]) {
    for p in [A, B] {
        let view = player_view(&s.st, p);
        assert_eq!(
            view.battlefield.iter().find(|o| o.id == id).unwrap().goaded,
            by
        );
    }
}
#[test]
fn the_display_and_attack_requirement_use_both_signed_powers() {
    let mut sc = setup();
    let source = sc.card(B, Battlefield, "Test Flock Keeper");
    let weak = sc.card(A, Battlefield, "Test Small Crow");
    let equal = sc.card(A, Battlefield, "Test Small Crow");
    sc.counters(equal, CounterKind::PlusOne, 1);
    let friendly = sc.card(B, Battlefield, "Test Small Crow");
    for _ in 0..2 {
        sc.card(A, Hand, "Test Wilt");
    }
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("with power less")
            && words.contains("a goaded attacking or blocking creature dies"),
        "{words}"
    );
    check(&s, weak, &[B]);
    check(&s, equal, &[]);
    check(&s, friendly, &[]);
    s.cast("Test Wilt").target_object(source).pass_all();
    check(&s, weak, &[]);
    s.cast("Test Wilt").target_object(weak).pass_all();
    check(&s, weak, &[B]);
    check(&s, equal, &[]);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker: weak,
            defender: B
        }]
    );
}
#[test]
fn deaths_look_back_at_the_rule_even_when_the_source_dies_at_the_same_time() {
    for blocking in [false, true] {
        let mut sc = setup();
        let controller = if blocking { A } else { B };
        let source = sc.card(controller, Battlefield, "Test Flock Keeper");
        sc.tapped(source);
        let attacker = sc.card(A, Battlefield, "Test Small Crow");
        let blocker = sc.card(B, Battlefield, "Test Small Crow");
        if blocking {
            let idle = sc.card(B, Battlefield, "Test Small Crow");
            sc.tapped(idle);
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if blocking {
            s.pass_all().pick("block", |_, o| {
                *o == OptionDesc::Block { attacker, blocker }
            });
        }
        s.cast("Test Storm").pass_all().keep_graveyard_order();
        assert_eq!(s.st.stack.len(), 1);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.player(controller).life, 23);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn check_any_goad_at_death_and_ignore_exile_or_an_expired_comparison() {
    for action in ["other goad", "power change", "exile"] {
        let mut sc = setup();
        let source = sc.card(B, Battlefield, "Test Flock Keeper");
        let attacker = sc.card(A, Battlefield, "Test Small Crow");
        for name in ["Test Wilt", "Test Whistle", "Test Away"] {
            sc.card(A, Hand, name);
        }
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
        if action == "exile" {
            s.cast("Test Away").target_object(attacker).pass_all();
        } else {
            s.cast("Test Wilt").target_object(source).pass_all();
            check(&s, attacker, &[]);
            if action == "other goad" {
                s.cast("Test Whistle").target_object(attacker).pass_all();
                check(&s, attacker, &[A]);
            }
            s.cast("Test Storm").pass_all();
        }
        assert_eq!(
            s.st.stack.len(),
            usize::from(action == "other goad"),
            "{action}"
        );
    }
}
#[test]
fn reject_mismatched_comparisons_and_other_zone_changes() {
    for bad in [
        KEEPER.replace("Count$CardPower", "Count$CardToughness"),
        KEEPER.replace("powerLTP", "powerLEP"),
        KEEPER.replace("Creature.blocking+IsGoaded", "Creature.blocking"),
        KEEPER.replace("Destination$ Graveyard", "Destination$ Exile"),
        KEEPER.replace("Goad$ True", "Goad$ True | AddPower$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
