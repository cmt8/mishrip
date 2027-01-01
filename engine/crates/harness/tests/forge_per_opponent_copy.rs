//! D-2433. CR 115.7, 608.2b,f, 701.7a and 707.2.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SPELL: &str = "Test Frost Echo";
const ECHO: &str = "Name:Test Frost Echo\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ N | TargetsForEachPlayer$ True | SpellDescription$ Text.\n\
SVar:N:PlayerCountOpponents$Amount\nOracle:For each opponent, choose up to one target creature they control to copy.";
const CAT: &str = "Name:Test Frost Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Frost Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Frost Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\n\
SVar:Life:DB$ GainLife | Defined$ You | LifeAmount$ 2\nOracle:Text.";
const TAKE: &str = "Name:Test Frost Grip\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Frost Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const EXTRA: &str = "Name:Test Frost Crystal\nManaCost:3\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Add | Description$ Text.\n\
SVar:Add:DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ frost_stone\nOracle:Text.";
const STONE: (&str, &str) = (
    "frost_stone",
    "Name:Test Frost Stone\nManaCost:no cost\nTypes:Artifact\nOracle:",
);

const DOUBLE: &str = "Name:Test Frost Twins\nManaCost:2\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const PAIR: &str = "Name:Test Frost Sequence\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ CopyPermanent | ValidTgts$ Creature\nOracle:Text.";
fn scene() -> Scenario {
    let power = EXTRA
        .replace("Frost Crystal", "Frost Powder")
        .replace("Card.YouCtrl", "Creature.YouCtrl+powerGE2");
    let each = EXTRA
        .replace("Frost Crystal", "Frost Cluster")
        .replace(" | Amount$ 1", "");
    assert!(forge_test_blockers(ECHO).is_empty());
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[
                ECHO, CAT, FOX, BIRD, TAKE, COPY, EXTRA, DOUBLE, PAIR, &power, &each,
            ],
            &[STONE],
        ),
        2433,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, SPELL);
    sc
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn the_legal_models_create_one_batch_using_only_copiable_values() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Frost Crystal");
    let first = sc.card(B, Battlefield, "Test Frost Cat");
    sc.counters(first, CounterKind::PlusOne, 2);
    let second = sc.card(D, Battlefield, "Test Frost Bird");
    sc.card(C, Battlefield, "Test Frost Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.to_lowercase().contains("for each opponent")
            && text.contains("up to one target creature that player controls"),
        "{text}"
    );
    s.cast(SPELL);
    assert_eq!(s.options(), &[target(first)]);
    s.target_object(first).respond(Response::Pick(vec![]));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.target_object(second).pass_all();
    let cat = s.find(A, Battlefield, "Test Frost Cat").unwrap();
    assert!(s.st.object(cat).is_token);
    assert_eq!(chars(&s.st, cat).power, Some(2));
    assert!(s.find(A, Battlefield, "Test Frost Bird").is_some());
    assert!(s.find(A, Battlefield, "Test Frost Fox").is_none());
    assert!(s.find(A, Battlefield, "Test Frost Stone").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { controller: A, .. })),
        3
    );
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn changing_to_another_opponent_invalidates_only_that_creature() {
    for other in [false, true] {
        let mut sc = scene();
        let first = sc.card(B, Battlefield, "Test Frost Cat");
        let second = sc.card(C, Battlefield, "Test Frost Fox");
        sc.card(C, Hand, "Test Frost Grip");
        let mut s = Script::new(sc.build());
        s.cast(SPELL).target_object(first);
        if other {
            s.target_object(second);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass()
            .pass()
            .cast("Test Frost Grip")
            .target_object(first)
            .pass_all()
            .pass_all();
        assert!(s.find(A, Battlefield, "Test Frost Cat").is_none());
        assert_eq!(s.find(A, Battlefield, "Test Frost Fox").is_some(), other);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!other)
        );
    }
}
#[test]
fn a_copied_spell_retains_skipped_seats_when_choosing_new_targets() {
    let mut sc = scene();
    let wrong = sc.card(B, Battlefield, "Test Frost Fox");
    let first = sc.card(D, Battlefield, "Test Frost Cat");
    let alt = sc.card(D, Battlefield, "Test Frost Fox");
    sc.card(A, Hand, "Test Frost Mirror");
    let mut s = Script::new(sc.build());
    s.cast(SPELL)
        .respond(Response::Pick(vec![]))
        .target_object(first);
    let original = s.st.stack[0].id;
    s.cast("Test Frost Mirror")
        .target_object(original)
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    assert!(!s.options().contains(&target(wrong)));
    s.target_object(alt).pass_all().pass_all();
    assert!(s.find(A, Battlefield, "Test Frost Cat").is_some());
    assert!(s.find(A, Battlefield, "Test Frost Fox").is_some());
}
#[test]
fn skipping_every_target_creates_nothing_without_fizzling() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Frost Cat");
    let mut s = Script::new(sc.build());
    s.cast(SPELL).respond(Response::Pick(vec![])).pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { .. } | Event::Fizzled { .. })),
        0
    );
}
#[test]
fn unsupported_group_shapes_stay_blocked() {
    for (old, new) in [
        ("Creature.OppCtrl", "Creature.YouCtrl"),
        ("TargetMin$ 0", "TargetMin$ N"),
        ("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
    ] {
        assert!(
            !forge_test_blockers(&ECHO.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
#[test]
fn the_creator_orders_modifiers_even_when_only_a_later_model_matches() {
    for extra_first in [false, true] {
        let mut sc = scene();
        let fixed = sc.card(A, Battlefield, "Test Frost Powder");
        let twice = sc.card(A, Battlefield, "Test Frost Twins");
        let small = sc.card(B, Battlefield, "Test Frost Fox");
        let large = sc.card(C, Battlefield, "Test Frost Cat");
        let mut s = Script::new(sc.build());
        s.cast(SPELL)
            .target_object(small)
            .target_object(large)
            .pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseReplacement));
        assert_eq!(s.options().len(), 2);
        let pick = if extra_first { fixed } else { twice };
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            "replacement",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==pick),
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
        for source in [fixed, twice] {
            assert_eq!(
                s.count(|e| matches!(e,Event::Replaced{source:id} if *id==source)),
                1
            );
        }
        let count = |name: &str| {
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token && s.name(id) == name)
                .count()
        };
        assert_eq!(count("Test Frost Fox"), 2);
        assert_eq!(count("Test Frost Cat"), 2);
        assert_eq!(count("Test Frost Stone"), if extra_first { 2 } else { 1 });
    }
}
#[test]
fn a_proportional_replacement_counts_every_copied_model() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Frost Cluster");
    let first = sc.card(B, Battlefield, "Test Frost Fox");
    let second = sc.card(C, Battlefield, "Test Frost Cat");
    let mut s = Script::new(sc.build());
    s.cast(SPELL)
        .target_object(first)
        .target_object(second)
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { controller: A, .. })),
        4
    );
}
#[test]
fn separate_instructions_on_one_source_receive_their_own_fixed_additions() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Frost Crystal");
    sc.card(A, Hand, "Test Frost Sequence");
    let first = sc.card(B, Battlefield, "Test Frost Fox");
    let second = sc.card(C, Battlefield, "Test Frost Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Sequence")
        .target_object(first)
        .target_object(second)
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { controller: A, .. })),
        4
    );
}
