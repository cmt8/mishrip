//! D-2277. See docs/rules-notes/d2277-damaged-another-creature.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Reef Hunter";
const HUNTER:&str="Name:Test Reef Hunter
ManaCost:0
Types:Creature Otter
PT:2/6
A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card.Self | ValidTarget$ Permanent,Player | ReplaceWith$ Twice | Description$ Text.
SVar:Twice:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ Double
SVar:Double:ReplaceCount$DamageAmount/Twice
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | CheckSVar$ Hit | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1
SVar:Hit:Count$NumDamageThisTurn Card.Self Creature.Other
Oracle:Text.";
const FISH: &str = "Name:Test Reef Fish\nManaCost:1\nTypes:Creature Fish\nPT:1/2\nOracle:";
const WALKER: &str = "Name:Test Reef Walker\nManaCost:3\nTypes:Legendary Planeswalker Toy\nLoyalty:4\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Reef Shield\nManaCost:2\nTypes:Enchantment\nR:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Creature | Prevent$ True | Description$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Reef Escape\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reef Mimic\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/4\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DUEL: &str = "Name:Test Reef Duel\nManaCost:0\nTypes:Instant\nA:SP$ Fight | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene(turn: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HUNTER, FISH, WALKER, SHIELD, BOUNCE, COPY, DUEL], &[]),
        2277,
    );
    sc.turn(turn, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn counters(s: &Script, source: ObjectId) -> u32 {
    s.st.object(source).counters_of(CounterKind::PlusOne)
}

#[test]
fn two_departed_recipients_give_one_trigger_and_the_history_round_trips() {
    let mut sc = scene(A);
    let hunter = sc.card(A, Battlefield, NAME);
    let fish = sc.cards(B, Battlefield, &["Test Reef Fish"; 2]);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hunter)).join(" ");
    assert!(
        text.contains("dealt damage to another creature this turn"),
        "{text}"
    );
    let initial = save_json(&s.st);
    assert!(!initial.contains("damaged_another_creature"));
    let mut s = Script::new(load_json(&initial).unwrap());
    for id in fish {
        s.activate(NAME).target_object(id).pass_all();
        assert!(!s.st.still_there(id));
    }
    let saved = save_json(&s.st);
    assert!(saved.contains("damaged_another_creature"));
    let mut replay = Script::new(load_json(&saved).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(counters(g, hunter), 1);
        g.pass_all();
        assert!(!save_json(&g.st).contains("damaged_another_creature"));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn self_damage_player_damage_and_noncreature_hits_do_not_count() {
    let mut sc = scene(A);
    let hunter = sc.card(A, Battlefield, NAME);
    let walker = sc.card(B, Battlefield, "Test Reef Walker");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(hunter)
        .pass_all()
        .activate(NAME)
        .target_player(B)
        .pass_all()
        .activate(NAME)
        .target_object(walker)
        .pass_all();
    assert_eq!(s.st.object(hunter).damage_marked, 2);
    assert_eq!(s.st.player(B).life, 18);
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 2);
    s.pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn damage_on_an_opponents_turn_must_get_through() {
    for prevent in [true, false] {
        let mut sc = scene(B);
        let hunter = sc.card(A, Battlefield, NAME);
        let fish = sc.card(A, Battlefield, "Test Reef Fish");
        let shield = prevent.then(|| sc.card(B, Battlefield, "Test Reef Shield"));
        let mut s = Script::new(sc.build());
        s.pass().activate(NAME).target_object(fish).pass_all();
        if let Some(id) = shield {
            s.pick(
                "prevent",
                |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
            );
        }
        assert_eq!(s.st.still_there(fish), prevent);
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!prevent));
        if !prevent {
            s.pass_all();
            assert_eq!(counters(&s, hunter), 1);
        }
    }
}

#[test]
fn a_new_object_does_not_inherit_the_dealers_history() {
    let mut sc = scene(A);
    let hunter = sc.card(A, Battlefield, NAME);
    let fish = sc.card(B, Battlefield, "Test Reef Fish");
    sc.card(A, Hand, "Test Reef Escape");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(fish)
        .pass_all()
        .cast("Test Reef Escape")
        .target_object(hunter)
        .pass_all()
        .cast(NAME)
        .pass_all();
    let fresh = s.find(A, Battlefield, NAME).unwrap();
    assert_ne!(hunter, fresh);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(counters(g, fresh), 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn a_source_can_gain_the_ability_after_fighting() {
    let mut sc = scene(A);
    let mimic = sc.card(A, Battlefield, "Test Reef Mimic");
    let fish = sc.card(B, Battlefield, "Test Reef Fish");
    sc.cards(A, Hand, &[NAME, "Test Reef Duel"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Reef Duel")
        .target_object(mimic)
        .target_object(fish)
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast(NAME).pass_all();
        let original = g.find(A, Battlefield, NAME).unwrap();
        g.activate("Test Reef Mimic")
            .target_object(original)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(counters(g, mimic), 1);
        assert_eq!(counters(g, original), 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn reject_different_damage_scopes_and_thresholds() {
    for invalid in [
        HUNTER.replace("Creature.Other", "Creature"),
        HUNTER.replace("Card.Self Creature.Other", "Card Creature.Other"),
        HUNTER.replace("CheckSVar$ Hit", "CheckSVar$ Hit | SVarCompare$ GE2"),
        HUNTER.replace("Phase$ End of Turn", "Phase$ Upkeep"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
