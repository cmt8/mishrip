//! D-1578. See docs/rules-notes/d1578-poisoned-defenders.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const DECREE: &str = "Name:Test Viper Statue\nManaCost:1\nTypes:Artifact\n\
T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.OppCtrl | ValidTarget$ You | Execute$ Punish | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Punish:DB$ Poison | Defined$ TriggeredAttackingPlayer | Num$ 2\n\
T:Mode$ AttackersDeclared | Execute$ Reward | TriggerZones$ Battlefield | AttackedTarget$ Player.IsPoisoned | TriggerDescription$ Text.\n\
SVar:Reward:DB$ Draw | Defined$ TriggeredAttackingPlayer\nOracle:Whenever a player attacks, if one or more players being attacked are poisoned, the attacking player draws a card.";
const STING: &str = "Name:Test Sting\nManaCost:0\nTypes:Instant\nA:SP$ Poison | ValidTgts$ Player | Num$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MOTH: &str = "Name:Test Viper Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Double Strike\nOracle:Double strike";
const BOUNCE: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Viper Guard\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Viper Tower\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Viper Hero\nManaCost:no cost\nColors:green\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";

fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DECREE, STING, MOTH, BOUNCE, WALKER, SIEGE], &[]),
        1578,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(B, Battlefield, "Test Viper Statue");
    sc.card(A, Hand, "Test Sting");
    sc.card(A, Hand, "Test Sting");
    sc
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
#[test]
fn one_draw_for_a_split_declaration_and_one_counter_batch_per_damage_step() {
    let mut sc = board();
    let ids = sc.cards(A, Battlefield, &["Test Viper Moth"; 3]);
    let mut s = Script::new(sc.build());
    let words =
        rules_text(s.st.card_def(s.find(B, Battlefield, "Test Viper Statue").unwrap())).join(" ");
    assert!(
        words.contains("if one or more players being attacked are poisoned")
            && words.contains("one or more creatures an opponent controls")
            && words.contains("attacking player draws")
            && words.contains("that player gets two poison counters"),
        "{words}"
    );
    s.cast("Test Sting")
        .target_player(B)
        .pass_all()
        .cast("Test Sting")
        .target_player(C)
        .pass_all()
        .pass_all();
    attack(&mut s, ids[0], B);
    attack(&mut s, ids[1], B);
    attack(&mut s, ids[2], C);
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        for _ in 0..40 {
            if g.st.turn.step == Step::EndOfCombat {
                break;
            }
            match g.kind() {
                ChoiceKind::Priority => g.pass(),
                ChoiceKind::DeclareBlockers => g.respond(Response::Pick(Vec::new())),
                k => panic!("{k:?}"),
            };
        }
        assert_eq!(g.st.turn.step, Step::EndOfCombat);
        assert_eq!(g.st.player(A).counters_of(CounterKind::POISON), 4);
        assert_eq!(g.st.player(B).counters_of(CounterKind::POISON), 1);
        assert_eq!((g.st.player(B).life, g.st.player(C).life), (36, 38));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_last_attacker_at_a_poisoned_player_leaves_before_resolution() {
    let mut sc = board();
    let ids = sc.cards(A, Battlefield, &["Test Viper Moth"; 2]);
    sc.card(B, Hand, "Test Mist");
    let mut s = Script::new(sc.build());
    s.cast("Test Sting").target_player(C).pass_all().pass_all();
    attack(&mut s, ids[0], B);
    attack(&mut s, ids[1], C);
    assert_eq!(s.st.stack.len(), 1);
    s.pass()
        .cast("Test Mist")
        .target_object(ids[1])
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn attacks_on_a_walkers_controller_or_a_battles_protector_must_be_direct() {
    let mut sc = board();
    let walker = sc.card(B, Battlefield, "Test Viper Guard");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    let siege = sc.card(C, Battlefield, "Test Viper Tower");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    let ids = sc.cards(A, Battlefield, &["Test Viper Moth"; 3]);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.cast("Test Sting").target_player(B).pass_all().pass_all();
    s.pick("walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: ids[0],
            planeswalker: walker,
        }
    });
    s.pick("battle", |_, o| {
        *o == OptionDesc::AttackBattle {
            attacker: ids[1],
            battle: siege,
        }
    });
    attack(&mut s, ids[2], C);
    assert!(s.st.stack.is_empty());
}
#[test]
fn different_damage_or_attack_conditions_remain_blocked() {
    for bad in [
        DECREE.replace("CombatDamage$ True", "CombatDamage$ False"),
        DECREE.replace("DamageDoneOnce", "DamageDone"),
        DECREE.replace("ValidTarget$ You", "ValidTarget$ Player"),
        DECREE.replace("ValidSource$ Creature.OppCtrl", "ValidSource$ Creature"),
        DECREE.replace(
            "if one or more players being attacked are poisoned",
            "if you are poisoned",
        ),
        DECREE.replace("Player.IsPoisoned", "Planeswalker.IsPoisoned"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
