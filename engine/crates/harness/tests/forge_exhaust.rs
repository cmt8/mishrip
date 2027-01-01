//! D-939. Exhaust is an activation restriction. CR 602.5b–c, 702.177.
use card_model::CounterKind;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RELIC: &str = "Name:Test Relic\nManaCost:0\nTypes:Artifact\n\
A:AB$ GainLife | Cost$ 0 | LifeAmount$ 1 | Exhaust$ True | SpellDescription$ Text.\n\
A:AB$ GainLife | Cost$ 0 | LifeAmount$ 3 | Exhaust$ True | SpellDescription$ Text.\n\
Oracle:Exhaust — {0}: You gain 1 life.\\nExhaust — {0}: You gain 3 life.";
const BEND: &str = "Name:Test Stones\nManaCost:1 G\nTypes:Enchantment\n\
A:AB$ Earthbend | Cost$ 2 | Exhaust$ True | PlayerTurn$ True | Num$ 3 | SpellDescription$ Text.\n\
Oracle:Exhaust — {2}: Earthbend 3. Activate only during your turn.";
const STOP: &str = "Name:Test Disrupt\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Acquire\nManaCost:0\nTypes:Instant\n\
A:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[RELIC, BEND, STOP, TAKE, BOUNCE], &[]),
        939,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn is_activation(o: &OptionDesc, id: ObjectId, index: u16) -> bool {
    matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.index==index)
}
fn can_use(s: &Script, id: ObjectId, index: u16) -> bool {
    s.has(|_, o| is_activation(o, id, index))
}
#[test]
fn each_ability_of_each_object_has_its_own_limit_even_when_countered() {
    let mut sc = scene();
    let first = sc.card(A, Zone::Battlefield, "Test Relic");
    let second = sc.card(A, Zone::Battlefield, "Test Relic");
    sc.card(A, Zone::Hand, "Test Disrupt");
    let mut s = Script::new(sc.build());
    let before = s.st.players[0].life;
    s.pick("first ability", |_, o| is_activation(o, first, 0));
    assert!(!can_use(&s, first, 0));
    assert!(can_use(&s, first, 1) && can_use(&s, second, 0));
    let ability = s.st.stack.last().unwrap().id;
    s.cast("Test Disrupt").target_object(ability).pass_all();
    assert_eq!(s.st.players[0].life, before);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert!(!can_use(&s, first, 0));
    s.pick("other ability", |_, o| is_activation(o, first, 1))
        .pass_all();
    assert!(!can_use(&s, first, 1) && can_use(&s, second, 1));
    assert_eq!(s.st.players[0].life, before + 3);
}
#[test]
fn limits_follow_control_and_turn_changes_but_leave_with_the_object() {
    let mut sc = scene();
    let id = sc.card(B, Zone::Battlefield, "Test Relic");
    sc.card(A, Zone::Hand, "Test Acquire");
    sc.card(B, Zone::Hand, "Test Lift");
    let mut s = Script::new(sc.build());
    s.pass()
        .pick("first", |_, o| is_activation(o, id, 0))
        .pass_all();
    s.cast("Test Acquire").target_object(id).pass_all();
    assert_eq!(chars(&s.st, id).controller, A);
    assert!(!can_use(&s, id, 0) && can_use(&s, id, 1));
    for _ in 0..32 {
        if s.st.turn.active == B && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.who(), B);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!can_use(&s, id, 0) && can_use(&s, id, 1));
    s.pass_all();
    if s.who() != B {
        s.pass();
    }
    s.cast("Test Lift").target_object(id).pass_all();
    for _ in 0..32 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        s.pass_all();
    }
    s.cast("Test Relic").pass_all();
    let new = s.find(B, Zone::Battlefield, "Test Relic").unwrap();
    assert_ne!(id, new);
    assert!(can_use(&s, new, 0) && can_use(&s, new, 1));
}
#[test]
fn exhaust_preserves_the_timing_targets_and_instructions() {
    let mut sc = scene();
    let mine = sc.card(A, Zone::Battlefield, "Test Stones");
    let theirs = sc.card(B, Zone::Battlefield, "Test Stones");
    for p in [A, B] {
        sc.cards(p, Zone::Battlefield, &["Forest"; 4]);
    }
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!can_use(&s, theirs, 0));
    s.pass();
    let target = s.find(A, Zone::Battlefield, "Forest").unwrap();
    s.activate("Test Stones")
        .target_object(target)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(target).counters_of(CounterKind::PlusOne), 3);
    assert!(!can_use(&s, mine, 0));
    let cat = forge_test_catalog(&[BEND], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Stones").unwrap()));
    assert!(
        text[0].starts_with("Exhaust — {2}: Earthbend 3 "),
        "{text:?}"
    );
}
#[test]
fn incompatible_limits_or_other_uses_of_the_flag_stay_blocked() {
    for field in [
        "Exhaust$ False",
        "Exhaust$ True | ActivationLimit$ 1",
        "Exhaust$ True | GameActivationLimit$ 2",
        "Exhaust$ True | Boast$ True",
        "Exhaust$ True | ActivationZone$ Hand",
    ] {
        let script = RELIC.replace("Exhaust$ True", field);
        assert!(!forge_test_blockers(&script).is_empty(), "{field}");
    }
    for other in [
        RELIC.replace("Exhaust —", ""),
        BEND.replace("Earthbend | Cost$ 2", "Mana | Produced$ G | Cost$ 2")
            .replace(" | PlayerTurn$ True | Num$ 3", ""),
    ] {
        assert!(!forge_test_blockers(&other).is_empty(), "{other}");
    }
}

