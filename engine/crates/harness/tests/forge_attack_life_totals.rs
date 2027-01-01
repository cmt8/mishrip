//! D-1672. Compare the attacker and defender independently at declaration.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hilltop Fox";
const FOX:&str="Name:Test Hilltop Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/3
T:Mode$ Attacks | ValidCard$ Card.Self | Attacked$ Player.withMostLife | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1
T:Mode$ Attacks | ValidCard$ Card.Self | NoResolvingCheck$ True | CheckDefinedPlayer$ You.withMostLife | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.
SVar:Heal:DB$ GainLife | LifeAmount$ 3
Oracle:Whenever Test Hilltop Fox attacks the player with the most life or tied for most life, put a +1/+1 counter on it.\\nWhenever Test Hilltop Fox attacks while you have the most life or are tied for most life, you gain 3 life.";
const WALKER: &str = "Name:Test Old Marshal\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const AWARD: &str = "Name:Test New Award\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 8 | SpellDescription$ Text.\nOracle:Text.";
fn attack(life: [i32; 3], walker: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, WALKER, AWARD], &[]),
        1672,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for (p, life) in [A, B, C].into_iter().zip(life) {
        sc.library(p, "Plains", 9);
        sc.life(p, life);
    }
    sc.card(A, Hand, "Test New Award");
    let fox = sc.card(A, Battlefield, NAME);
    let pw = sc.card(B, Battlefield, "Test Old Marshal");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    for phrase in [
        "attacks the player with the most life",
        "attacks while you have the most life",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    s.pass_all().pick("attack", |_, o| {
        *o == if walker {
            OptionDesc::AttackPlaneswalker {
                attacker: fox,
                planeswalker: pw,
            }
        } else {
            OptionDesc::Attack {
                attacker: fox,
                defender: B,
            }
        }
    });
    (s, fox)
}
#[test]
fn only_the_qualifying_trigger_fires_for_a_sole_leader() {
    for (life, who, walker) in [
        ([12, 9, 10], Some(A), false),
        ([8, 10, 9], Some(B), false),
        ([9, 8, 10], None, false),
        ([12, 12, 10], Some(A), true),
        ([8, 10, 10], None, true),
        ([8, 10, 10], Some(B), false),
    ] {
        let (mut s, id) = attack(life, walker);
        assert_eq!(
            s.st.stack.len(),
            usize::from(who.is_some()),
            "{life:?} {walker}"
        );
        if who.is_some() {
            s.pass_all();
        }
        assert_eq!(
            s.st.player(A).life,
            life[0] + if who == Some(A) { 3 } else { 0 }
        );
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            u32::from(who == Some(B))
        );
    }
}
#[test]
fn ties_can_trigger_both_and_a_new_leader_does_not_reverse_either_check() {
    let (mut s, id) = attack([12, 12, 12], false);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test New Award").target_player(C).pay().pass_all();
    assert_eq!(s.st.player(C).life, 20);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.pass_all().pass_all();
        assert_eq!(game.st.player(A).life, 15);
        assert_eq!(game.st.object(id).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn do_not_lose_intervening_conditions_or_different_defenders() {
    for (from, to) in [
        ("Player.withMostLife", "Player.withLeastLife"),
        ("You.withMostLife", "Opponent.withMostLife"),
        ("NoResolvingCheck$ True | ", ""),
        ("attacks while you have", "attacks, if you have"),
        ("You.withMostLife", "You.withMostLife | CheckSVar$ N"),
    ] {
        assert!(
            !forge_test_blockers(&FOX.replace(from, to)).is_empty(),
            "{from} to {to}"
        );
    }
}
