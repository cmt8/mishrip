//! D-1702. See docs/rules-notes/d1702-remove-radiate.md.
use card_model::{CounterKind as Kind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const POD: &str = "Name:Test Gleaming Pod\nManaCost:1\nTypes:Creature Plant\nPT:0/8\n\
R:Event$ DamageDone | PreventionEffect$ True | AlwaysReplace$ True | ActiveZones$ Battlefield | ValidTarget$ Card.Self+counters_GE1_P1P1 | ReplaceWith$ Shed | Description$ Text.\n\
SVar:Shed:DB$ RemoveCounter | Defined$ ReplacedTarget | CounterType$ P1P1 | CounterNum$ Total | RememberAmount$ True | SubAbility$ Dust\n\
SVar:Total:ReplaceCount$DamageAmount\n\
SVar:Dust:DB$ Radiation | Num$ ShedCount | Defined$ Player | SubAbility$ Clear\n\
SVar:ShedCount:Count$RememberedNumber\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const POKE: &str = "Name:Test Bronze Needle\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Sharp Air\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const FREEZE: &str = "Name:Test Silent Pool\nManaCost:0\nTypes:Enchantment\n\
R:Event$ RemoveCounter | ActiveZones$ Battlefield | Layer$ CantHappen | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Description$ Text.\nOracle:Text.";
const MORE: &str = "Name:Test Mist Lens\nManaCost:1\nTypes:Artifact\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ RAD | ReplaceWith$ Double | Description$ Text.\n\
SVar:Double:DB$ ReplaceCounter | ValidCounterType$ RAD | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn game(pod: &str, kind: Kind, n: u32, extra: &[&str]) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[pod, POKE, LAW, FREEZE, MORE], &[]),
        1702,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(B, Battlefield, "Test Gleaming Pod");
    sc.counters(id, kind, n);
    sc.cards(A, Battlefield, extra);
    sc.cards(A, Hand, &["Test Bronze Needle", "Test Bronze Needle"]);
    (Script::new(sc.build()), id)
}

fn hit(s: &mut Script, id: ObjectId) {
    s.cast("Test Bronze Needle")
        .target_object(id)
        .pay()
        .pass_all();
}

fn totals(s: &Script) -> [u32; 3] {
    [A, B, C].map(|p| s.st.player(p).counters_of(Kind::RAD))
}

#[test]
fn prevents_three_with_two_counters_but_gives_only_two_then_stops() {
    let (mut s, id) = game(POD, Kind::PlusOne, 2, &[]);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("give each player a rad counter for each counter removed"),
        "{text}"
    );
    hit(&mut s, id);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::DamagePrevented { amount: 3, .. }))
    );
    assert_eq!(s.st.object(id).counters_of(Kind::PlusOne), 0);
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert_eq!(totals(&s), [2; 3]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    hit(&mut s, id);
    assert_eq!(s.st.object(id).damage_marked, 3);
    assert_eq!(totals(&s), [2; 3]);
}

#[test]
fn cr_615_12_unpreventable_damage_still_removes_and_gives_replaceable_counters() {
    let (mut s, id) = game(POD, Kind::PlusOne, 5, &["Test Sharp Air", "Test Mist Lens"]);
    hit(&mut s, id);
    assert_eq!(s.st.object(id).damage_marked, 3);
    assert_eq!(s.st.object(id).counters_of(Kind::PlusOne), 2);
    assert_eq!(totals(&s), [3, 6, 6]);
}

#[test]
fn blocked_removal_does_not_irradiate_anyone() {
    let (mut s, id) = game(
        &POD.replace("P1P1", "STUN"),
        Kind::STUN,
        4,
        &["Test Silent Pool"],
    );
    hit(&mut s, id);
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert_eq!(s.st.object(id).counters_of(Kind::STUN), 4);
    assert_eq!(totals(&s), [0; 3]);
}

#[test]
fn only_the_supported_removal_sequence_compiles() {
    assert!(forge_test_blockers(POD).is_empty());
    for (from, to) in [
        ("Count$RememberedNumber", "ReplaceCount$DamageAmount"),
        ("RememberAmount$ True | ", ""),
        ("Defined$ Player", "Defined$ Opponent"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("AlwaysReplace$ True | ", ""),
        ("CounterType$ P1P1", "CounterType$ CHARGE"),
        ("CounterNum$ Total", "CounterNum$ 1"),
        ("Defined$ ReplacedTarget", "Defined$ Self"),
        ("Card.Self+counters_GE1_P1P1", "Card.Self"),
    ] {
        assert!(
            !forge_test_blockers(&POD.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
