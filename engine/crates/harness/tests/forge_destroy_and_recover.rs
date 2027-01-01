//! D-1453. Track only cards put into graveyards by the destruction.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ash Collector";
const WALKER: &str = "Name:Test Ash Collector\nManaCost:0\nTypes:Legendary Planeswalker Jace\nLoyalty:5\n\
A:AB$ Destroy | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Creature,Planeswalker.Other | TargetMin$ 0 | TargetMax$ 3 | RememberTargets$ True | ForgetOtherTargets$ True | SubAbility$ Recover | SpellDescription$ Text.\n\
SVar:Recover:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:[-3]: Destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control.";
const WATCH: &str = "Name:Test Ash Watch\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:[+1]: You gain 1 life.";
const BEAR: &str = "Name:Test Ash Bear\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nOracle:";
const SCOUT: &str = "Name:Test Ash Scout\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
const IRON: &str = "Name:Test Ash Elk\nManaCost:1\nTypes:Creature Elk\nPT:1/1\nK:Indestructible\nOracle:Indestructible";
const KILL: &str = "Name:Test Ash Ray\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const FOG: &str = "Name:Test Ash Fog\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Out | Description$ Text.\n\
SVar:Out:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn setup(exile: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALKER, WATCH, BEAR, SCOUT, IRON, KILL, FOG], &[]),
        1453,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let src = sc.card(A, Battlefield, NAME);
    sc.counters(src, CounterKind::LOYALTY, 3);
    let watch = sc.card(B, Battlefield, "Test Ash Watch");
    sc.counters(watch, CounterKind::LOYALTY, 1);
    sc.card(A, Battlefield, "Test Ash Scout");
    sc.card(B, Battlefield, "Test Ash Bear");
    sc.card(B, Battlefield, "Test Ash Elk");
    sc.card(A, Hand, "Test Ash Ray");
    if exile {
        sc.card(B, Battlefield, "Test Ash Fog");
    }
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        words.contains("other planeswalkers") && words.contains("your control"),
        "{words}"
    );
    s.activate(NAME);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==src)));
    s
}
#[test]
fn all_three_return_with_new_identities_after_the_source_left() {
    let mut s = setup(false);
    let targets = [
        (B, "Test Ash Bear"),
        (A, "Test Ash Scout"),
        (B, "Test Ash Watch"),
    ];
    let ids = targets.map(|(p, n)| s.find(p, Battlefield, n).unwrap());
    s.target_object(ids[0]);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==ids[0])));
    s.target_object(ids[1]).target_object(ids[2]);
    assert!(s.find(A, Graveyard, NAME).is_some());
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    g.pass_all().keep_graveyard_order();
    for (id, (p, n)) in ids.into_iter().zip(targets) {
        let now = g.find(p, Battlefield, n).unwrap();
        assert_ne!(id, now);
        assert_eq!(g.st.object(now).controller, A);
        if n == "Test Ash Watch" {
            assert_eq!(g.st.object(now).counters_of(CounterKind::LOYALTY), 4);
        }
    }
    assert!(g.find(A, Graveyard, NAME).is_some());
}
#[test]
fn a_prior_destruction_can_never_supply_a_card_for_recovery() {
    for partial in [false, true] {
        let mut s = setup(false);
        s.target("Test Ash Bear");
        if partial {
            s.target("Test Ash Watch");
        }
        s.respond(Response::Pick(vec![]));
        s.cast("Test Ash Ray")
            .target("Test Ash Bear")
            .pass_all()
            .pass_all();
        assert!(s.find(B, Graveyard, "Test Ash Bear").is_some());
        let watch = s.find(B, Battlefield, "Test Ash Watch").unwrap();
        assert_eq!(s.st.object(watch).controller, if partial { A } else { B });
    }
}
#[test]
fn only_actual_graveyard_arrivals_return() {
    let mut s = setup(true);
    let elk = s.find(B, Battlefield, "Test Ash Elk").unwrap();
    s.target("Test Ash Bear")
        .target_object(elk)
        .target("Test Ash Watch")
        .pass_all();
    assert!(s.find(B, Exile, "Test Ash Bear").is_some());
    assert_eq!(s.find(B, Battlefield, "Test Ash Elk"), Some(elk));
    assert_eq!(s.st.object(elk).controller, B);
    let watch = s.find(B, Battlefield, "Test Ash Watch").unwrap();
    assert_eq!(s.st.object(watch).controller, A);
}
#[test]
fn zero_targets_still_spends_loyalty() {
    let mut s = setup(false);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(B, Battlefield, "Test Ash Bear").is_some());
}
#[test]
fn reject_different_filters_or_links() {
    for bad in [
        WALKER.replace("Creature,Planeswalker.Other", "Creature,Planeswalker"),
        WALKER.replace("TargetMax$ 3", "TargetMax$ 4"),
        WALKER.replace("ForgetOtherTargets$ True", "ForgetOtherTargets$ False"),
        WALKER.replace("Origin$ Graveyard", "Origin$ Exile"),
        WALKER.replace("GainControl$ True", "GainControl$ False"),
        WALKER.replace("Card.IsRemembered", "Creature.IsRemembered"),
        WALKER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