// D-2704. CR 307.5, 608.2b, 702.177. A legacy ASCII keyword
// separator does not change the activation's timing or the cost.
const SAGE: &str = "Name:Test Rust Sage\nManaCost:B\nTypes:Creature Human\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl,Planeswalker.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Mill | TriggerDescription$ Text.\n\
 SVar:Mill:DB$ Mill | Defined$ You | NumCards$ 2\n\
 A:AB$ ChangeZone | Cost$ 1 B | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn,Planeswalker.YouOwn | Exhaust$ True | SorcerySpeed$ True | SubAbility$ Grow | SpellDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.\\nExhaust - {1}{B}: Text.";
const WALKER: &str = "Name:Test Rust Walker\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Rust Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const EXILE: &str = "Name:Test Rust Purge\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn exhaust_scenario(step: Step) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAGE, WALKER, BEAR, EXILE], &[]),
        2704,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let sage = sc.card(A, Zone::Battlefield, "Test Rust Sage");
    sc.cards(A, Zone::Battlefield, &["Swamp"; 4]);
    sc.cards(
        A,
        Zone::Graveyard,
        &["Test Rust Bear", "Test Rust Walker", "Forest"],
    );
    sc.card(B, Zone::Graveyard, "Test Rust Bear");
    sc.card(A, Zone::Hand, "Test Rust Purge");
    (Script::new(sc.build()), sage)
}

#[test]
fn ascii_exhaust_keeps_the_sorcery_limit_and_both_graveyard_targets() {
    let (s, id) = exhaust_scenario(Step::Upkeep);
    assert!(!can_use(&s, id, 1));
    for target in ["Test Rust Bear", "Test Rust Walker"] {
        let (mut s, id) = exhaust_scenario(Step::PrecombatMain);
        let card = s.find(A, Zone::Graveyard, target).unwrap();
        assert!(can_use(&s, id, 1));
        s.activate("Test Rust Sage");
        assert_eq!(s.options().len(), 2);
        s.target_object(card).pay().pass_all();
        assert!(s.find(A, Zone::Battlefield, target).is_some());
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        s.pass_all().keep_graveyard_order();
        assert_eq!(s.st.zones.graveyards[A.index()].len(), 4);
        assert!(!can_use(&s, id, 1));
    }
}

#[test]
fn losing_the_only_target_spends_exhaust_and_skips_the_following_counter() {
    let (mut s, id) = exhaust_scenario(Step::PrecombatMain);
    let target = s.find(A, Zone::Graveyard, "Test Rust Bear").unwrap();
    s.activate("Test Rust Sage")
        .target_object(target)
        .pay()
        .cast("Test Rust Purge")
        .target_object(target)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Zone::Exile, "Test Rust Bear").is_some());
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    assert!(!can_use(&s, id, 1));
}

#[test]
fn the_ascii_keyword_needs_the_same_explicit_price() {
    for other in [
        SAGE.replace("Exhaust - {1}{B}", "Exhaust - {2}{B}"),
        SAGE.replace("Exhaust -", "Some Exhaust -"),
        SAGE.replace("Exhaust -", "Exhaust --"),
        SAGE.replace("Cost$ 1 B", "Cost$ 1 B T"),
    ] {
        assert!(!forge_test_blockers(&other).is_empty(), "{other}");
    }
}
