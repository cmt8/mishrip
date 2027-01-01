//! D-1303. A promised sacrifice count reduces only the generic price.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Chime Beast";
const SPELL:&str="Name:Test Chime Beast
ManaCost:2 B
Types:Creature Beast
PT:3/3
A:SP$ PermanentCreature | Cost$ 2 B Sac<X/Permanent.nonLand/nonland permanent> | AdditionalDesc$ Text.
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Relative$ True
SVar:X:Count$xPaid
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Chime | TriggerDescription$ Text.
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Chime | Secondary$ True | TriggerDescription$ Text.
SVar:Chime:DB$ PutCounter | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Times
SVar:Times:DB$ Repeat | MaxRepeat$ C | RepeatSubAbility$ Round
SVar:Round:DB$ GenericChoice | Defined$ Opponent | TempRemember$ Chooser | Choices$ Drop,Break | FallbackAbility$ Lose
SVar:Drop:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 2 | UnlessCost$ Discard<1/Card> | UnlessPayer$ Remembered
SVar:Break:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 2 | UnlessCost$ Sac<1/Permanent.nonLand/nonland permanent> | UnlessPayer$ Remembered
SVar:Lose:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 2
SVar:C:Count$CardCounters.CHARGE
Oracle:Text.";
const ITEM: &str = "Name:Test Crumb\nManaCost:0\nTypes:Artifact\nOracle:";
const TAX: &str = "Name:Test Barrier\nManaCost:1\nTypes:Artifact\nS:Mode$ RaiseCost | Type$ Spell | Activator$ Opponent | Amount$ 1\nOracle:Text.";
const KILL: &str = "Name:Test Wipe\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, ITEM, TAX, KILL], &[]),
        1303,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn cast_scene(n: usize, swamps: usize) -> Scenario {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Test Crumb"; n]);
    sc.cards(A, Battlefield, &vec!["Swamp"; swamps]);
    sc
}
fn counts(s: &Script) -> Vec<u32> {
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Decline => 0,
            OptionDesc::PayCost { cost } => cost.sacrifice.as_ref().unwrap().count,
            _ => panic!("{o:?}"),
        })
        .collect()
}
#[test]
fn a_nonland_sacrifice_can_enable_the_cast_but_cannot_pay_black() {
    let mut sc = cast_scene(3, 0);
    sc.card(A, Battlefield, "Forest");
    assert!(!Script::new(sc.build()).can_cast(NAME));
    let mut sc = cast_scene(2, 1);
    sc.card(B, Battlefield, "Test Barrier");
    assert!(!Script::new(sc.build()).can_cast(NAME));
    let mut sc = cast_scene(3, 1);
    sc.card(B, Battlefield, "Test Barrier");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(counts(&s), [3]);
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0, 1, 2]));
    assert_eq!(s.st.stack[0].x, 0);
    assert!(s.find(A, Battlefield, "Test Crumb").is_none());
    assert!(s.find(B, Battlefield, "Test Barrier").is_some());
}
#[test]
fn more_than_the_price_is_legal_and_the_sacrifice_choice_survives_a_save() {
    let mut s = Script::new(cast_scene(3, 1).build());
    let desc = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        desc.contains("nonland permanents") && desc.contains("each charge counter"),
        "{desc}"
    );
    s.cast(NAME);
    assert_eq!(counts(&s), [2, 3]);
    s.respond(Response::Pick(vec![1])).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1, 2]))
            .keep_graveyard_order()
            .pass_all()
            .pass_all();
        assert!(g.find(A, Battlefield, NAME).is_some());
        assert_eq!((g.st.player(B).life, g.st.player(C).life), (38, 38));
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_is_legal_and_opponents_choose_separate_payments() {
    let mut sc = cast_scene(1, 3);
    let b = sc.card(B, Hand, "Forest");
    let c = sc.card(C, Battlefield, "Test Crumb");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(counts(&s), [0, 1]);
    s.respond(Response::Pick(vec![0]))
        .pay()
        .pass_all()
        .pass_all();
    for (p, card) in [(B, b), (C, c)] {
        assert_eq!(s.who(), p);
        assert_eq!(
            s.kind(),
            ChoiceKind::PayOrLose {
                life: 2,
                remaining: 1
            }
        );
        s.pick("pay", |_, o| *o == OptionDesc::Card { card });
    }
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (40, 40));
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert!(s.find(C, Graveyard, "Test Crumb").is_some());
    assert!(s.find(A, Battlefield, "Test Crumb").is_some());
}
fn attack(s: &mut Script, id: ObjectId) {
    for _ in 0..18 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: id,
                    defender: B,
                }
            });
            return;
        }
        s.pass();
    }
    panic!("no attackers");
}
#[test]
fn repeat_count_is_fixed_after_placement_or_uses_last_known_counters() {
    for remove in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, NAME);
        sc.counters(id, CounterKind::CHARGE, 2);
        sc.card(A, Hand, "Test Wipe");
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        if remove {
            s.cast("Test Wipe").target_object(id).pay().pass_all();
        }
        s.pass_all();
        let life = if remove { 36 } else { 34 };
        assert_eq!((s.st.player(B).life, s.st.player(C).life), (life, life));
    }
}
#[test]
fn reject_mismatched_prices_counter_counts_and_choices() {
    for bad in [
        SPELL.replace("Relative$ True", "Relative$ False"),
        SPELL.replace("Cost$ 2 B", "Cost$ 1 B"),
        SPELL.replace("Sac<X/Permanent.nonLand", "Sac<X/Creature"),
        SPELL.replace("Amount$ X", "Amount$ 1"),
        SPELL.replace("Count$CardCounters.CHARGE", "Count$CardCounters.OIL"),
        SPELL.replace("Choices$ Drop,Break", "Choices$ Drop,Drop"),
        SPELL.replace("UnlessPayer$ Remembered", "UnlessPayer$ You"),
        SPELL.replace("CounterNum$ 1", "CounterNum$ 3"),
        SPELL.replace("MaxRepeat$ C", "MaxRepeat$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
