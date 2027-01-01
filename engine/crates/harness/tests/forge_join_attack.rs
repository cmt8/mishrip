//! D-2105. Conditional combat duties and land mana triggers.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    declaration::Refusal,
    mana::ManaType::{Blue, Green, Red},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BELL: &str = "Name:Test Harbor Bell\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ TapsForMana | ValidCard$ Land | Activator$ Opponent | TriggerZones$ Battlefield | Execute$ Subside | TriggerDescription$ Text.\n\
 SVar:Subside:DB$ TapAll | Defined$ TriggeredActivator | ValidCards$ Land\n\
 S:Mode$ AttackRequirement | ValidAttacker$ Creature.OppCtrl | ValidCard$ Creature.OppCtrl | Description$ Text.\nOracle:Text.";
const FISH: &str = "Name:Test Harbor Fish\nManaCost:1\nTypes:Creature Fish\nPT:1/2\nOracle:";
const EEL: &str = "Name:Test Harbor Eel\nManaCost:2\nTypes:Creature Fish\nPT:2/2\nS:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Harbor Fee\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\nOracle:Text.";
const CAP: &str = "Name:Test Harbor Cap\nManaCost:2\nTypes:Artifact\nS:Mode$ AttackRestrict | MaxAttackers$ 1 | Description$ Text.\nOracle:Text.";
const PLAN: &str = "Name:Test Harbor Scheme\nManaCost:0\nTypes:Instant\n\
 A:SP$ Effect | StaticAbilities$ Decide | ActivationPhases$ Upkeep->BeginCombat | ActivationFirstCombat$ True | SpellDescription$ Text.\n\
 SVar:Decide:Mode$ Continuous | Affected$ Player | DeclaresAttackers$ You | DeclaresBlockers$ You | Description$ Text.\nOracle:Cast this spell only before attackers are declared.";
const TAKE: &str = "Name:Test Harbor Seizure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Harbor Mist\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
fn board(players: u8, owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[BELL, FISH, EEL, TAX, CAP, PLAN, TAKE, STEAL], &[]),
        2105,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Island", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(owner, Battlefield, "Test Harbor Bell");
    sc
}
#[test]
fn no_attack_is_legal_but_every_able_attacker_must_join_a_nonempty_attack() {
    let mut sc = board(3, B);
    let ids = sc.cards(A, Battlefield, &["Test Harbor Fish"; 3]);
    sc.tapped(ids[2]);
    let mut s = Script::new(sc.build());
    let words =
        rules_text(s.st.card_def(s.find(B, Battlefield, "Test Harbor Bell").unwrap())).join(" ");
    assert!(
        words.contains("all creatures that opponent controls attack if able")
            && words.contains("tap all lands that player controls"),
        "{words}"
    );
    s.pass_all();
    let rules = player_view(&s.st, A).declaration_rules.unwrap().rules;
    assert!(rules.judge(&[None, None]).is_ok());
    assert!(rules.judge(&[Some(0), Some(1)]).is_ok());
    assert!(matches!(
        rules.judge(&[None, Some(0)]),
        Err(Refusal::Requirements {
            obeyed: 1,
            possible: 2
        })
    ));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let mut skip = Script::new(load_json(&save_json(&s.st)).unwrap());
    skip.respond(Response::Pick(vec![]));
    assert!(skip.st.combat.as_ref().unwrap().attackers.is_empty());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("another opponent", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        });
        assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 2);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn independent_requirement_removes_the_empty_branch_and_a_cap_still_applies() {
    for cap in [false, true] {
        let mut sc = board(2, B);
        let fish = sc.card(A, Battlefield, "Test Harbor Fish");
        let eel = sc.card(A, Battlefield, "Test Harbor Eel");
        if cap {
            sc.card(A, Battlefield, "Test Harbor Cap");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let rules = player_view(&s.st, A).declaration_rules.unwrap().rules;
        assert!(rules.judge(&[None, None]).is_err());
        if !cap {
            s.pick(
                "fish",
                |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==fish),
            );
        }
        s.pick(
            "eel",
            |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==eel),
        );
        assert_eq!(
            s.st.combat.as_ref().unwrap().attackers.len(),
            if cap { 1 } else { 2 }
        );
    }
}
#[test]
fn choosing_attackers_for_another_player_still_allows_no_attack() {
    let mut sc = board(2, B);
    sc.cards(A, Battlefield, &["Test Harbor Fish"; 2]);
    sc.card(B, Hand, "Test Harbor Scheme");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Harbor Scheme").pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseAttacker { .. }));
    s.pick("none", |_, o| *o == OptionDesc::Decline);
    if matches!(s.kind(), ChoiceKind::ChooseAttacker { .. }) {
        assert_eq!(s.options(), [OptionDesc::Decline]);
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
}
#[test]
fn the_controller_is_exempt_and_a_tax_does_not_force_a_payment() {
    for owner in [A, B] {
        let mut sc = board(2, owner);
        sc.cards(A, Battlefield, &["Test Harbor Fish"; 2]);
        if owner == B {
            sc.card(B, Battlefield, "Test Harbor Fee");
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        let rules = player_view(&s.st, A).declaration_rules.unwrap().rules;
        assert!(rules.judge(&[None, None]).is_ok());
        assert!(rules.judge(&[None, Some(0)]).is_ok());
        if owner == B {
            assert!(rules.judge(&[Some(0), Some(0)]).is_err());
        }
    }
}
#[test]
fn the_land_trigger_waits_for_priority_and_counts_current_lands_of_the_original_activator() {
    let mut sc = board(3, B);
    sc.cards(A, Battlefield, &["Forest", "Island"]);
    let own = sc.card(A, Battlefield, "Plains");
    let theirs = sc.card(B, Battlefield, "Mountain");
    let other = sc.card(C, Battlefield, "Mountain");
    let taken = sc.card(C, Battlefield, "Plains");
    sc.cards(A, Hand, &["Test Harbor Seizure", "Test Harbor Mist"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Mist").target_object(other).pass_all();
    assert!(s.st.stack.is_empty());
    s.tap("Forest", Green);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!s.st.object(own).tapped);
    s.tap("Island", Blue);
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Harbor Seizure")
        .target_object(taken)
        .pass_all()
        .pass_all();
    assert!(s.st.object(own).tapped && s.st.object(taken).tapped);
    assert!(!s.st.object(theirs).tapped);
    s.pass_all().pass().tap("Mountain", Red);
    assert!(s.st.stack.is_empty());
}
#[test]
fn partial_groups_and_unbound_activators_are_rejected() {
    for bad in [
        BELL.replace("ValidAttacker$ Creature.OppCtrl", "ValidAttacker$ Creature"),
        BELL.replace("ValidCard$ Creature.OppCtrl", "ValidCard$ Creature.Other"),
        BELL.replace("TriggeredActivator", "TriggeredOpponent"),
        BELL.replace("ValidCards$ Land", "ValidCards$ Land.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
