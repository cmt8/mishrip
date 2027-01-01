//! D-1816. A second declaration slot is not a second blocking creature.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    declaration::{Duty, Refusal},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ONE: &str = "Name:Test Pair Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/4\nK:CARDNAME can't attack or block alone.\nOracle:Text.";
const TWO: &str = "Name:Test Shy Lynx\nManaCost:1\nTypes:Creature Cat\nPT:2/3\nK:CARDNAME can't block alone.\nOracle:Text.";
const THREE: &str = "Name:Test Trail Bat\nManaCost:1\nTypes:Creature Bat\nPT:2/1\nOracle:Text.";
const LURE: &str = "Name:Test Drum\nManaCost:1\nTypes:Creature Beast\nPT:2/3\nK:All creatures able to block CARDNAME do so.\nOracle:Text.";
const EXTRA: &str = "Name:Test Tower\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | CanBlockAmount$ 1 | Description$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Thin Bridge\nManaCost:2\nTypes:Artifact\nS:Mode$ BlockRestrict | MaxBlockers$ 1 | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ONE, TWO, THREE, LURE, EXTRA, LIMIT], &[]),
        1816,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(sc: Scenario, attacks: &[(ObjectId, PlayerId)]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &(attacker, defender) in attacks {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pass_all();
    s
}
fn block(s: &mut Script, blocker: ObjectId, attacker: ObjectId) {
    s.pick("block", |_, o| {
        *o == OptionDesc::Block { blocker, attacker }
    });
}

#[test]
fn cr_506_5_two_blockers_can_block_different_attackers() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Pair Fox");
    let d = sc.card(A, Battlefield, "Test Trail Bat");
    let b = sc.card(B, Battlefield, "Test Pair Fox");
    let c = sc.card(B, Battlefield, "Test Shy Lynx");
    let mut s = attack(sc, &[(a, B), (d, B)]);
    let text = rules_text(s.st.card_def(b)).join(" ");
    assert!(
        text.contains("can't attack alone") && text.contains("can't block alone"),
        "{text}"
    );
    let rules = player_view(&s.st, B).declaration_rules.unwrap().rules;
    assert_eq!(
        rules.judge(&[Some(0), None]),
        Err(Refusal::Alone { creature: b })
    );
    assert!(
        rules.creatures[0]
            .duties
            .contains(&Duty::CantBlockAlone { source: b })
    );
    assert!(rules.judge(&[Some(0), Some(1)]).is_ok());
    block(&mut s, b, a);
    assert!(matches!(s.decision().prim, Primitive::PickN { min: 1, .. }));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        block(g, c, d);
        assert_eq!(g.count(|e| matches!(e, Event::BlockerDeclared { .. })), 2);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_802_4b_other_defender_cannot_supply_a_partner() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Shy Lynx");
    let d = sc.card(A, Battlefield, "Test Trail Bat");
    sc.card(B, Battlefield, "Test Pair Fox");
    sc.card(C, Battlefield, "Test Shy Lynx");
    let s = attack(sc, &[(a, B), (d, C)]);
    assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
    assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 0);
}

#[test]
fn cr_509_1b_additional_slots_cannot_satisfy_a_partner_requirement() {
    for limit in [false, true] {
        let mut sc = scene();
        let a = sc.card(A, Battlefield, "Test Drum");
        let d = sc.card(A, Battlefield, "Test Drum");
        sc.card(B, Battlefield, "Test Tower");
        sc.card(B, Battlefield, "Test Shy Lynx");
        if limit {
            sc.card(B, Battlefield, "Test Thin Bridge");
            sc.card(B, Battlefield, "Test Pair Fox");
        }
        let s = attack(sc, &[(a, B), (d, B)]);
        assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
        assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 0);
    }
}

#[test]
fn cr_509_1c_distinct_blockers_can_meet_the_maximum_requirements() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Drum");
    let d = sc.card(A, Battlefield, "Test Trail Bat");
    sc.card(B, Battlefield, "Test Tower");
    let b = sc.card(B, Battlefield, "Test Shy Lynx");
    let c = sc.card(B, Battlefield, "Test Pair Fox");
    let mut s = attack(sc, &[(a, B), (d, B)]);
    let rules = player_view(&s.st, B).declaration_rules.unwrap().rules;
    assert_eq!(rules.best(&[]), Some(2));
    assert_eq!(
        rules.judge(&[Some(0), Some(1), None, None]),
        Err(Refusal::Alone { creature: b })
    );
    block(&mut s, b, a);
    block(&mut s, b, d);
    block(&mut s, c, a);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 3);
}

#[test]
fn cr_508_1c_no_solo_attack_but_block_only_restriction_allows_one() {
    for (name, allow) in [("Test Pair Fox", false), ("Test Shy Lynx", true)] {
        let mut sc = scene();
        sc.card(A, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareAttackers, allow);
    }
    assert!(
        !forge_test_blockers(&ONE.replace("block alone.", "block alone unless tapped.")).is_empty()
    );
}
