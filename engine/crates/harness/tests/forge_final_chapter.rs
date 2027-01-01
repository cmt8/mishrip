//! D-1703. See docs/rules-notes/d1703-final-chapter-resolution.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const TALE: &str = "Name:Test Brass Tale\nManaCost:2 G W\nTypes:Enchantment Saga\n\
K:Chapter:2:Read,Read\n\
SVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LISTENER: &str = "Name:Test Patient Reader\nManaCost:1\nTypes:Creature Human\nPT:1/2\n\
T:Mode$ AbilityResolves | ValidSource$ Saga.YouCtrl | ValidSpellAbility$ Triggered.LastChapter | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ LoseLife | Defined$ Opponent | LifeAmount$ Pages | SubAbility$ Heal\n\
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ Pages\n\
SVar:Pages:TriggeredSpellAbility$CardManaCost\nOracle:Text.";
const MARK: &str = "Name:Test Page Mark\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | ValidTgts$ Enchantment | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BORROW: &str = "Name:Test Stolen Tale\nManaCost:0\nTypes:Instant\n\
A:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Wet Ink\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Dry Quill\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Second Voice\nManaCost:1\nTypes:Artifact\n\
A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn scene(tale: &str, listener: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[tale, listener, MARK, REMOVE, STOP, ECHO, BORROW], &[]),
        1703,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Page Mark",
            "Test Page Mark",
            "Test Wet Ink",
            "Test Dry Quill",
            "Test Stolen Tale",
        ],
    );
    sc.card(A, Battlefield, "Test Second Voice");
    sc
}

fn setup(listener: &str, owner: PlayerId, lore: u32) -> (Script, ObjectId) {
    let mut sc = scene(TALE, listener);
    sc.card(A, Battlefield, "Test Patient Reader");
    let id = sc.card(owner, Battlefield, "Test Brass Tale");
    if lore > 0 {
        sc.counters(id, CounterKind::LORE, lore);
    }
    (Script::new(sc.build()), id)
}

fn mark(s: &mut Script, id: ObjectId) -> ObjectId {
    s.cast("Test Page Mark").target_object(id).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.st.stack[0].id
}

fn life(s: &Script) -> [i32; 3] {
    [A, B, C].map(|p| s.st.player(p).life)
}

#[test]
fn cr_608_2p_only_the_final_chapter_and_only_when_it_finishes() {
    let (mut s, id) = setup(LISTENER, A, 0);
    let listener = s.find(A, Battlefield, "Test Patient Reader").unwrap();
    let text = rules_text(s.st.card_def(listener)).join(" ");
    assert!(
        text.contains("final chapter ability of a Saga you control resolves")
            && text.contains("mana value"),
        "{text}"
    );
    mark(&mut s, id);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(life(&s), [41, 40, 40]);
    mark(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Graveyard, "Test Brass Tale").is_some());
    assert_eq!(life(&s), [42, 40, 40]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(life(&s), [46, 36, 36]);
}

#[test]
fn departed_saga_uses_its_last_controller_and_mana_value() {
    for p in [A, B] {
        let (mut s, id) = setup(LISTENER, p, 1);
        mark(&mut s, id);
        s.cast("Test Wet Ink").target_object(id).pay().pass_all();
        assert!(s.find(p, Graveyard, "Test Brass Tale").is_some());
        s.pass_all();
        if p == A {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(life(&s), [45, 36, 36]);
        } else {
            assert!(s.st.stack.is_empty());
            assert_eq!(life(&s), [40, 41, 40]);
        }
    }
}

#[test]
fn countered_chapter_does_not_resolve() {
    let (mut s, id) = setup(LISTENER, A, 1);
    let trigger = mark(&mut s, id);
    s.cast("Test Dry Quill")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Brass Tale").is_some());
    assert_eq!(life(&s), [40; 3]);
}

#[test]
fn cr_707_10b_copy_keeps_its_source_and_can_consume_the_turn_limit() {
    for limit in [false, true] {
        let listener = if limit {
            LISTENER.replace(
                "Triggered.LastChapter",
                "Ability.LastChapter | ActivationLimit$ 1",
            )
        } else {
            LISTENER.into()
        };
        let (mut s, id) = setup(&listener, A, 1);
        let trigger = mark(&mut s, id);
        s.activate("Test Second Voice")
            .target_object(trigger)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(life(&s), [45, 36, 36]);
        s.pass_all();
        assert!(s.find(A, Graveyard, "Test Brass Tale").is_some());
        if limit {
            assert!(s.st.stack.is_empty());
            assert_eq!(life(&s), [46, 36, 36]);
        } else {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(life(&s), [50, 32, 32]);
        }
    }
}

