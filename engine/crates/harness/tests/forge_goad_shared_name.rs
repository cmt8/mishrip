//! D-1799. A goad rule granted to a copy uses the resulting name.
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FACE: &str = "Test Copper Mask";
const BIRD: &str = "Test Copper Bird";
const COPY: &str = "Name:Test Copper Mask\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\nK:Flash\n\
K:ETBReplacement:Copy:Borrow:Optional\n\
SVar:Borrow:DB$ Clone | Choices$ Creature.OppCtrl | AddStaticAbilities$ Taunt | SpellDescription$ Text.\n\
SVar:Taunt:Mode$ Continuous | Affected$ Creature.sameName+Other | Goad$ True | Description$ Text.\nOracle:Flash\\nYou may have Test Copper Mask enter as a copy of a creature an opponent controls except it has another ability.";
const HAWK: &str =
    "Name:Test Copper Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Flash\nOracle:Flash";
const OWL: &str = "Name:Test Tin Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
const BREAK: &str = "Name:Test Shatter Mask\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[COPY, HAWK, OWL, BREAK], &[]),
        1799,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, FACE);
    sc.turn(B, Step::BeginningOfCombat);
    sc
}
fn check(s: &Script, id: ObjectId, expected: &[PlayerId]) {
    for p in [A, B, C] {
        assert_eq!(
            player_view(&s.st, p)
                .battlefield
                .iter()
                .find(|x| x.id == id)
                .unwrap()
                .goaded,
            expected
        );
    }
}
#[test]
fn the_source_is_exempt_all_other_namesakes_are_goaded_and_the_attack_avoids_its_controller() {
    let mut sc = scene();
    let ours = sc.card(A, Battlefield, BIRD);
    let bird = sc.card(B, Battlefield, BIRD);
    let other = sc.card(B, Battlefield, "Test Tin Bird");
    let theirs = sc.card(C, Battlefield, BIRD);
    let mut s = Script::new(sc.build());
    s.pass().pass().cast(FACE).pass_all();
    assert!(!s.options().contains(&OptionDesc::Card { card: ours }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("copy", |_, o| *o == OptionDesc::Card { card: bird });
        let source = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| ![ours, bird, other, theirs].contains(&id))
            .unwrap();
        for obj in [ours, bird, theirs] {
            check(g, obj, &[A]);
        }
        check(g, source, &[]);
        check(g, other, &[]);
        g.pass_all();
        assert!(g.options().contains(&OptionDesc::Attack {
            attacker: bird,
            defender: C
        }));
        assert!(!g.options().contains(&OptionDesc::Attack {
            attacker: bird,
            defender: A
        }));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_new_creature_qualifies_and_removing_the_copy_ends_the_designation() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, BIRD);
    sc.cards(B, Hand, &[BIRD, "Test Shatter Mask"]);
    sc.cards(B, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.pass()
        .pass()
        .cast(FACE)
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: bird });
    let source = player_view(&s.st, A)
        .battlefield
        .iter()
        .find(|o| o.controller == A)
        .unwrap()
        .id;
    s.cast(BIRD).pay().pass_all();
    let later = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != bird && id != source && s.name(id) == BIRD)
        .unwrap();
    check(&s, later, &[A]);
    s.cast("Test Shatter Mask").target_object(source).pass_all();
    check(&s, later, &[]);
    check(&s, bird, &[]);
}
#[test]
fn unknown_name_tests_or_extra_effects_stay_blocked() {
    assert!(
        forge_test_blockers(COPY).is_empty(),
        "{:?}",
        forge_test_blockers(COPY)
    );
    for bad in [
        COPY.replace("sameName+Other", "sameName"),
        COPY.replace("sameName+Other", "otherName+Other"),
        COPY.replace("Goad$ True", "Goad$ True | AddPower$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
