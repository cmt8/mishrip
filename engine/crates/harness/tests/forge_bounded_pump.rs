//! D-1557. A large target cap and combat damage measured on your turn.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ridge Ram";
const RAM: &str = "Name:Test Ridge Ram
ManaCost:3 W
Types:Creature Sheep
PT:1/4
S:Mode$ CombatDamageToughness | Condition$ PlayerTurn | ValidCard$ Creature | Description$ Text.
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Stretch | TriggerDescription$ Text.
SVar:Stretch:DB$ Pump | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 100 | NumDef$ +N
SVar:N:Count$CardsInYourHand
Oracle:Text.";
const HARE: &str = "Name:Test Ridge Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:2/3\nOracle:";
const CUT: &str = "Name:Test Ridge Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";

fn scene(active: PlayerId, n: usize) -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RAM, HARE, CUT], &[]),
        1557,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(active, Step::BeginningOfCombat);
    let source = sc.card(A, Battlefield, NAME);
    let hares = sc.cards(B, Battlefield, &vec!["Test Ridge Hare"; n]);
    sc.cards(A, Hand, &["Test Ridge Cut", "Mountain", "Plains"]);
    (Script::new(sc.build()), source, hares)
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
fn preview(s: &Script, id: ObjectId) -> Option<u32> {
    player_view(&s.st, B)
        .battlefield
        .iter()
        .find(|o| o.id == id)
        .unwrap()
        .combat_damage_override
}
#[test]
fn more_than_a_hundred_eligible_creatures_still_permits_only_a_hundred_distinct_targets() {
    let (mut s, ram, _) = scene(A, 100);
    let text = rules_text(s.st.card_def(ram)).join(" ");
    assert!(
        text.contains("up to 100 target creatures") && text.contains("As long as it's your turn"),
        "{text}"
    );
    attack(&mut s, ram, B);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.options().len(), 101);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 100 });
    assert!(
        s.decision()
            .validate(&Response::Pick((0..101).collect()))
            .is_err()
    );
    assert!(s.decision().validate(&Response::Pick(vec![0, 0])).is_err());
    s.respond(Response::Pick((0..100).collect()));
    assert_eq!(s.st.stack[0].all_targets().count(), 100);
    s.pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| chars(&s.st, id).toughness.is_some_and(|n| n >= 6))
            .count(),
        100
    );
}
#[test]
fn all_surviving_targets_get_the_same_hand_size_at_resolution() {
    let (mut s, ram, hares) = scene(A, 2);
    attack(&mut s, ram, B);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(ram)
    }));
    s.respond(Response::Pick(vec![0, 1, 2]));
    s.cast("Test Ridge Cut").target_object(hares[0]).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(preview(g, ram), Some(6));
        assert_eq!(preview(g, hares[1]), Some(5));
        assert_eq!(chars(&g.st, ram).power, Some(1));
        g.pass_all().respond(Response::Pick(vec![])).pass_all();
        assert_eq!(g.st.player(B).life, 34);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn zero_targets_is_legal_and_opponents_turn_uses_power() {
    let (mut s, ram, _) = scene(A, 1);
    attack(&mut s, ram, B);
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(chars(&s.st, ram).toughness, Some(4));
    let (mut s, ram, hares) = scene(B, 1);
    assert_eq!(preview(&s, ram), None);
    assert_eq!(preview(&s, hares[0]), None);
    attack(&mut s, hares[0], A);
    s.pass_all().respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.st.player(A).life, 38);
}
#[test]
fn reject_other_conditions_limits_and_mixed_dynamic_effects() {
    for bad in [
        RAM.replace("PlayerTurn", "OpponentTurn"),
        RAM.replace("TargetMax$ 100", "TargetMax$ 256"),
        RAM.replace("TargetMin$ 0", "TargetMin$ 1"),
        RAM.replace("Count$CardsInYourHand", "Count$CardPower"),
        RAM.replace("NumDef$ +N", "NumDef$ +N | KW$ Flying"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
