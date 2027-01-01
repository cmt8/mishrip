//! D-717. See docs/rules-notes/d717-every-counter-kind.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Accumulator";
const ALL: &str = "Name:Test Accumulator\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ CounterPlayerAddedAll | ValidObject$ Permanent.inRealZoneBattlefield,Player | TriggerZones$ Battlefield | ValidSource$ You | Execute$ Burn | TriggerDescription$ Text.\n\
SVar:Burn:DB$ DealDamage | ValidTgts$ Creature.OppCtrl,Planeswalker.OppCtrl,Opponent | NumDmg$ X\nSVar:X:TriggerCount$Amount\nOracle:Text.";
const FOES: &str = "Name:Test Observer\nManaCost:1\nTypes:Artifact\n\
T:Mode$ CounterPlayerAddedAll | ValidObject$ Creature.YouDontCtrl+inRealZoneBattlefield | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
SVar:Reward:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$Amount\nOracle:Text.";
const MORE: &str = "Name:Test Cascade\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | SpellDescription$ Text.\nOracle:Proliferate.";
const BIRD: &str = "Name:Test Fledgling\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:etbCounter:P1P1:3\nOracle:Text.";
const TOXIC: &str =
    "Name:Test Viper\nManaCost:0\nTypes:Creature Snake\nPT:1/1\nK:Toxic:2\nOracle:Toxic 2";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ALL, FOES, MORE, BIRD, TOXIC], &[]),
        717,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn hits(s: &Script, src: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==src))
}
#[test]
fn all_kinds_share_a_total_per_permanent_or_player() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, NAME);
    let opp = sc.card(B, Battlefield, NAME);
    let bird = sc.card(B, Battlefield, "Test Fledgling");
    sc.counters(bird, CounterKind::PlusOne, 2);
    sc.counters(bird, CounterKind::STUN, 1);
    sc.card(A, Hand, "Test Cascade");
    let mut st = sc.build();
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    st.players[B.index()]
        .counters
        .insert(CounterKind::ENERGY, 3);
    let mut s = Script::new(st);
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        words.contains("Whenever you put one or more counters on a permanent or player")
            && words.contains("that much damage"),
        "{words}"
    );
    s.cast("Test Cascade")
        .pass_all()
        .respond(Response::Pick(vec![0, 1]));
    assert_eq!((hits(&s, src), hits(&s, opp)), (2, 0));
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Order(vec![0, 1]))
            .target_player(B)
            .target_player(B);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 38);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 36);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_122_6a_entrant_controller_supplies_the_counters() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, NAME);
    let opp = sc.card(B, Battlefield, NAME);
    sc.card(A, Hand, "Test Fledgling");
    let mut s = Script::new(sc.build());
    s.cast("Test Fledgling").pass_all();
    assert_eq!((hits(&s, src), hits(&s, opp)), (1, 0));
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 37);
}
#[test]
fn simultaneous_toxic_placements_trigger_once_for_the_sum() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Test Viper"; 2]);
    let mut s = Script::new(sc.build());
    while s.kind() == ChoiceKind::Priority {
        s.pass();
    }
    for _ in 0..2 {
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        s.respond(Response::Pick(vec![0]));
    }
    for _ in 0..20 {
        if hits(&s, src) > 0 {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(hits(&s, src), 1);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 4);
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 34);
}
#[test]
fn creature_filter_ignores_my_creatures_and_opposing_players() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, "Test Observer");
    for p in [A, B] {
        let bird = sc.card(p, Battlefield, "Test Fledgling");
        sc.counters(bird, CounterKind::PlusOne, 1);
        sc.counters(bird, CounterKind::STUN, 1);
    }
    sc.card(A, Hand, "Test Cascade");
    let mut st = sc.build();
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    let mut s = Script::new(st);
    s.cast("Test Cascade")
        .pass_all()
        .respond(Response::Pick(vec![0, 1, 2]))
        .pass_all();
    assert_eq!(hits(&s, src), 1);
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn unsupported_placers_zones_and_narrower_counts_stay_blocked() {
    for bad in [
        ALL.replace("ValidSource$ You", "ValidSource$ Opponent"),
        ALL.replace("inRealZoneBattlefield", "inZoneGraveyard"),
        ALL.replace("Execute$ Burn", "CounterType$ P1P1 | Execute$ Burn"),
        ALL.replace("ValidObject$", "ValidObjectToSource$"),
        FOES.replace("inRealZoneBattlefield", "inRealZoneExile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
