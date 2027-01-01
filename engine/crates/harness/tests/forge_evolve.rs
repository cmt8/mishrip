//! D-391. CR 603.4, 702.100. See docs/rules-notes/d391-evolve.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Brook Moth";
const MOTH: &str =
    "Name:Test Brook Moth\nManaCost:0\nTypes:Creature Insect\nPT:2/2\nK:Evolve\nOracle:Evolve";
const VISITOR: &str = "Test Swift Visitor";
const SEND: &str = "Name:Test Breeze\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Trade\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -2 | NumDef$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Bud\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | NumDef$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RAISE: &str = "Name:Test Renewal\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Return all creatures under their owners' control.";
const GRANT: &str = "Name:Test Study\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Evolve | Description$ Text.\nOracle:Creatures you control have evolve.";

fn scene(source: &str, pt: &str) -> Scenario {
    let entrant =
        format!("Name:{VISITOR}\nManaCost:0\nTypes:Creature Bird\nPT:{pt}\nK:Flash\nOracle:Flash");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, &entrant, SEND, TRADE, GROW, RAISE, GRANT], &[]),
        391,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn cast(pt: &str, owner: PlayerId) -> (Script, ObjectId) {
    let mut sc = scene(MOTH, pt);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(owner, Hand, VISITOR);
    sc.cards(A, Hand, &["Test Bud", "Test Trade", "Test Breeze"]);
    let mut s = Script::new(sc.build());
    if owner == B {
        s.pass();
    }
    s.cast(VISITOR).pay().pass_all();
    (s, id)
}
fn count(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}

#[test]
fn cr_702_100a_compare_like_characteristics_and_only_your_entrant() {
    for (pt, owner, hit) in [
        ("3/1", A, true),
        ("1/3", A, true),
        ("3/3", A, true),
        ("2/2", A, false),
        ("1/2", A, false),
        ("3/3", B, false),
    ] {
        let (mut s, id) = cast(pt, owner);
        assert!(rules_text(s.st.card_def(id)).join(" ").contains("Evolve"));
        assert_eq!(s.st.stack.len(), usize::from(hit));
        if hit {
            s.pass_all();
        }
        assert_eq!(count(&s, id), u32::from(hit));
    }
}

#[test]
fn cr_603_4_a_different_characteristic_can_succeed_on_resolution() {
    for swap in [false, true] {
        let (mut s, id) = cast("3/1", A);
        if swap {
            s.cast("Test Trade").target(VISITOR);
        } else {
            s.cast("Test Bud").target_object(id);
        }
        s.pay().pass_all().pass_all();
        assert_eq!(count(&s, id), u32::from(swap));
    }
}

#[test]
fn cr_608_2h_departed_entrant_uses_last_known_characteristics() {
    for changed in [false, true] {
        let (mut s, id) = cast("3/2", A);
        if changed {
            s.cast("Test Bud").target_object(id).pay().pass_all();
        }
        s.cast("Test Breeze")
            .target(VISITOR)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.find(A, Hand, VISITOR).is_some());
        assert_eq!(count(&s, id), u32::from(!changed));
    }
}

#[test]
fn cr_702_100d_printed_and_granted_instances_recheck_after_the_first_counter() {
    for (pt, n) in [("3/3", 1), ("4/3", 2)] {
        let mut sc = scene(MOTH, pt);
        sc.card(A, Battlefield, "Test Study");
        let id = sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, VISITOR);
        let mut s = Script::new(sc.build());
        s.cast(VISITOR).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Order(vec![1, 0])).pass_all();
        assert_eq!(count(&s, id), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            assert_eq!(count(game, id), n);
            assert_eq!(chars(&game.st, id).toughness, Some(2 + n as i32));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_603_6a_simultaneous_entrants_see_each_other() {
    let mut sc = scene(MOTH, "3/4");
    sc.cards(A, Graveyard, &[NAME, VISITOR]);
    sc.card(A, Hand, "Test Renewal");
    let mut s = Script::new(sc.build());
    s.cast("Test Renewal").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(count(&s, s.find(A, Battlefield, NAME).unwrap()), 1);
}

#[test]
fn cr_702_100c_noncreature_source_never_passes_the_comparison() {
    let artifact = MOTH.replace("Types:Creature Insect\nPT:2/2", "Types:Artifact");
    let mut sc = scene(&artifact, "8/9");
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, VISITOR);
    let mut s = Script::new(sc.build());
    s.cast(VISITOR).pay().pass_all();
    assert!(s.st.stack.is_empty());
}

const CHECK: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | Condition$ Evolve | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\nSVar:Gift:DB$ GainLife | LifeAmount$ 3";
#[test]
fn a_separate_intervening_size_check_preserves_its_instructions() {
    let source = MOTH
        .replace("K:Evolve", CHECK)
        .replace("Oracle:Evolve", "Oracle:Text.");
    let mut sc = scene(&source, "1/4");
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, VISITOR);
    let mut s = Script::new(sc.build());
    s.cast(VISITOR).pay().pass_all().pass_all();
    assert_eq!(count(&s, id), 0);
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn unsupported_variants_and_other_evolution_watchers_remain_blocked() {
    for bad in [MOTH.replace("K:Evolve","K:Evolve:2"), MOTH.replace("K:Evolve",&CHECK.replace("Creature.YouCtrl+Other","Artifact.YouCtrl")),
        MOTH.replace("K:Evolve","K:Evolve\nT:Mode$ Evolved | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Draw\nSVar:Draw:DB$ Draw")] {
        assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
    }
}
