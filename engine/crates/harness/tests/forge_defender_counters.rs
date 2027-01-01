//! D-2288. See docs/rules-notes/d2288-defender-counter-blocks.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCOUT: &str = "Name:Test Ash Scout\nManaCost:2\nTypes:Creature Scout\nPT:2/3\nK:Ward:1\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Wave | TriggerDescription$ Text.\n\
SVar:Wave:DB$ Radiation | ValidTgts$ Player | Num$ 2\n\
S:Mode$ CantBlockBy | ValidAttacker$ Card.Self | ValidDefender$ Player.Condition Counters.RAD | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Ash Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const RAY: &str = "Name:Test Ash Cloud\nManaCost:0\nTypes:Instant\n\
A:SP$ Radiation | ValidTgts$ Player | Num$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Ash Guide\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Ash Siege\nManaCost:4\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Ash Wind\nManaCost:no cost\nColors:green\nTypes:Creature Fox\nPT:3/3\nOracle:Text.";
fn attack(dest: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, RAY, FOX, WALKER, SIEGE], &[]),
        2288,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    let attacker = sc.card(A, Battlefield, "Test Ash Scout");
    let blocker = sc.card(B, Battlefield, "Test Ash Fox");
    let walker = sc.card(B, Battlefield, "Test Ash Guide");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let siege = sc.card(C, Battlefield, "Test Ash Siege");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    sc.cards(A, Hand, &["Test Ash Cloud"; 2]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("defending player has a rad counter"),
        "{text}"
    );
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.pass_all().pick("attack", |_, o| match o {
        OptionDesc::Attack { defender, .. } => dest == "player" && *defender == B,
        OptionDesc::AttackPlaneswalker { planeswalker, .. } => {
            dest == "walker" && *planeswalker == walker
        }
        OptionDesc::AttackBattle { battle, .. } => dest == "battle" && *battle == siege,
        _ => false,
    });
    (s, attacker, blocker)
}
#[test]
fn counters_on_the_defending_player_matter_at_declaration() {
    for dest in ["player", "walker", "battle"] {
        let (mut s, _, _) = attack(dest);
        s.cast("Test Ash Cloud").target_player(B).pass_all();
        assert_eq!(s.st.player(B).counters_of(CounterKind::RAD), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert!(!g.st.combat.as_ref().unwrap().attackers[0].blocked);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn unrelated_or_late_counters_never_undo_a_block() {
    for dest in ["player", "walker", "battle"] {
        let (mut s, attacker, blocker) = attack(dest);
        s.cast("Test Ash Cloud")
            .target_player(C)
            .pass_all()
            .pass_all();
        s.pick("block", |_, o| {
            *o == OptionDesc::Block { attacker, blocker }
        });
        s.cast("Test Ash Cloud").target_player(B).pass_all();
        let attack = &s.st.combat.as_ref().unwrap().attackers[0];
        assert!(attack.blocked);
        assert_eq!(attack.blockers, [blocker]);
        assert_eq!(s.st.player(B).counters_of(CounterKind::RAD), 1);
    }
}
#[test]
fn only_supported_player_counters_and_exact_restrictions_are_recognized() {
    assert!(forge_test_blockers(SCOUT).is_empty());
    assert!(forge_test_blockers(&SCOUT.replace("Counters.RAD", "Counters.POISON")).is_empty());
    for (was, now) in [
        ("Counters.RAD", "Counters.P1P1"),
        ("Counters.RAD", "Counters.RAD_GE2"),
        ("Player.Condition", "Opponent.Condition"),
        ("Card.Self", "Creature.YouCtrl"),
        (
            "ValidDefender$",
            "ValidBlocker$ Creature.Blue | ValidDefender$",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SCOUT.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
