//! D-2143. See docs/rules-notes/d2143-target-power-grants.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, players::has_hexproof, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Slate Wing";
const SPELL:&str="Name:Test Slate Wing
ManaCost:0
Types:Instant
A:SP$ Earthbend | Num$ 1 | SubAbility$ Wings | SpellDescription$ Text.
SVar:Wings:DB$ PumpAll | ValidCards$ Creature.YouCtrl+powerLEBound | KW$ Flying & Indestructible | SubAbility$ Protect
SVar:Bound:Targeted$CardPower
SVar:Protect:DB$ Pump | Defined$ You | KW$ Hexproof
Oracle:Earthbend 1. Small creatures gain flying and indestructible until end of turn. You gain hexproof until end of turn.";
const EXTRA:&str="Name:Test Crystal
ManaCost:0
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ Bonus | Description$ Text.
SVar:Bonus:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X
SVar:X:ReplaceCount$CounterNum/Plus.1
Oracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                SPELL,
                EXTRA,
                "Name:Test Mist\nManaCost:0\nTypes:Creature Spirit\nPT:-1/2\nOracle:",
                "Name:Test Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/2\nOracle:",
                "Name:Test Hidden\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud",
                "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Flash\nOracle:Flash",
                "Name:Test Valley Twist\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 5 | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Evacuate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        2143,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn cr_608_2h_measure_after_counter_replacements_even_the_land_itself_qualifies() {
    for extra in [false, true] {
        let mut sc = setup();
        let land = sc.card(A, Battlefield, "Forest");
        let hidden = sc.card(A, Battlefield, "Test Hidden");
        let two = sc.card(A, Battlefield, "Test Fox");
        let other = sc.card(B, Battlefield, "Test Hidden");
        if extra {
            sc.card(A, Battlefield, "Test Crystal");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("Earthbend 1")
                && text.contains("that land's power")
                && text.contains("flying and indestructible"),
            "{text}"
        );
        s.cast(NAME).target_object(land).pass_all();
        for id in [hidden, land] {
            let c = chars(&s.st, id);
            assert!(c.has(Keyword::Flying) && c.has(Keyword::Indestructible));
        }
        assert_eq!(chars(&s.st, two).has(Keyword::Flying), extra);
        assert!(!chars(&s.st, other).has(Keyword::Flying));
        assert!(has_hexproof(&s.st, A) && !has_hexproof(&s.st, B));
    }
}
#[test]
fn cr_107_1b_compare_signed_power_before_sbas() {
    let mut sc = setup();
    let land = sc.card(A, Battlefield, "Forest");
    sc.counters(land, CounterKind::MinusOne, 2);
    let negative = sc.card(A, Battlefield, "Test Mist");
    let zero = sc.card(A, Battlefield, "Test Wall");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(land).pass_all();
    assert!(chars(&s.st, negative).has(Keyword::Flying));
    assert!(!chars(&s.st, zero).has(Keyword::Flying));
    assert!(!s.st.still_there(land));
    s.pass_all();
    let new = s.find(A, Battlefield, "Forest").unwrap();
    assert!(s.st.object(new).tapped && !chars(&s.st, new).has(Keyword::Flying));
}
#[test]
fn cr_611_2c_affected_set_frozen_until_cleanup() {
    let mut sc = setup();
    let land = sc.card(A, Battlefield, "Forest");
    sc.counters(land, CounterKind::PlusOne, 1);
    let wall = sc.card(A, Battlefield, "Test Wall");
    sc.cards(A, Hand, &["Test Valley Twist", "Test Fox"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(land).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Valley Twist")
            .target_object(wall)
            .pass_all()
            .cast("Test Fox")
            .pass_all();
        let now = chars(&g.st, wall);
        assert!(now.has(Keyword::Flying) && now.power == Some(5));
        assert!(!chars(&g.st, g.find(A, Battlefield, "Test Fox").unwrap()).has(Keyword::Flying));
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::Upkeep);
        assert!(!has_hexproof(&g.st, A));
        assert!(!chars(&g.st, wall).has(Keyword::Indestructible));
        assert!(chars(&g.st, land).has(Keyword::Haste));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_608_2b_illegal_target_prevents_both_grants() {
    let mut sc = setup();
    let land = sc.card(A, Battlefield, "Forest");
    let wall = sc.card(A, Battlefield, "Test Wall");
    sc.card(A, Hand, "Test Evacuate");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(land)
        .cast("Test Evacuate")
        .target_object(land)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert!(!has_hexproof(&s.st, A));
    assert!(!chars(&s.st, wall).has(Keyword::Flying));
}
#[test]
fn reject_other_thresholds_durations_and_missing_target() {
    for (from, to) in [
        ("Targeted$CardPower", "Targeted$CardToughness"),
        ("Creature.YouCtrl", "Creature.OppCtrl"),
        ("powerLEBound", "powerLTBound"),
        ("KW$ Flying", "Duration$ Permanent | KW$ Flying"),
        ("Earthbend | Num$ 1", "Draw | NumCards$ 1"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
