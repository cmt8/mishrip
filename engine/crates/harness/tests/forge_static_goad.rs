//! D-351. See docs/rules-notes/d351-static-goad.md.
use engine_core::declaration::Duty;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const CRAB: &str = "Name:Test Quiet Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/4\nOracle:";
const AURA: &str = "Name:Test Angry Glow\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | Goad$ True | Description$ Text.\nOracle:Text.";
const GEAR: &str = "Name:Test Angry Gear\nManaCost:0\nTypes:Artifact Equipment\n\
    S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | Goad$ True | Description$ Text.\n\
    A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature.OppCtrl | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Angry Bell\nManaCost:0\nTypes:Artifact\n\
    S:Mode$ Continuous | Affected$ Creature.Crab | Goad$ True | Description$ Text.\nOracle:Text.";
const TAUNT: &str = "Name:Test Shout\nManaCost:0\nTypes:Instant\nA:SP$ Goad | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const QUIET: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[CRAB, AURA, GEAR, BELL, TAUNT, QUIET, BREAK], &[]),
        351,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn check(s: &Script, id: ObjectId, expected: &[PlayerId]) {
    for p in [A, B, C, D] {
        let view = player_view(&s.st, p);
        let o = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(o.goaded, expected);
    }
}

#[test]
fn cr_701_15bc_static_and_temporary_requirements_are_unique_per_player() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Quiet Crab");
    for p in [B, B, C] {
        let aura = sc.card(p, Battlefield, "Test Angry Glow");
        sc.attach(aura, id);
    }
    let mut s = Script::new(sc.build());
    check(&s, id, &[B, C]);
    assert_eq!(engine_core::layers::chars(&s.st, id).power, Some(7));
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker: id,
            defender: D
        }]
    );
    let rules = player_view(&s.st, A).declaration_rules.unwrap();
    assert_eq!(
        rules.rules.creatures[0].duties,
        [Duty::Goaded { by: B }, Duty::Goaded { by: C }]
    );
}

#[test]
fn cr_611_3a_equipment_moves_and_its_rule_moves_with_it() {
    let mut sc = scene();
    let gear = sc.card(A, Battlefield, "Test Angry Gear");
    let one = sc.card(B, Battlefield, "Test Quiet Crab");
    let two = sc.card(C, Battlefield, "Test Quiet Crab");
    sc.attach(gear, one);
    sc.card(A, Hand, "Test Break");
    let mut s = Script::new(sc.build());
    check(&s, one, &[A]);
    s.activate("Test Angry Gear").target_object(two).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        check(game, one, &[]);
        check(game, two, &[A]);
        game.cast("Test Break").target_object(gear).pay().pass_all();
        check(game, two, &[]);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_613_11_silencing_the_goaded_creature_does_not_cancel_the_rule() {
    let mut sc = scene();
    let bell = sc.card(B, Battlefield, "Test Angry Bell");
    let id = sc.card(A, Battlefield, "Test Quiet Crab");
    sc.cards(A, Hand, &["Test Hush", "Test Hush"]);
    let mut s = Script::new(sc.build());
    check(&s, id, &[B]);
    s.cast("Test Hush").target_object(id).pay().pass_all();
    check(&s, id, &[B]);
    s.cast("Test Hush").target_object(bell).pay().pass_all();
    check(&s, id, &[]);
}

#[test]
fn cr_701_15d_repeat_goad_adds_no_requirement() {
    let mut sc = scene();
    let bell = sc.card(A, Battlefield, "Test Angry Bell");
    let id = sc.card(B, Battlefield, "Test Quiet Crab");
    sc.cards(A, Hand, &["Test Shout", "Test Break"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shout").target_object(id).pay().pass_all();
    check(&s, id, &[A]);
    assert_eq!(s.count(|e| matches!(e, Event::Goaded { .. })), 0);
    s.cast("Test Break").target_object(bell).pay().pass_all();
    check(&s, id, &[]);
}

#[test]
fn cr_701_15a_an_existing_timed_goad_survives_a_shorter_static_one() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Quiet Crab");
    sc.cards(A, Hand, &["Test Shout", "Test Angry Glow", "Test Break"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shout").target_object(id).pay().pass_all();
    s.cast("Test Angry Glow").target_object(id).pay().pass_all();
    check(&s, id, &[A]);
    let glow =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == "Test Angry Glow")
            .unwrap();
    s.cast("Test Break").target_object(glow).pay().pass_all();
    check(&s, id, &[A]);
}

#[test]
fn reject_unsupported_static_goad_shapes() {
    for bad in [
        BELL.replace("Goad$ True", "Goad$ False"),
        BELL.replace("Goad$ True", "Goad$ True | AffectedZone$ All"),
        AURA.replace("Goad$ True", "Goad$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
