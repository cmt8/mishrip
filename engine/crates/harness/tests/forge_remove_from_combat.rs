//! D-427. See docs/rules-notes/d427-remove-from-combat.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::combat_role,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETREAT:&str="Name:Test Safe Crossing
ManaCost:0
Types:Enchantment
A:AB$ RemoveFromCombat | Cost$ 0 | ValidTgts$ Creature.attacking+YouCtrl | SubAbility$ Stand | SpellDescription$ Text.
SVar:Stand:DB$ Untap | Defined$ Targeted
Oracle:{0}: Remove target attacking creature you control from combat. Untap that creature.";
const BOTH: &str = "Name:Test Truce\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
const RUNNER: &str = "Name:Test Ridge Runner\nManaCost:0\nTypes:Creature Cat\nPT:3/3\nOracle:";
const EARLY: &str = "Name:Test Guard\nManaCost:0\nTypes:Creature Soldier\nPT:2/2\nK:First Strike\nOracle:First strike";
const HARM: &str = "Name:Test Incident\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Safe Crossing";
const CAT: &str = "Test Ridge Runner";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, BOTH, RUNNER, EARLY, HARM], &[]),
        427,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Truce", "Test Truce", "Test Incident"]);
    sc
}
fn attack(mut sc: Scenario) -> (Script, ObjectId) {
    let id = sc.card(A, Battlefield, CAT);
    let mut s = Script::new(sc.build());
    s.pass_all();
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack {attacker,defender} if *attacker==id && *defender==B),
    );
    assert!(s.st.object(id).tapped);
    assert_eq!(combat_role(&s.st, id), (true, false));
    (s, id)
}
fn blocked() -> (Script, ObjectId, ObjectId) {
    let mut sc = scene(RETREAT);
    let guard = sc.card(B, Battlefield, "Test Guard");
    let (mut s, id) = attack(sc);
    s.pass_all();
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{blocker,attacker} if *blocker==guard && *attacker==id),
    );
    assert_eq!(combat_role(&s.st, guard), (false, true));
    (s, id, guard)
}
#[test]
fn cr_508_8_withdrawing_the_only_attacker_does_not_skip_blockers_and_damage_steps() {
    let (mut s, id) = attack(scene(RETREAT));
    let enchant = s.find(A, Battlefield, NAME).unwrap();
    let desc = rules_text(s.st.card_def(enchant)).join(" ");
    assert!(
        desc.contains("target attacking creature you control from combat and untap it"),
        "{desc}"
    );
    s.activate(NAME).target_object(id).pay().pass_all();
    assert_eq!(combat_role(&s.st, id), (false, false));
    assert!(!s.st.object(id).tapped);
    assert!(s.st.player(A).attackers_declared_this_turn.contains(&id));
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::RemovedFromCombat{object} if *object==id))
    );
    for step in [Step::DeclareBlockers, Step::CombatDamage, Step::EndOfCombat] {
        s.pass_all();
        assert_eq!(s.st.turn.step, step);
    }
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn cr_511_1_attacking_during_the_end_of_combat_step() {
    let (mut s, id) = attack(scene(RETREAT));
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert_eq!(s.st.player(B).life, 37);
    s.activate(NAME).target_object(id).pay().pass_all();
    assert_eq!(combat_role(&s.st, id), (false, false));
    assert!(!s.st.object(id).tapped);
    assert_eq!(s.st.player(B).life, 37);
}
#[test]
fn cr_608_2b_another_resolution_must_recheck_that_the_target_is_attacking() {
    let (mut s, id) = attack(scene(RETREAT));
    s.activate(NAME).target_object(id).pay();
    s.cast("Test Truce").target_object(id).pay().pass_all();
    assert_eq!(combat_role(&s.st, id), (false, false));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.object(id).tapped);
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_509_1h_attacker_remains_blocked_after_the_last_blocker_is_removed() {
    let (mut s, id, guard) = blocked();
    s.cast("Test Truce").target_object(guard).pay().pass_all();
    let attack = &s.st.combat.as_ref().unwrap().attackers[0];
    assert!(attack.blocked && attack.blockers.is_empty());
    assert_eq!(combat_role(&s.st, guard), (false, false));
    assert_eq!(combat_role(&s.st, id), (true, false));
    assert!(s.st.player(B).blockers_declared_this_turn.contains(&guard));
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn cr_509_1g_the_blocker_is_still_blocking_and_can_still_be_removed() {
    for destroy in [true, false] {
        let (mut s, id, guard) = blocked();
        if destroy {
            s.cast("Test Incident").target_object(id).pay().pass_all();
        } else {
            s.activate(NAME).target_object(id).pay().pass_all();
        }
        assert_eq!(combat_role(&s.st, guard), (false, true));
        assert!(player_view(&s.st, A).combat.unwrap().is_blocking(guard));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.cast("Test Truce").target_object(guard).pay().pass_all();
            assert_eq!(combat_role(&g.st, guard), (false, false));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_510_1d_an_unopposed_blocker_deals_no_damage_but_first_strike_still_applies() {
    let (mut s, id, guard) = blocked();
    s.activate(NAME).target_object(id).pay().pass_all();
    for step in [Step::CombatDamage, Step::CombatDamage, Step::EndOfCombat] {
        s.pass_all();
        assert_eq!(s.st.turn.step, step);
        assert_eq!(s.st.object(id).damage_marked, 0);
        assert_eq!(s.st.object(guard).damage_marked, 0);
    }
    s.pass_all();
    assert_eq!(combat_role(&s.st, guard), (false, false));
}
#[test]
fn untap_before_removal_preserves_the_same_target() {
    let card = RETREAT
        .replace("AB$ RemoveFromCombat", "AB$ Untap")
        .replace("DB$ Untap", "DB$ RemoveFromCombat");
    let (mut s, id) = attack(scene(&card));
    s.activate(NAME).target_object(id).pay().pass_all();
    assert_eq!(combat_role(&s.st, id), (false, false));
    assert!(!s.st.object(id).tapped);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_unblock_options_unknown_memory_and_incorrect_targets() {
    for bad in [
        BOTH.replace(
            "SpellDescription$",
            "RememberRemovedFromCombat$ True | SpellDescription$",
        ),
        BOTH.replace(
            "SpellDescription$",
            "UnblockCreaturesBlockedOnlyBy$ Self | SpellDescription$",
        ),
        BOTH.replace("Creature.attacking,Creature.blocking", "Player"),
        BOTH.replace("Creature.attacking,Creature.blocking", "Planeswalker"),
        BOTH.replace(
            "ValidTgts$ Creature.attacking,Creature.blocking",
            "Defined$ Remembered",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
