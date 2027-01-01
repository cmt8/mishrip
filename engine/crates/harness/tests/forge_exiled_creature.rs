//! D-606. See docs/rules-notes/d606-exiled-creature.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Veil Spinner";
const WATCH: &str = "Name:Test Veil Spinner\nManaCost:2\nTypes:Creature Spider\nPT:1/2\n\
 T:Mode$ Exiled | Origin$ Battlefield | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Away | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | ValidTgts$ Creature.Other+YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return\n\
 SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever a creature is exiled from the battlefield, put a +1/+1 counter on Test Veil Spinner.\\nAt the beginning of your end step, you may exile another target creature you control, then return that card to the battlefield under its owner's control.";
const FOX: &str = "Test Veil Fox";
const BODY: &str = "Name:Test Veil Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/2\nOracle:";
const GONE: &str = "Name:Test Veil Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Veil Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Cold Rain\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Clear Rain\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const REPLACE: &str = "Name:Test Ash Cloud\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, BODY, GONE, TAKE, KILL, CLEAR, REPLACE], &[]),
        606,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Cold Rain", "Test Clear Rain", "Test Veil Wind"],
    );
    sc
}
#[test]
fn an_immediate_return_does_not_undo_the_exile() {
    let mut sc = scene(WATCH);
    sc.card(A, Hand, "Test Veil Loan");
    let old = sc.card(B, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("exiled from the battlefield"), "{text}");
    assert!(
        text.contains("return that card to the battlefield under its owner's control"),
        "{text}"
    );
    s.cast("Test Veil Loan").target_object(old).pass_all();
    s.pass_all().target_object(old).pass_all();
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    let new = s.find(B, Battlefield, FOX).unwrap();
    assert_ne!(new, old);
    assert_eq!(engine_core::layers::controller_of(&s.st, new), B);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, Some(old));
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn simultaneous_departures_use_last_power_and_exclude_the_source_when_specified() {
    let life = WATCH
        .replace("Creature | TriggerZones", "Creature.Other | TriggerZones")
        .replace(
            "PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1",
            "GainLife | LifeAmount$ X\nSVar:X:TriggeredCard$CardPower",
        );
    let mut sc = scene(&life);
    let first = sc.card(A, Battlefield, FOX);
    sc.counters(first, CounterKind::PlusOne, 2);
    sc.card(B, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast("Test Veil Wind").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 48);
}
#[test]
fn exile_instead_of_dying_qualifies_but_exile_after_dying_does_not() {
    for replace in [true, false] {
        let mut sc = scene(WATCH);
        if replace {
            sc.card(A, Battlefield, "Test Ash Cloud");
        }
        sc.card(B, Battlefield, FOX);
        let mut s = Script::new(sc.build());
        s.cast("Test Cold Rain").target(FOX).pass_all();
        if !replace {
            s.cast("Test Clear Rain").target(FOX).pass_all();
        }
        assert!(s.find(B, Exile, FOX).is_some());
        assert_eq!(s.st.stack.len(), usize::from(replace));
    }
}
#[test]
fn reject_different_zones_and_conditions() {
    for bad in [
        WATCH.replace("Exiled | Origin$ Battlefield", "Exiled | Origin$ Graveyard"),
        WATCH.replace("Exiled |", "Exiled | WhileKeyword$ Ability.Craft |"),
        WATCH.replace("Exiled |", "Exiled | ValidCause$ Spell |"),
        WATCH.replace("ValidCard$ Creature", "ValidCard$ Card.Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