#[test]
fn require_the_exact_source_and_ability_scope() {
    assert!(forge_test_blockers(LISTENER).is_empty());
    for (from, to) in [
        ("Saga.YouCtrl", "Saga"),
        ("Saga.YouCtrl", "Saga.OppCtrl"),
        ("Triggered.LastChapter", "Triggered"),
        ("Triggered.LastChapter", "Activated.LastChapter"),
        ("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        (
            "TriggeredSpellAbility$CardManaCost",
            "TriggeredSpellAbility$CardManaCostLKI",
        ),
        ("AbilityResolves", "SpellCast"),
    ] {
        assert!(
            !forge_test_blockers(&LISTENER.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
#[test]
fn chapter_can_put_the_observer_on_the_battlefield_in_time() {
    let tale=TALE.replace("Read,Read","Read,Find").replace("Oracle:Text.",
        "SVar:Find:DB$ DigUntil | Valid$ Creature | FoundDestination$ Battlefield | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True | SpellDescription$ Text.\nOracle:I — Gain 1 life.\\nII — Reveal cards from your library until you reveal a creature card. Put that card onto the battlefield and the rest on the bottom in random order.");
    let mut sc = scene(&tale, LISTENER);
    sc.card(A, Library, "Test Patient Reader");
    let id = sc.card(A, Battlefield, "Test Brass Tale");
    sc.counters(id, CounterKind::LORE, 1);
    let mut s = Script::new(sc.build());
    mark(&mut s, id);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Patient Reader").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(life(&s), [44, 36, 36]);
}

#[test]
fn a_final_chapter_can_find_the_next_saga() {
    let listener = "Name:Test Patient Reader\nManaCost:2\nTypes:Creature Bird\nPT:2/3\n\
T:Mode$ AbilityResolves | ValidSource$ Saga.YouCtrl | ValidSpellAbility$ Ability.LastChapter | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ Find | TriggerDescription$ Text.\n\
SVar:Find:DB$ DigUntil | Valid$ Saga | FoundDestination$ Battlefield | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True\nOracle:Whenever a Saga you control finishes resolving its final chapter ability, reveal cards from your library until you reveal a Saga card. Put it onto the battlefield and the rest on the bottom in random order. This ability triggers only once each turn.";
    let mut sc = scene(TALE, listener);
    sc.card(A, Battlefield, "Test Patient Reader");
    sc.card(A, Library, "Test Brass Tale");
    let id = sc.card(A, Battlefield, "Test Brass Tale");
    sc.counters(id, CounterKind::LORE, 1);
    let mut s = Script::new(sc.build());
    mark(&mut s, id);
    s.pass_all().pass_all();
    let next = s.find(A, Battlefield, "Test Brass Tale").unwrap();
    assert_ne!(next, id);
    assert_eq!(s.st.object(next).counters_of(CounterKind::LORE), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(life(&s), [42, 40, 40]);
}
#[test]
fn the_controller_of_the_saga_can_change_while_the_chapter_is_pending() {
    let (mut s, id) = setup(LISTENER, B, 1);
    mark(&mut s, id);
    s.cast("Test Stolen Tale")
        .target_object(id)
        .pay()
        .pass_all();
    s.pass_all();
    assert_eq!(life(&s), [40, 41, 40]); // B still controls the chapter.
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(life(&s), [44, 37, 36]);
}

#[test]
fn a_final_chapter_that_loses_its_only_target_does_not_resolve() {
    let tale = TALE.replace("Read,Read", "Read,Erase").replace(
        "Oracle:Text.",
        "SVar:Erase:DB$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.",
    );
    let mut sc = scene(&tale, LISTENER);
    sc.card(A, Battlefield, "Test Patient Reader");
    let id = sc.card(A, Battlefield, "Test Brass Tale");
    sc.counters(id, CounterKind::LORE, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Page Mark").target_object(id).pay().pass_all();
    s.target_object(id);
    s.cast("Test Wet Ink").target_object(id).pay().pass_all();
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(life(&s), [40; 3]);
}
