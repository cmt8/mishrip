//! D-2259. Observe a final chapter triggering during the second APNAP pass.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::StackKind,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OBSERVER:&str="Name:Test Library Hall
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self,Enchantment.!token+Other+YouCtrl | Execute$ Record | TriggerDescription$ Text.
SVar:Record:DB$ Token | TokenScript$ test_page | TokenOwner$ You
T:Mode$ AbilityTriggered | ValidMode$ CounterAdded | ValidSource$ Saga.YouCtrl | ValidSpellAbility$ Triggered.LastChapter | TriggerZones$ Battlefield | Execute$ Celebrate | TriggerDescription$ Text.
SVar:Celebrate:DB$ Token | TokenScript$ test_reader | TokenOwner$ You
Oracle:Text.";
const PAGE: &str = "Name:Test Page\nManaCost:no cost\nTypes:Creature Human\nPT:1/1\nOracle:";
const READER: &str = "Name:Test Reader\nManaCost:no cost\nTypes:Creature Bird\nPT:4/4\nK:Flying\nK:Vigilance\nOracle:Flying, vigilance";
const BOOK: &str = "Name:Test Tale\nManaCost:0\nTypes:Enchantment Saga\nK:Chapter:2:Read,Finish\nSVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nSVar:Finish:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MARK: &str = "Name:Test Quill\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Enchantment | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const JUMP: &str = "Name:Test Jump\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Enchantment | CounterType$ LORE | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Interruption\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const AGAIN: &str = "Name:Test Reread\nManaCost:1\nTypes:Artifact\nS:Mode$ Panharmonicon | ValidCard$ Saga.YouCtrl | Description$ Text.\nOracle:Text.";
fn scene(book: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[OBSERVER, book, MARK, JUMP, TAKE, STOP, COPY, MIRROR, AGAIN],
            &[("test_page", PAGE), ("test_reader", READER)],
        ),
        2259,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Quill",
            "Test Quill",
            "Test Loan",
            "Test Interruption",
            "Test Mirror",
        ],
    );
    sc.card(A, Battlefield, "Test Echo");
    sc
}
fn mark(s: &mut Script, book: ObjectId) {
    s.cast("Test Quill").target_object(book).pass_all();
}
fn triggers(s: &Script, source: ObjectId) -> usize {
    s.count(|event| matches!(event,Event::Triggered{source:id,..} if *id==source))
}
fn stack_sources(s: &Script) -> Vec<ObjectId> {
    s.st.stack
        .iter()
        .map(|so| match so.kind {
            StackKind::Ability { source, .. } => source,
            _ => panic!("expected a triggered ability"),
        })
        .collect()
}
fn setup(book: &str, owner: PlayerId, n: u32) -> (Script, ObjectId, ObjectId) {
    let mut sc = scene(book);
    let watch = sc.card(A, Battlefield, "Test Library Hall");
    let tale = sc.card(owner, Battlefield, "Test Tale");
    if n > 0 {
        sc.counters(tale, CounterKind::LORE, n);
    }
    (Script::new(sc.build()), watch, tale)
}

