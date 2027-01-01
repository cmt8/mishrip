//! D-1096. A trigger on the Equipment watches the current host.
use card_model::{AbilityDef, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BELL:&str="Name:Test Sunset Bell
ManaCost:1
Types:Artifact Equipment
K:Equip:0
A:AB$ Animate | Defined$ Self | Cost$ 1 | Triggers$ Chime | SubAbility$ Suggest | SpellDescription$ Text.
SVar:Chime:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | CombatDamage$ True | ValidTarget$ Player | Execute$ Toll | TriggerDescription$ Text.
SVar:Toll:DB$ LosesGame | Defined$ TriggeredTarget
SVar:Suggest:DB$ Animate | Defined$ Equipped | sVars$ MustBeBlocked
SVar:MustBeBlocked:True
Oracle:Text.";
const BEAR: &str = "Name:Test Dusk Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/3\nOracle:Text.";
const REMOVE: &str = "Name:Test Silence Bells\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BELL, BEAR, REMOVE], &[]),
        1096,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Silence Bells");
    sc
}
fn activate(s: &mut Script, bell: ObjectId, equip: bool) {
    s.pick("activate", |s, o| {
        matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==bell &&
        matches!(s.st.catalog.ability(*ability),AbilityDef::Activated{equip:e,..} if *e==equip))
    });
}
fn strike(s: &mut Script, attacker: ObjectId, block: bool) {
    s.pass_all().pass_all();
    let attack = OptionDesc::Attack {
        attacker,
        defender: B,
    };
    while s.kind() == ChoiceKind::DeclareAttackers && !s.options().contains(&attack) {
        s.respond(Response::Pick(vec![]));
    }
    s.pick("attack", |_, o| *o == attack);
    let mut can_block = false;
    for _ in 0..30 {
        if s.st.turn.step == Step::CombatDamage && s.kind() == ChoiceKind::Priority {
            assert!(can_block);
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            ChoiceKind::DeclareBlockers => {
                if !can_block && s.has(|_, o| matches!(o, OptionDesc::Block { .. })) {
                    can_block = true;
                    if block {
                        s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
                        continue;
                    }
                }
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("{kind:?}"),
        };
    }
    panic!("did not reach combat damage")
}
#[test]
fn unattached_on_resolution_or_later_reequipped_only_the_current_creature_matters() {
    for (attached, old, block) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let mut sc = scene();
        let bell = sc.card(A, Battlefield, "Test Sunset Bell");
        let first = sc.card(A, Battlefield, "Test Dusk Bear");
        let second = sc.card(A, Battlefield, "Test Dusk Bear");
        sc.card(B, Battlefield, "Test Dusk Bear");
        if attached {
            sc.attach(bell, first);
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(bell)).join(" ");
        assert!(
            words.contains("equipped creature deals combat damage")
                && words.contains("loses the game")
                && !words.contains("must be blocked"),
            "{words}"
        );
        activate(&mut s, bell, false);
        s.pay().pass_all();
        activate(&mut s, bell, true);
        s.target_object(second).pass_all();
        assert_eq!(s.st.object(bell).attached_to, Some(second));
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        strike(&mut s, if old { first } else { second }, block);
        let lethal = !old && !block;
        assert_eq!(s.st.player(B).life, if block { 40 } else { 38 });
        assert_eq!(s.st.stack.len(), usize::from(lethal));
        assert!(s.st.in_game(B));
        if lethal {
            s.cast("Test Silence Bells").target_object(bell).pass_all();
            assert!(s.find(A, Graveyard, "Test Sunset Bell").is_some());
            s.pass_all();
        }
        assert_eq!(s.st.in_game(B), !lethal);
        assert!(s.st.in_game(A) && s.st.in_game(C));
    }
}
#[test]
fn destroyed_before_the_grant_does_not_give_the_bear_a_trigger() {
    let mut sc = scene();
    let bell = sc.card(A, Battlefield, "Test Sunset Bell");
    let bear = sc.card(A, Battlefield, "Test Dusk Bear");
    sc.card(B, Battlefield, "Test Dusk Bear");
    sc.attach(bell, bear);
    let mut s = Script::new(sc.build());
    activate(&mut s, bell, false);
    s.pay()
        .cast("Test Silence Bells")
        .target_object(bell)
        .pass_all()
        .pass_all();
    strike(&mut s, bear, false);
    assert_eq!(s.st.player(B).life, 38);
    assert!(s.st.stack.is_empty());
}
#[test]
fn the_equipment_keeps_its_host_but_loses_the_grant_at_cleanup() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    let bell = sc.card(A, Battlefield, "Test Sunset Bell");
    let bear = sc.card(A, Battlefield, "Test Dusk Bear");
    sc.card(B, Battlefield, "Test Dusk Bear");
    sc.attach(bell, bear);
    let mut s = Script::new(sc.build());
    activate(&mut s, bell, false);
    s.pay().pass_all();
    for _ in 0..180 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.object(bell).attached_to, Some(bear));
    strike(&mut s, bear, false);
    assert_eq!(s.st.player(B).life, 38);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_real_animation_or_other_variable_cannot_be_discarded_as_a_hint() {
    for bad in [
        BELL.replace("MustBeBlocked", "DoSomething"),
        BELL.replace("MustBeBlocked:True", "MustBeBlocked:Count$CardPower"),
        BELL.replace(
            "sVars$ MustBeBlocked",
            "sVars$ MustBeBlocked | SubAbility$ Toll",
        ),
        BELL.replace("Defined$ Self", "Defined$ Equipped"),
        BELL.replace("Artifact Equipment", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
