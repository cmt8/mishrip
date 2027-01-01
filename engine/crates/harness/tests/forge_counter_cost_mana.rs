//! D-993. See docs/rules-notes/d993-counter-cost-mana.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    mana::ManaType::Blue, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Frost Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\n\
 A:AB$ Mana | Cost$ AddCounter<1/M0M1> | Produced$ U | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Frost Lock\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | AffectedZone$ Battlefield | ValidCard$ Creature.inZoneBattlefield,Artifact.inZoneBattlefield | Description$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Frost Glint\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Frost Mirror\nManaCost:U U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Frost Bell\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ CounterAddedOnce | CounterType$ M0M1 | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const DOUBLE: &str = "Name:Test Frost Crystal\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Each | Description$ Text.\n\
 SVar:Each:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn game() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, LOCK, ONE, TWO, WATCH, DOUBLE], &[]),
        993,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    let crab = sc.card(A, Battlefield, "Test Frost Crab");
    sc.sick(crab);
    sc.cards(A, Hand, &["Test Frost Glint", "Test Frost Mirror"]);
    (sc, crab)
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}
#[test]
fn the_cost_is_paid_before_mana_and_is_independent_of_tapping() {
    let (mut sc, crab) = game();
    sc.tapped(crab);
    sc.card(A, Battlefield, "Test Frost Crystal");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(crab)).join(" ");
    assert!(
        text.contains("-0/-1 counter") && text.contains("once each turn"),
        "{text}"
    );
    assert!(s.can_cast("Test Frost Glint"));
    assert!(!s.can_cast("Test Frost Mirror"));
    s.tap("Test Frost Crab", Blue);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
    assert!(s.st.stack.is_empty());
    assert_eq!(chars(&s.st, crab).toughness, Some(2));
    assert!(!available(&s, crab));
    let payment = s
        .events
        .iter()
        .position(|e| matches!(e,Event::CountersPut{object,n:1,..} if *object==crab))
        .unwrap();
    let mana = s
        .events
        .iter()
        .position(|e| matches!(e,Event::ManaAdded{source:Some(id),..} if *id==crab))
        .unwrap();
    assert!(payment < mana);
    for _ in 0..64 {
        if s.who() == A && s.st.turn.active == B && s.kind() == ChoiceKind::Priority {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            k => panic!("{k:?}"),
        }
    }
    assert_eq!(s.st.turn.active, B);
    s.tap("Test Frost Crab", Blue);
    assert_eq!(chars(&s.st, crab).toughness, Some(1));
}
#[test]
fn lethal_payment_still_finishes_casting_and_replays() {
    let (mut sc, crab) = game();
    sc.counters(crab, C::stat(true, 0, 1).unwrap(), 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Glint");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Test Frost Crab", Blue);
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.find(A, Graveyard, "Test Frost Crab").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_cost_trigger_waits_above_the_spell_and_the_use_is_spent() {
    let (mut sc, crab) = game();
    sc.card(A, Battlefield, "Test Frost Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Glint").tap("Test Frost Crab", Blue);
    assert_eq!(s.st.stack.len(), 2);
    assert!(!available(&s, crab));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
}
#[test]
fn prohibited_counters_cannot_pay_or_enable_a_cast() {
    let (mut sc, crab) = game();
    sc.card(B, Battlefield, "Test Frost Lock");
    let s = Script::new(sc.build());
    assert!(!available(&s, crab));
    assert!(!s.can_cast("Test Frost Glint"));
}
#[test]
fn activation_limits_apply_per_source_and_never_tap_the_creature() {
    let (mut sc, first) = game();
    let second = sc.card(A, Battlefield, "Test Frost Crab");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Mirror").pay().pass_all();
    for id in [first, second] {
        assert_eq!(chars(&s.st, id).toughness, Some(2));
        assert!(!s.st.object(id).tapped);
        assert!(!available(&s, id));
    }
    assert_eq!(s.st.player(A).life, 46);
}
#[test]
fn unbounded_mixed_and_dynamic_payments_stay_blocked() {
    for bad in [
        SOURCE.replace(" | ActivationLimit$ 1", ""),
        SOURCE.replace("AddCounter", "T AddCounter"),
        SOURCE.replace("M0M1", "LOYALTY"),
        SOURCE.replace("Produced$ U", "Produced$ Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
