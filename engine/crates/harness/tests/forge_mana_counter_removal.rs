//! D-1374. See docs/rules-notes/d1374-mana-counter-removal.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, mana::ManaType::Green,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPRING: &str = "Name:Test Waning Spring
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ G | SubAbility$ Fade | SpellDescription$ Text.
SVar:Fade:DB$ RemoveCounter | Defined$ Self | CounterType$ TIME | CounterNum$ 1
Oracle:Text.";
const BIRD:&str="Name:Test Clock Bird
ManaCost:3
Types:Creature Bird
PT:2/2
T:Mode$ SpellCast | ValidCard$ Instant.wasCastFromYourHand | TriggerZones$ Battlefield | ValidActivatingPlayer$ You | Execute$ Again | TriggerDescription$ Text.
SVar:Again:DB$ Pump | Defined$ TriggeredCard | KW$ Rebound | PumpZone$ Stack
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Return | TriggerDescription$ Text.
SVar:Return:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Tapped$ True | Destination$ Battlefield | Transformed$ True | WithCountersType$ TIME | WithCountersAmount$ 1
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Clock Field
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ G | SubAbility$ Fade | SpellDescription$ Text.
SVar:Fade:DB$ RemoveCounter | Defined$ Self | CounterType$ TIME | CounterNum$ 1
A:AB$ SetState | Cost$ G T | IsPresent$ Card.Self+counters_EQ0_TIME | Defined$ Self | Mode$ Transform | SorcerySpeed$ True | SpellDescription$ Transform CARDNAME. Activate only if it has no time counters on it and only as a sorcery.
Oracle:Text.";
const COST: &str = "Name:Test Chronometer\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ G RemoveAnyCounter<1/TIME/Permanent/permanents> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Failure\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const UNTAP: &str = "Name:Test Reset\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, COST, KILL, UNTAP], &[]),
        1374,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn cr_605_3b_mana_then_removal_even_if_no_counters_were_available() {
    for n in 0..=2 {
        let mut sc = scene(SPRING);
        let land = sc.card(A, Battlefield, "Test Waning Spring");
        if n > 0 {
            sc.counters(land, C::TIME, n);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(land)).join(" ").to_lowercase();
        assert!(
            text.contains("remove") && text.contains("time counter"),
            "{text}"
        );
        s.tap("Test Waning Spring", Green);
        let mana = s
            .events
            .iter()
            .position(|e| matches!(e, Event::ManaAdded { mana: Green, .. }))
            .unwrap();
        let removed = s
            .events
            .iter()
            .position(|e| matches!(e, Event::CountersRemoved { .. }));
        assert_eq!(removed.is_some(), n > 0);
        assert!(removed.is_none_or(|i| i > mana));
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(land).counters_of(C::TIME), n.saturating_sub(1));
        assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
    }
}
#[test]
fn cr_601_2g_h_do_not_count_a_removed_counter_again_for_the_outer_cost() {
    for n in 0..=2 {
        let mut sc = scene(SPRING);
        let land = sc.card(A, Battlefield, "Test Waning Spring");
        if n > 0 {
            sc.counters(land, C::TIME, n);
        }
        let device = sc.card(A, Battlefield, "Test Chronometer");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, device), n == 2);
        if n == 2 {
            s.activate("Test Chronometer")
                .tap("Test Waning Spring", Green)
                .pay()
                .pass_all();
            assert_eq!(s.st.object(land).counters_of(C::TIME), 0);
            assert_eq!(s.st.player(A).life, 43);
        }
    }
    let mut sc = scene(SPRING);
    let land = sc.card(A, Battlefield, "Test Waning Spring");
    sc.counters(land, C::TIME, 1);
    sc.card(A, Battlefield, "Test Chronometer");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Chronometer");
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==land)));
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn cr_712_11a_returns_tapped_and_transformed_then_mana_unlocks_the_return() {
    let mut sc = scene(BIRD);
    let bird = sc.card(A, Battlefield, "Test Clock Bird");
    sc.cards(A, Hand, &["Test Reset"; 2]);
    sc.card(B, Hand, "Test Failure");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Failure")
        .target_object(bird)
        .pass_all()
        .pass_all();
    let land = s.find(A, Battlefield, "Test Clock Field").unwrap();
    assert_ne!(bird, land);
    assert_eq!(s.st.object(land).counters_of(C::TIME), 1);
    assert!(s.st.object(land).tapped);
    s.cast("Test Reset").target_object(land).pass_all();
    assert!(!offered(&s, land));
    s.tap("Test Clock Field", Green);
    assert_eq!(s.st.object(land).counters_of(C::TIME), 0);
    assert!(!offered(&s, land));
    s.cast("Test Reset").target_object(land).pass_all();
    assert!(offered(&s, land));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.activate("Test Clock Field").pay().pass_all();
        assert_eq!(chars(&g.st, land).name, "Test Clock Bird");
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn reject_changes_to_other_sources_and_special_counters() {
    for bad in [
        SPRING.replace("TIME", "STUN"),
        SPRING.replace("TIME", "P1P1"),
        SPRING.replace("Defined$ Self", "ValidTgts$ Creature"),
        SPRING.replace("CounterNum$ 1", "CounterNum$ All"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
