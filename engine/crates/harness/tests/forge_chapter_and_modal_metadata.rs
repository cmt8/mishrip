//! D-1016. A final chapter and an activated charm.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HERO: &str = "Test Rising Seed";
const RING: &str = "Test Noon Bell";
const FABLE:&str="Name:Test Rising Seed
ManaCost:G
Types:Creature Plant
PT:0/2
A:AB$ ChangeZone | Cost$ PayLife<1> | CheckSVar$ Count | SVarCompare$ GE2 | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Flip | SorcerySpeed$ True | SpellDescription$ Text.
SVar:Flip:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | ForgetOtherRemembered$ True | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
SVar:Count:PlayerCountOpponents$HighestCardsInGraveyard
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Spring Story
ManaCost:no cost
Colors:green
Types:Enchantment Saga
K:Chapter:1:Wake
SVar:Wake:DB$ ChangeZoneAll | ChangeType$ Creature | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SubAbility$ Hide | Ultimate$ True | SpellDescription$ Text.
SVar:Hide:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | SubAbility$ Front | RememberChanged$ True
SVar:Front:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:I — Return each creature card from all graveyards to the battlefield under your control. Exile this Saga and then return it to the battlefield.";
const BELL:&str="Name:Test Noon Bell
ManaCost:1
Types:Artifact
A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.
A:AB$ Charm | Cost$ 1 T | Choices$ Thing,Self | SorcerySpeed$ True | AdditionalDescription$ . Activate only as a sorcery.
SVar:Thing:DB$ MultiplyCounter | ValidTgts$ Permanent | Multiplier$ 2
SVar:Self:DB$ MultiplyCounter | Defined$ You | Multiplier$ 2
Oracle:Text.";
const BAT: &str = "Name:Test Cave Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:";
const ACID: &str = "Name:Test Bitter Dew\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Bitter Drop\nManaCost:0\nTypes:Instant\nA:SP$ Poison | Defined$ You | Num$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FABLE, BELL, BAT, ACID, DROP], &[]),
        1016,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can_activate(s: &Script, name: &str) -> bool {
    s.has(|g, o| matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)==name))
}

#[test]
fn final_chapter_collects_both_graveyards_then_returns_its_own_front_only() {
    let mut sc = scene();
    let seed = sc.card(A, Battlefield, HERO);
    let other = sc.card(A, Exile, HERO);
    for p in [A, B] {
        sc.cards(p, Graveyard, &["Test Cave Bat", "Forest"]);
    }
    let mut s = Script::new(sc.build());
    s.activate(HERO).pay().pass_all();
    let saga = s.find(A, Battlefield, "Test Spring Story").unwrap();
    assert_eq!(s.st.object(saga).counters_of(CounterKind::LORE), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    for p in [A, B] {
        let bat = s.find(p, Battlefield, "Test Cave Bat").unwrap();
        assert_eq!(s.st.object(bat).controller, A);
        assert!(s.find(p, Graveyard, "Forest").is_some());
    }
    assert_eq!(s.find(A, Exile, HERO), Some(other));
    let new = s.find(A, Battlefield, HERO).unwrap();
    assert_ne!(new, seed);
    assert_ne!(new, saga);
    assert!(!can_activate(&s, HERO));
}
#[test]
fn destroying_the_saga_leaves_the_chapter_on_the_stack_but_skips_the_exile() {
    let mut sc = scene();
    sc.card(A, Battlefield, HERO);
    sc.card(A, Hand, "Test Bitter Dew");
    sc.cards(B, Graveyard, &["Test Cave Bat", "Forest"]);
    let mut s = Script::new(sc.build());
    s.activate(HERO).pay().pass_all();
    s.cast("Test Bitter Dew")
        .target("Test Spring Story")
        .pass_all()
        .pass_all();
    let bat = s.find(B, Battlefield, "Test Cave Bat").unwrap();
    assert_eq!(s.st.object(bat).controller, A);
    // The front is itself a creature in the graveyard, so it
    // returns once with all the other creatures.
    assert!(s.find(A, Battlefield, HERO).is_some());
    assert!(s.find(A, Exile, HERO).is_none());
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::ZoneChange { to: Exile, .. })),
        1
    );
}
#[test]
fn the_permanent_mode_doubles_every_existing_kind_and_pays_the_tap() {
    let mut sc = scene();
    let bell = sc.card(A, Battlefield, RING);
    sc.card(A, Battlefield, "Forest");
    let bat = sc.card(B, Battlefield, "Test Cave Bat");
    sc.counters(bat, CounterKind::PlusOne, 2);
    sc.counters(bat, CounterKind::CHARGE, 1);
    let mut s = Script::new(sc.build());
    s.activate(RING).mode(0).target_object(bat).pay().pass_all();
    assert_eq!(s.st.object(bat).counters_of(CounterKind::PlusOne), 4);
    assert_eq!(s.st.object(bat).counters_of(CounterKind::CHARGE), 2);
    assert!(s.st.object(bell).tapped);
}
#[test]
fn the_controller_mode_needs_no_target_but_still_waits_for_an_empty_stack() {
    let mut sc = scene();
    sc.card(A, Battlefield, RING);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Bitter Drop");
    let mut s = Script::new(sc.build());
    s.cast("Test Bitter Drop");
    assert!(!can_activate(&s, RING));
    s.pass_all();
    s.activate(RING).mode(1).pay().pass_all();
    assert_eq!(s.st.player(A).counters_of(CounterKind::POISON), 4);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 0);
}
#[test]
fn sorcery_timing_does_not_block_the_mana_ability() {
    let mut sc = scene();
    sc.card(A, Battlefield, RING);
    sc.card(A, Battlefield, "Forest");
    sc.turn(A, Step::BeginningOfCombat);
    let s = Script::new(sc.build());
    assert!(!can_activate(&s, RING));
    assert!(s.has(|g, o| matches!(o,OptionDesc::TapForMana{source,..} if g.name(*source)==RING)));
    let card = s.st.card_def(s.find(A, Battlefield, RING).unwrap());
    assert!(
        rules_text(card)
            .join(" ")
            .to_lowercase()
            .contains("activate only as a sorcery")
    );
}
#[test]
fn unknown_chapter_and_charm_fields_are_not_explanatory_text() {
    for bad in [
        FABLE.replace("Ultimate$ True", "Ultimate$ Unknown"),
        FABLE.replace("Ultimate$ True", "Invalid$ True"),
        BELL.replace("SorcerySpeed$ True", "SorcerySpeed$ Unknown"),
        BELL.replace("SorcerySpeed$ True | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
