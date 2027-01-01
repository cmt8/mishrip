//! D-1674. CR 506.1, 601.3, 602.5. Check the current combat step, not the active seat.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Banner of Heat";
const BANNER:&str="Name:Test Banner of Heat\nManaCost:3\nTypes:Enchantment
S:Mode$ CantBeCast | Caster$ Player.Opponent | Phases$ BeginCombat->EndCombat | ValidCard$ Card | Description$ Text.
T:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Taunt | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Taunt:DB$ Goad | Defined$ Valid Creature.ControlledBy Player.TriggeredTarget
Oracle:Your opponents can't cast spells during combat.\\nWhenever a creature you control deals combat damage to a player, goad each creature that player controls.";
const QUIET:&str="Name:Test Banner of Heat\nManaCost:2\nTypes:Enchantment
S:Mode$ CantBeCast | ValidCard$ Instant | Phases$ BeginCombat->EndCombat | Description$ Text.
S:Mode$ CantBeActivated | ValidSA$ Activated.!ManaAbility | Phases$ BeginCombat->EndCombat | ValidCard$ Card | Description$ Text.
Oracle:During combat, players can't cast instant spells or activate abilities that aren't mana abilities.";
const BEAR: &str =
    "Name:Test Angry Bear\nManaCost:1\nTypes:Creature Bear\nPT:1/3\nK:Flash\nOracle:Flash";
const BELL: &str = "Name:Test Warning Bell\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Quiet Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn setup(rule: &str, active: PlayerId, step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[rule, BEAR, BELL, KILL], &[]),
        1674,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
        sc.cards(p, Hand, &["Test Quiet Cut", "Test Angry Bear"]);
        sc.cards(p, Battlefield, &["Test Warning Bell", "Forest"]);
    }
    sc.turn(active, step);
    let source = sc.card(A, Battlefield, NAME);
    (sc, source)
}
fn can_use_bell(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. }))
}
#[test]
fn both_boundary_steps_of_a_combat_without_an_attack_on_an_opponents_turn() {
    let (sc, id) = setup(BANNER, B, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("opponents can't cast spells during combat"),
        "{text}"
    );
    assert!(s.can_cast("Test Quiet Cut"));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    for p in [B, C, A] {
        assert_eq!(s.who(), p);
        assert_eq!(s.can_cast("Test Quiet Cut"), p == A);
        assert_eq!(s.can_cast("Test Angry Bear"), p == A);
        assert!(can_use_bell(&s));
        s.pass();
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    if s.st.turn.step == Step::DeclareAttackers {
        assert!(!s.can_cast("Test Quiet Cut"));
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert!(!s.can_cast("Test Quiet Cut"));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert!(s.can_cast("Test Quiet Cut"));
}
#[test]
fn typed_and_nonmana_restrictions_allow_other_spells_and_mana() {
    let (sc, id) = setup(QUIET, A, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(can_use_bell(&s));
    s.pass_all();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert_eq!(
        text.to_lowercase().matches("during combat").count(),
        2,
        "{text}"
    );
    assert!(!s.can_cast("Test Quiet Cut"));
    assert!(!can_use_bell(&s));
    assert!(s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
    s.cast("Test Angry Bear").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Angry Bear").is_some());
    s.pass();
    assert!(!s.can_cast("Test Quiet Cut") && !can_use_bell(&s));
}
#[test]
fn a_combat_trigger_remains_while_the_restriction_ends_with_its_source() {
    let (mut sc, source) = setup(BANNER, A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Angry Bear");
    let target = sc.card(B, Battlefield, "Test Angry Bear");
    let other = sc.card(C, Battlefield, "Test Angry Bear");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::CombatDamage);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Quiet Cut").target_object(source).pay().pass();
    assert_eq!(s.who(), B);
    assert!(!s.can_cast("Test Angry Bear"));
    s.pass().pass();
    assert_eq!(s.st.stack.len(), 1);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    restored
        .pass()
        .cast("Test Angry Bear")
        .pay()
        .pass_all()
        .pass_all();
    assert!(restored.st.object(target).goaded.contains(&A));
    assert!(restored.st.object(other).goaded.is_empty());
    assert_eq!(
        restored
            .st
            .zones
            .battlefield
            .iter()
            .filter(|&&id| restored.st.object(id).goaded.contains(&A))
            .count(),
        2
    );
}
#[test]
fn reject_partial_ranges_and_uncombined_conditions() {
    for bad in [
        BANNER.replace("BeginCombat->EndCombat", "BeginCombat->DeclareBlockers"),
        BANNER.replace("EndCombat", "EndCombat | PlayerTurn$ True"),
        QUIET.replace("!ManaAbility", "!ManaAbility+Loyalty"),
        QUIET.replace("CantBeActivated", "CantBeActivated,CantAttack"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
