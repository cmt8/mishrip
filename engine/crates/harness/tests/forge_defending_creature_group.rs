//! D-2110. See docs/rules-notes/d2110-defending-creature-group.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FLAG: &str = "Name:Test Bone Banner\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Attacks | ValidCard$ Elf.YouCtrl | TriggerZones$ Battlefield | Execute$ Curse | TriggerDescription$ Text.\n\
 SVar:Curse:DB$ PumpAll | NumAtt$ -2 | NumDef$ -1 | ValidCards$ TriggeredAttacker.Creature+ControlledBy TriggeredDefendingPlayer | IsCurse$ True\nOracle:Whenever an Elf you control attacks, creatures defending player controls get -2/-1 until end of turn.";
const SCOUT: &str = "Name:Test Lake Scout\nManaCost:1\nTypes:Creature Elf\nPT:2/2\nOracle:";
const GUARD: &str =
    "Name:Test Brook Patrol\nManaCost:1\nTypes:Creature Warrior\nPT:5/4\nK:Shroud\nOracle:Shroud";
const WALKER: &str = "Name:Test Marsh Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Raid\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Rout\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FLAG, SCOUT, GUARD, WALKER, STEAL, KILL], &[]),
        2110,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Bone Banner");
    sc.cards(A, Hand, &["Test Raid", "Test Rout"]);
    sc
}
#[test]
fn each_attack_has_one_defender_even_with_simultaneous_attacks() {
    for same in [true, false] {
        let mut sc = scene();
        let attackers = sc.cards(A, Battlefield, &["Test Lake Scout"; 2]);
        let first = sc.card(B, Battlefield, "Test Brook Patrol");
        let second = sc.card(C, Battlefield, "Test Brook Patrol");
        let mut s = Script::new(sc.build());
        s.pass_all();
        for (attacker, defender) in attackers.iter().copied().zip([B, if same { B } else { C }]) {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack { attacker, defender }
            });
        }
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(chars(&s.st, first).power, Some(if same { 1 } else { 3 }));
        assert_eq!(chars(&s.st, second).power, Some(if same { 5 } else { 3 }));
        assert_eq!(chars(&s.st, attackers[0]).power, Some(2));
    }
}
#[test]
fn removing_the_attacker_does_not_erase_the_defender_but_control_changes_matter() {
    let mut sc = scene();
    let attacker = sc.card(A, Battlefield, "Test Lake Scout");
    let defender = sc.card(B, Battlefield, "Test Marsh Guard");
    sc.counters(defender, card_model::CounterKind::LOYALTY, 3);
    let guard = sc.card(B, Battlefield, "Test Brook Patrol");
    let stolen = sc.card(B, Battlefield, "Test Lake Scout");
    let other = sc.card(C, Battlefield, "Test Brook Patrol");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==defender));
    s.cast("Test Raid").target_object(stolen).pass_all();
    s.cast("Test Rout").target_object(attacker).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(chars(&g.st, stolen).controller, A);
        assert_eq!(chars(&g.st, stolen).power, Some(2));
        assert_eq!(chars(&g.st, guard).power, Some(3));
        assert_eq!(chars(&g.st, other).power, Some(5));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn reject_other_trigger_contexts_and_unhandled_qualifiers() {
    for bad in [
        FLAG.replace("Mode$ Attacks", "Mode$ Blocks"),
        FLAG.replace("TriggeredAttacker.", "TriggeredBlocker."),
        FLAG.replace("Creature+ControlledBy", "Creature+Other+ControlledBy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
