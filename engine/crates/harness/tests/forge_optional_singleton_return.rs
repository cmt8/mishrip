//! D-1019. Two independent choices on a combat trigger.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ROPE:&str="Name:Test Harbor Rope
ManaCost:1
Types:Artifact Equipment
K:Equip:1
T:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Mend | TriggerDescription$ Text.
SVar:Mend:DB$ GainLife | Defined$ You | LifeAmount$ 2 | SubAbility$ Lift
SVar:Lift:DB$ ChangeZone | Optional$ You | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ 1
Oracle:Text.";
const SEAL: &str = "Name:Test Seal\nManaCost:1\nTypes:Creature Seal\nPT:2/1\nOracle:";
const RUST: &str = "Name:Test Salt Rush\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn combat() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ROPE, SEAL, RUST], &[]),
        1019,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let rope = sc.card(A, Battlefield, "Test Harbor Rope");
    let seal = sc.card(A, Battlefield, "Test Seal");
    sc.attach(rope, seal);
    let target = sc.card(A, Graveyard, "Test Seal");
    sc.card(B, Graveyard, "Test Seal");
    sc.card(A, Graveyard, "Forest");
    sc.card(A, Hand, "Test Salt Rush");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(rope)).join(" ").to_lowercase();
    assert!(
        text.contains("you may return up to one target creature card"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(target)
        }]
    );
    (s, target)
}
#[test]
fn choosing_no_target_gains_life_without_a_second_prompt() {
    let (mut s, id) = combat();
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.object(id).zone, Graveyard);
}
#[test]
fn a_chosen_target_can_still_be_left_behind_after_life_gain() {
    for accept in [true, false] {
        let (mut s, id) = combat();
        s.target_object(id).pass_all();
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("return", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(g.find(A, Hand, "Test Seal").is_some(), accept);
            assert_eq!(g.find(A, Graveyard, "Test Seal").is_some(), !accept);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn losing_the_announced_target_stops_even_the_life_gain() {
    let (mut s, id) = combat();
    s.target_object(id)
        .cast("Test Salt Rush")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, "Test Seal").is_some());
}
#[test]
fn multiple_returns_and_other_choosers_stay_blocked() {
    for bad in [
        ROPE.replace("TargetMax$ 1", "TargetMax$ 2"),
        ROPE.replace("Optional$ You", "Optional$ Opponent"),
        ROPE.replace("Destination$ Hand", "Destination$ Battlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
