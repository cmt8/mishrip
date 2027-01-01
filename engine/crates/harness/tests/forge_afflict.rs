//! D-432. See docs/rules-notes/d432-afflict.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, mana::ManaType,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ash Knight";
const KNIGHT:&str="Name:Test Ash Knight
ManaCost:2
Types:Artifact Creature Knight
PT:2/6
K:Afflict:3
T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pay | TriggerDescription$ Text.
SVar:Pay:DB$ Mana | Produced$ R | Amount$ X
SVar:X:Count$LifeOppsLostThisTurn
Oracle:Text.";
const GRANT:&str="Name:Test Echo
ManaCost:2
Types:Artifact
S:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl | AddKeyword$ Afflict:2 | Description$ Text.
Oracle:Text.";
const BEAR: &str = "Name:Test Bear\nManaCost:1\nTypes:Creature Bear\nPT:1/2\nOracle:";
const PW: &str = "Name:Test Shield\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[KNIGHT, GRANT, BEAR, PW, REMOVE], &[]),
        432,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn blocked(
    sc: Scenario,
    attacker: ObjectId,
    defender: PlayerId,
    walker: Option<ObjectId>,
    n: usize,
) -> Script {
    let mut s = Script::new(sc.build());
    let attack = if let Some(planeswalker) = walker {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    } else {
        OptionDesc::Attack { attacker, defender }
    };
    s.pass_all().pick("attack", |_, o| *o == attack).pass_all();
    for _ in 0..n {
        assert_eq!(s.who(), defender);
        s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    }
    s
}
#[test]
fn cr_702_130a_one_trigger_for_two_blockers_even_attacking_a_planeswalker() {
    for walker in [true, false] {
        let mut sc = scene();
        let a = sc.card(A, Battlefield, NAME);
        let pw = walker.then(|| {
            let id = sc.card(C, Battlefield, "Test Shield");
            sc.counters(id, CounterKind::LOYALTY, 5);
            id
        });
        sc.cards(C, Battlefield, &["Test Bear"; 2]);
        let mut s = blocked(sc, a, C, pw, 2);
        assert_eq!(s.st.stack.len(), 1);
        assert!(
            rules_text(s.st.card_def(a))
                .join(" ")
                .contains("defending player loses 3 life")
        );
        s.pass_all();
        assert_eq!(s.st.player(C).life, 37);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    }
}
#[test]
fn cr_702_130b_granted_and_printed_abilities_stack_and_count_for_main_phase() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Echo");
    sc.card(B, Battlefield, "Test Bear");
    let mut s = blocked(sc, a, B, None, 1);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(B).life, 35);
        for _ in 0..8 {
            if g.st.turn.step == Step::PostcombatMain {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.step, Step::PostcombatMain);
        g.pass_all();
        assert_eq!(g.st.player(A).mana_pool.amounts[ManaType::Red.index()], 5);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_113_7a_trigger_survives_the_source_leaving() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Fade");
    sc.card(B, Battlefield, "Test Bear");
    let mut s = blocked(sc, a, B, None, 1);
    s.cast("Test Fade").target_object(a).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(s.st.player(B).life, 37);
}
#[test]
fn an_unblocked_creature_does_not_trigger() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, NAME);
    let s = blocked(sc, a, B, None, 0);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn a_nonartifact_attacker_gets_no_grant() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Bear");
    sc.card(A, Battlefield, "Test Echo");
    sc.card(B, Battlefield, "Test Bear");
    let s = blocked(sc, a, B, None, 1);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unknown_amounts() {
    for bad in ["0", "X", "2:3", "-1", "4294967296"] {
        assert!(
            !forge_test_blockers(&KNIGHT.replace("Afflict:3", &format!("Afflict:{bad}")))
                .is_empty()
        );
        assert!(
            !forge_test_blockers(&GRANT.replace("Afflict:2", &format!("Afflict:{bad}"))).is_empty()
        );
    }
}
#[test]
fn an_equivalent_ordinary_trigger_keeps_the_same_condition() {
    let plain = "Name:Test Blood Rat
ManaCost:0
Types:Creature Rat
PT:1/1
T:Mode$ AttackerBlocked | ValidCard$ Card.Self | Execute$ Lose | TriggerDescription$ Text.
SVar:Lose:DB$ LoseLife | Defined$ TriggeredDefendingPlayer | LifeAmount$ 4
Oracle:Whenever Test Blood Rat becomes blocked, defending player loses 4 life.";
    assert!(forge_test_blockers(plain).is_empty());
}
