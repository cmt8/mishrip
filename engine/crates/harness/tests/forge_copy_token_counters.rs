//! D-2610. Counter placement on the entering token copy is not a copiable value.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAKE: &str = "Name:Test Mirror Stream\nManaCost:no cost\nTypes:Land\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Enter\n\
 SVar:Enter:DB$ Tap | Defined$ Self | ETB$ True\n\
 A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\n\
 A:AB$ CopyPermanent | Cost$ U T Sac<1/CARDNAME> | ValidTgts$ Creature.YouCtrl | WithCountersType$ P1P1 | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Copy target creature you control, except the copy starts with a bonus counter.";
const COPY: &str = "Name:Test Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BIG: &str = "Name:Test Double Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | WithCountersType$ P1P1 | WithCountersAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const MOTH: &str =
    "Name:Test Moth\nManaCost:U\nTypes:Creature Insect\nPT:0/0\nK:etbCounter:P1P1:2\nOracle:Text.";
const DOUBLE: &str = "Name:Test Twins\nManaCost:0\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const LOCK: &str = "Name:Test Freeze\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Swat\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[LAKE, COPY, BIG, FOX, MOTH, DOUBLE, LOCK, STEAL, KILL],
            &[],
        ),
        2610,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Island", "Test Mirror Stream"]);
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn count(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
fn activate(s: &mut Script, id: ObjectId) {
    s.tap("Island", ManaType::Blue)
        .activate("Test Mirror Stream")
        .target_object(id)
        .pay();
    assert!(s.find(A, Graveyard, "Test Mirror Stream").is_some());
}
#[test]
fn copied_entry_and_extra_counters_apply_before_state_checks_only_to_the_first_copy() {
    let mut sc = setup(Step::PrecombatMain);
    let moth = sc.card(A, Battlefield, "Test Moth");
    sc.counters(moth, CounterKind::PlusOne, 7);
    sc.tapped(moth);
    sc.card(A, Hand, "Test Mirror");
    let mut s = Script::new(sc.build());
    let lake = s.find(A, Battlefield, "Test Mirror Stream").unwrap();
    let text = rules_text(s.st.card_def(lake)).join(" ").to_lowercase();
    assert!(
        text.contains("target creature you control")
            && text.contains("additional +1/+1 counter")
            && text.contains("sorcery"),
        "{text}"
    );
    activate(&mut s, moth);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        let copy = tokens(g)[0];
        assert_eq!(count(g, copy), 3);
        assert_eq!(count(g, moth), 7);
        assert!(!g.st.object(copy).tapped);
        g.cast("Test Mirror").target_object(copy).pass_all();
        let next = tokens(g).into_iter().find(|&id| id != copy).unwrap();
        assert_eq!(count(g, next), 2);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn each_copy_gets_the_entry_bonus_unless_counters_are_prohibited() {
    for banned in [true, false] {
        let mut sc = setup(Step::PrecombatMain);
        let fox = sc.card(B, Battlefield, "Test Fox");
        sc.card(A, Battlefield, "Test Twins");
        sc.card(A, Hand, "Test Double Mirror");
        if banned {
            sc.card(B, Battlefield, "Test Freeze");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Double Mirror").target_object(fox).pass_all();
        let copies = tokens(&s);
        assert_eq!(copies.len(), 2);
        for copy in copies {
            assert_eq!(count(&s, copy), if banned { 0 } else { 2 });
        }
        assert_eq!(count(&s, fox), 0);
    }
}
#[test]
fn losing_the_target_or_control_does_not_refund_the_sacrifice() {
    for reply in ["Test Borrow", "Test Swat"] {
        let mut sc = setup(Step::PrecombatMain);
        let fox = sc.card(A, Battlefield, "Test Fox");
        sc.card(B, Hand, reply);
        let mut s = Script::new(sc.build());
        activate(&mut s, fox);
        s.pass()
            .cast(reply)
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert!(s.st.stack.is_empty() && tokens(&s).is_empty());
        assert!(s.find(A, Graveyard, "Test Mirror Stream").is_some());
    }
}
#[test]
fn activation_is_sorcery_speed_and_requires_a_legal_creature() {
    for (step, player) in [(Step::BeginningOfCombat, A), (Step::PrecombatMain, B)] {
        let mut sc = setup(step);
        sc.card(player, Battlefield, "Test Fox");
        let mut s = Script::new(sc.build());
        s.tap("Island", ManaType::Blue);
        assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    }
}
#[test]
fn malformed_counts_and_unsupported_copies_are_rejected() {
    for bad in [
        BIG.replace("WithCountersAmount$ 2", "WithCountersAmount$ 0"),
        BIG.replace("WithCountersAmount$ 2", "WithCountersAmount$ X"),
        BIG.replace("WithCountersType$ P1P1 | ", ""),
        BIG.replace("WithCountersType$ P1P1", "WithCountersType$ P1P1,P1P1"),
        BIG.replace(
            "WithCountersAmount$ 2",
            "WithCountersAmount$ 2 | NumCopies$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