#[test]
fn cr_603_3b_even_a_countered_chapter_triggers_the_observer() {
    let (mut s, watch, tale) = setup(BOOK, A, 0);
    let text = rules_text(s.st.card_def(watch)).join(" ");
    assert!(
        text.contains("final chapter ability of a Saga you control triggers"),
        "{text}"
    );
    mark(&mut s, tale);
    assert_eq!(stack_sources(&s), [tale]);
    assert_eq!(triggers(&s, watch), 0);
    s.pass_all();
    mark(&mut s, tale);
    // The observer is placed after the chapter in the second pass.
    assert_eq!(stack_sources(&s), [tale, watch]);
    let chapter = s.st.stack[0].id;
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        s.cast("Test Interruption")
            .target_object(chapter)
            .pass_all();
        assert!(s.find(A, Graveyard, "Test Tale").is_some());
        assert_eq!(stack_sources(s), [watch]);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 41);
        assert!(s.find(A, Battlefield, "Test Reader").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_707_10_copying_a_chapter_does_not_trigger_the_listener_again() {
    let (mut s, watch, tale) = setup(BOOK, A, 1);
    mark(&mut s, tale);
    let chapter = s.st.stack[0].id;
    s.activate("Test Echo").target_object(chapter).pass_all();
    assert_eq!(stack_sources(&s), [tale, watch, tale]);
    s.pass_all().pass_all().pass_all();
    assert_eq!(triggers(&s, watch), 1);
    assert_eq!(s.st.player(A).life, 44);
}
#[test]
fn cr_603_3d_no_legal_target_for_the_chapter_still_means_it_triggered() {
    let targeted = BOOK.replace(
        "Finish:DB$ GainLife | LifeAmount$ 2",
        "Finish:DB$ Destroy | ValidTgts$ Creature",
    );
    let (mut s, watch, tale) = setup(&targeted, A, 1);
    mark(&mut s, tale);
    assert_eq!(triggers(&s, tale), 1);
    assert_eq!(stack_sources(&s), [watch]);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Reader").is_some());
}
#[test]
fn cr_715_2e_the_sagas_current_controller_matters_at_the_trigger_event() {
    for take_first in [false, true] {
        let (mut s, watch, tale) = setup(BOOK, B, 1);
        if take_first {
            s.cast("Test Loan").target_object(tale).pass_all();
        }
        mark(&mut s, tale);
        if !take_first {
            s.cast("Test Loan").target_object(tale).pass_all();
        }
        assert_eq!(triggers(&s, watch), usize::from(take_first));
        if take_first {
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(A, Battlefield, "Test Reader").is_some(), take_first);
    }
}
#[test]
fn cr_603_2d_each_actual_additional_chapter_has_its_own_observer() {
    let mut sc = scene(BOOK);
    let watch = sc.card(A, Battlefield, "Test Library Hall");
    let tale = sc.card(A, Battlefield, "Test Tale");
    sc.counters(tale, CounterKind::LORE, 1);
    sc.card(A, Battlefield, "Test Reread");
    let mut s = Script::new(sc.build());
    mark(&mut s, tale);
    assert_eq!(triggers(&s, tale), 2);
    assert_eq!(triggers(&s, watch), 2);
    for id in [tale, watch] {
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 2);
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Trigger{source,..} if *source==id))
        );
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(stack_sources(&s), [tale, tale, watch, watch]);
}
#[test]
fn cr_702_155_skip_to_the_last_chapter() {
    let book = BOOK.replace("K:Chapter", "K:Read ahead\nK:Chapter");
    for n in [1, 2] {
        let mut sc = scene(&book);
        let watch = sc.card(A, Battlefield, "Test Library Hall");
        sc.card(A, Hand, "Test Tale");
        let mut s = Script::new(sc.build());
        s.cast("Test Tale").pass_all();
        s.pick("read ahead", |_, o| {
            *o == OptionDesc::ChosenNumber { value: n }
        });
        // The normal entry and actual chapter go in the first pass.
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Order(vec![0, 1]));
        assert_eq!(s.st.stack.len(), if n == 2 { 3 } else { 2 });
        assert_eq!(triggers(&s, watch), n as usize);
        while !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert!(s.find(A, Battlefield, "Test Page").is_some());
        assert_eq!(s.find(A, Battlefield, "Test Reader").is_some(), n == 2);
    }
}
#[test]
fn cr_702_155_a_jump_past_the_last_chapter_is_not_a_trigger_on_the_entry_turn() {
    let book = BOOK.replace("K:Chapter", "K:Read ahead\nK:Chapter");
    let mut sc = scene(&book);
    let watch = sc.card(A, Battlefield, "Test Library Hall");
    sc.cards(A, Hand, &["Test Tale", "Test Jump"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tale").pass_all();
    s.pick("read ahead", |_, o| {
        *o == OptionDesc::ChosenNumber { value: 1 }
    });
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    assert_eq!(triggers(&s, watch), 1);
    s.cast("Test Jump").target("Test Tale").pass_all();
    assert!(s.find(A, Graveyard, "Test Tale").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(triggers(&s, watch), 1);
}
#[test]
fn cr_603_6a_a_token_copy_sees_itself_but_the_original_ignores_that_token() {
    let mut sc = scene(BOOK);
    sc.card(A, Hand, "Test Library Hall");
    let mut s = Script::new(sc.build());
    s.cast("Test Library Hall").pass_all().pass_all();
    let watch = s.find(A, Battlefield, "Test Library Hall").unwrap();
    assert_eq!(triggers(&s, watch), 1);
    assert!(s.find(A, Battlefield, "Test Page").is_some());
    s.cast("Test Mirror").target_object(watch).pass_all();
    let [copy] = stack_sources(&s)[..] else {
        panic!("one entry trigger expected")
    };
    assert!(s.st.object(copy).is_token);
    assert_ne!(copy, watch);
    assert_eq!(triggers(&s, watch), 1);
}
#[test]
fn reject_broader_filters_and_other_ability_kinds() {
    let base = "Name:Test Witness\nManaCost:2\nTypes:Enchantment\nT:Mode$ AbilityTriggered | ValidMode$ CounterAdded | ValidSource$ Saga.YouCtrl | ValidSpellAbility$ Triggered.LastChapter | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    assert!(forge_test_blockers(base).is_empty());
    for (a, b) in [
        ("CounterAdded", "CounterRemoved"),
        ("Saga.YouCtrl", "Saga"),
        ("Saga.YouCtrl", "Saga.OppCtrl"),
        ("Triggered.LastChapter", "Triggered"),
        ("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
    ] {
        let bad = base.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
