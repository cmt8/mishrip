//! D-337. See docs/rules-notes/d337-mode-history.md. All scripts are invented.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Name:Test Quiet Bell\nManaCost:0\nTypes:Artifact\n\
T:Mode$ Drawn | ValidCard$ Card.YouOwn | TriggerZones$ Battlefield | Execute$ Menu | TriggerDescription$ Text.\n\
SVar:Menu:DB$ Charm | ChoiceRestriction$ ThisTurn | Choices$ One,Two\n\
SVar:One:DB$ GainLife | LifeAmount$ 2\n\
SVar:Two:DB$ GainLife | LifeAmount$ 3\nOracle:Choose one that hasn't been chosen this turn.";
const TOOL: &str = "Name:Test Quiet Bell\nManaCost:0\nTypes:Artifact\n\
A:AB$ Charm | Cost$ 1 | ChoiceRestriction$ ThisTurn | Choices$ One,Two | SpellDescription$ Text.\n\
SVar:One:DB$ GainLife | LifeAmount$ 2\n\
SVar:Two:DB$ GainLife | LifeAmount$ 3\nOracle:Choose one that hasn't been chosen this turn.";
const BOOK: &str = "Name:Test Book\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Dampen\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const BOUNCE: &str = "Name:Test Pocket\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene(bell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[bell, BOOK, COUNTER, BOUNCE], &[]),
        337,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 6]);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc
}

fn offered(s: &Script) -> Vec<u8> {
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Mode { index } => *index,
            _ => panic!("{o:?}"),
        })
        .collect()
}
fn order(s: &mut Script) {
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
}
fn activate(s: &mut Script, id: ObjectId) {
    s.pick(
        "activate",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id),
    );
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}

#[test]
fn simultaneous_triggers_reserve_modes_before_priority_and_countering_does_not_free_one() {
    let mut sc = scene(BELL);
    let bell = sc.card(A, Battlefield, "Test Quiet Bell");
    sc.cards(A, Hand, &["Test Book", "Test Book", "Test Dampen"]);
    let mut s = Script::new(sc.build());
    assert!(rules_text(s.st.card_def(bell))[0].contains("hasn't been chosen this turn"));
    s.cast("Test Book").pass_all();
    order(&mut s);
    assert_eq!(offered(&s), [0, 1]);
    s.mode(1);
    assert_eq!(offered(&s), [0]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.mode(0);
    assert_eq!(s.st.stack.len(), 2);
    let top = s.st.stack.last().unwrap().id;
    s.cast("Test Dampen")
        .target_object(top)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 23);
    s.cast("Test Book").pass_all();
    order(&mut s);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn two_instances_have_separate_choices_and_only_turn_restrictions_expire() {
    for forever in [false, true] {
        let text = if forever {
            TOOL.replace("ThisTurn", "ThisGame")
                .replace(" this turn.", ".")
        } else {
            TOOL.into()
        };
        let mut sc = scene(&text);
        let a = sc.card(A, Battlefield, "Test Quiet Bell");
        let b = sc.card(A, Battlefield, "Test Quiet Bell");
        let mut s = Script::new(sc.build());
        activate(&mut s, a);
        s.mode(0).pay();
        activate(&mut s, a);
        assert_eq!(offered(&s), [1]);
        s.mode(1).pay();
        assert!(!available(&s, a));
        activate(&mut s, b);
        assert_eq!(offered(&s), [0, 1]);
        s.mode(0).pay();
        for _ in 0..100 {
            if s.st.turn.active == B && s.who() == A {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(s.who(), A);
        assert_eq!(available(&s, a), !forever);
        activate(&mut s, b);
        assert_eq!(offered(&s), if forever { vec![1] } else { vec![0, 1] });
    }
}

#[test]
fn the_card_returns_as_a_different_object() {
    let mut sc = scene(
        &TOOL
            .replace("ThisTurn", "ThisGame")
            .replace(" this turn.", "."),
    );
    let old = sc.card(A, Battlefield, "Test Quiet Bell");
    sc.card(A, Hand, "Test Pocket");
    let mut s = Script::new(sc.build());
    activate(&mut s, old);
    s.mode(0).pay().pass_all();
    s.cast("Test Pocket").target_object(old).pass_all();
    s.cast("Test Quiet Bell").pass_all();
    let new = s.find(A, Battlefield, "Test Quiet Bell").unwrap();
    assert_ne!(old, new);
    activate(&mut s, new);
    assert_eq!(offered(&s), [0, 1]);
}

#[test]
fn unavailable_targets_are_checked_alongside_the_history() {
    let mut sc = scene(&TOOL.replace("GainLife | LifeAmount$ 3", "Destroy | ValidTgts$ Creature"));
    let a = sc.card(A, Battlefield, "Test Quiet Bell");
    let mut s = Script::new(sc.build());
    activate(&mut s, a);
    assert_eq!(offered(&s), [0]);
    s.mode(0).pay().pass_all();
    assert!(!available(&s, a));
}

#[test]
fn unsupported_histories_spells_and_counts_are_rejected() {
    for bad in [
        BELL.replace("ThisTurn", "YourLastCombat"),
        BELL.replace("ThisTurn", "ThisGame | CharmNum$ 2"),
        TOOL.replace("AB$ Charm | Cost$ 1", "SP$ Charm")
            .replace("Types:Artifact", "Types:Instant"),
        TOOL.replace("ThisTurn", "ThisTurn | MinCharmNum$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
