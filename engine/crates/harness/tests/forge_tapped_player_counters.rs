//! D-1745. Receiving counters for an optional modification to entry.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Ash Shelf
ManaCost:no cost
Types:Land
K:ETBReplacement:Other:Bow:Optional
SVar:Bow:DB$ Tap | ETB$ True | Defined$ Self | SubAbility$ Mark
SVar:Mark:DB$ Radiation | Defined$ You | Num$ 3
A:AB$ Draw | Cost$ 4 T | ReduceCost$ Price | NumCards$ 1 | SpellDescription$ Text.
SVar:Price:Count$YourCountersRAD
Oracle:Text.";
const TWICE:&str="Name:Test Ash Wind
ManaCost:3
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ RAD | ReplaceWith$ Double | Description$ Text.
SVar:Double:DB$ ReplaceCounter | ValidCounterType$ RAD | Amount$ ReplaceCount$CounterNum/Twice
Oracle:Text.";
const UNTAP: &str = "Name:Test Bright Sun
ManaCost:0
Types:Instant
A:SP$ Untap | ValidTgts$ Permanent | SpellDescription$ Text.
Oracle:Text.";
const RETURN:&str="Name:Test Hidden Passage
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Land | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Tapped$ True | SpellDescription$ Text.
Oracle:Return target land card from a graveyard to the battlefield tapped under your control.";

fn scene(land: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[land, TWICE, UNTAP, RETURN], &[]),
        14,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc
}
fn answer(s: &mut Script, tapped: bool, accept: bool) {
    assert!(matches!(s.kind(),ChoiceKind::AsEnters{tapped:t,..} if t==tapped));
    assert_eq!(s.who(), A);
    assert_eq!(s.st.player(A).counters_of(CounterKind::RAD), 0);
    let choice = if accept {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("entry", |_, o| *o == choice);
}
#[test]
fn optional_entry_can_pay_for_the_later_ability() {
    for accept in [false, true] {
        let mut sc = scene(LAND);
        let id = sc.card(A, Hand, "Test Ash Shelf");
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Bright Sun");
        let mut s = Script::new(sc.build());
        s.pick(
            "land",
            |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id),
        );
        assert!(s.find(A, Battlefield, "Test Ash Shelf").is_none());
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        answer(&mut s, false, accept);
        assert!(s.st.stack.is_empty());
        let id = s.find(A, Battlefield, "Test Ash Shelf").unwrap();
        assert_eq!(s.st.object(id).tapped, accept);
        assert_eq!(
            s.st.player(A).counters_of(CounterKind::RAD),
            if accept { 3 } else { 0 }
        );
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("enter tapped. If you do, you get three rad counters"),
            "{text}"
        );
        if accept {
            s.cast("Test Bright Sun").target_object(id).pass_all();
            s.activate("Test Ash Shelf").pay().pass_all();
            assert!(s.find(A, Hand, "Island").is_some());
        } else {
            assert!(
                !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
            );
        }
    }
}

#[test]
fn tapped_return_preserves_the_choice_and_places_modified_counters_on_the_controller() {
    for accept in [true, false] {
        let mut sc = scene(LAND);
        let id = sc.card(B, Graveyard, "Test Ash Shelf");
        sc.card(B, Battlefield, "Test Ash Wind");
        sc.card(A, Hand, "Test Hidden Passage");
        let mut s = Script::new(sc.build());
        s.cast("Test Hidden Passage").target_object(id).pass_all();
        answer(&mut s, true, accept);
        let land = s.find(B, Battlefield, "Test Ash Shelf").unwrap();
        assert!(s.st.object(land).tapped);
        assert_eq!(
            s.st.player(A).counters_of(CounterKind::RAD),
            if accept { 6 } else { 0 }
        );
        assert_eq!(s.st.player(B).counters_of(CounterKind::RAD), 0);
    }
}

#[test]
fn other_player_counters_are_typed_and_extra_effects_stay_blocked() {
    let energy = LAND.replace(
        "Radiation | Defined$ You | Num$ 3",
        "PutCounter | CounterType$ ENERGY | Defined$ You | CounterNum$ 1",
    );
    let mut sc = scene(&energy);
    sc.card(A, Hand, "Test Ash Shelf");
    let mut s = Script::new(sc.build());
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    answer(&mut s, false, true);
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 1);
    for bad in [
        LAND.replace("Num$ 3", "Num$ 0"),
        LAND.replace("Num$ 3", "Num$ X"),
        LAND.replace("Defined$ You", "Defined$ Opponent"),
        LAND.replace("Defined$ Self", "Defined$ ReplacedCard"),
        LAND.replace("ETB$ True", "ETB$ False"),
        LAND.replace("Num$ 3", "Num$ 3 | SubAbility$ Extra")
            + "\nSVar:Extra:DB$ Draw | NumCards$ 1",
        energy.replace("ENERGY", "P1P1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
