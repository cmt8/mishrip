//! D-2287. See docs/rules-notes/d2287-variable-bushido.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUARD: &str = "Name:Test Birch Guard\nManaCost:3\nTypes:Creature Samurai\nPT:1/2\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Bushido:X | Description$ Text.\n\
SVar:X:Count$Valid Creature.attacking\n\
S:Mode$ MustAttack | ValidCreature$ Creature.OppCtrl | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Birch Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const CUT: &str = "Name:Test Birch Cut\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUARD, FOX, CUT], &[]),
        2287,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn attack(s: &mut Script, attackers: &[ObjectId], forced: bool) {
    s.pass_all();
    for &attacker in attackers {
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: usize::from(forced),
                max: 1
            }
        );
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
}
fn block(s: &mut Script, blocker: ObjectId, attacker: ObjectId) {
    s.pick("block", |_, o| {
        *o == OptionDesc::Block { attacker, blocker }
    });
}
fn pt(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

#[test]
fn blocking_counts_at_resolution_then_keeps_the_increase() {
    let mut sc = scene();
    let attackers = sc.cards(A, Battlefield, &["Test Birch Fox"; 3]);
    let guard = sc.card(B, Battlefield, "Test Birch Guard");
    sc.cards(A, Hand, &["Test Birch Cut"; 2]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guard)).join(" ");
    assert!(
        text.contains("attacking creature") && text.contains("becomes blocked"),
        "{text}"
    );
    attack(&mut s, &attackers, true);
    block(&mut s, guard, attackers[0]);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(pt(&s, guard), (1, 2));
    s.cast("Test Birch Cut")
        .target_object(attackers[1])
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(pt(g, guard), (3, 4));
        g.cast("Test Birch Cut")
            .target_object(attackers[2])
            .pass_all();
        assert_eq!(pt(g, guard), (3, 4));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn two_blockers_trigger_bushido_once_and_the_source_counts_itself() {
    let mut sc = scene();
    let attackers = sc.cards(A, Battlefield, &["Test Birch Guard", "Test Birch Fox"]);
    let blockers = sc.cards(B, Battlefield, &["Test Birch Fox"; 2]);
    let mut s = Script::new(sc.build());
    attack(&mut s, &attackers, false);
    for id in blockers {
        block(&mut s, id, attackers[0]);
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(pt(&s, attackers[0]), (3, 4));
    assert_eq!(pt(&s, attackers[1]), (1, 2));
}

#[test]
fn unsupported_variables_do_not_turn_into_an_attacker_count() {
    for bad in [
        GUARD.replace("Creature.attacking", "Creature.blocking"),
        GUARD.replace("Creature.attacking", "Creature.attacking+YouCtrl"),
        GUARD.replace("Bushido:X", "Bushido:Y"),
        GUARD.replace("AffectedDefined$ Self", "Affected$ Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
