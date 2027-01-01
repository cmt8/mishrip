//! D-2185. See docs/rules-notes/d2185-energy-graveyard-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Summer Charge\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | ValidTgts$ Artifact.YouOwn,Creature.YouOwn | TargetMin$ 0 | TargetMax$ 1 | TgtZone$ Graveyard | SubAbility$ Raise | SpellDescription$ Text.\n\
 SVar:Raise:DB$ ChangeZone | Defined$ Targeted | Origin$ Graveyard | Destination$ Battlefield | UnlessCost$ PayEnergy<Price> | UnlessPayer$ You | UnlessSwitched$ True\n\
 SVar:Price:Targeted$CardManaCost\nK:Cycling:2\nOracle:Text.";
const FOX: &str = "Name:Test Summer Fox\nManaCost:3\nTypes:Creature Fox\nPT:2/2\nOracle:";
const BELL: &str = "Name:Test Summer Bell\nManaCost:X\nTypes:Artifact\nOracle:";
const FADE: &str = "Name:Test Summer Haze\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const COIL: &str = "Name:Test Coil\nManaCost:1\nTypes:Artifact\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Double | Description$ Text.\n\
 SVar:Double:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup(double: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPELL, FOX, BELL, FADE, COIL], &[]),
        2185,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    if double {
        sc.card(A, Battlefield, "Test Coil");
    }
    let spell = sc.card(A, Hand, "Test Summer Charge");
    sc.card(B, Hand, "Test Summer Haze");
    let fox = sc.card(A, Graveyard, "Test Summer Fox");
    let bell = sc.card(A, Graveyard, "Test Summer Bell");
    sc.card(B, Graveyard, "Test Summer Fox");
    sc.card(A, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("up to one target") && text.contains("mana value") && text.contains("{E}{E}"),
        "{text}"
    );
    s.cast("Test Summer Charge");
    assert_eq!(s.options().len(), 2);
    for id in [fox, bell] {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    (s, fox, bell)
}
#[test]
fn cr_608_2b_no_target_grants_energy_but_invalid_sole_target_does_not() {
    let (mut s, _, _) = setup(false);
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 2);
    let (mut s, fox, _) = setup(false);
    s.target_object(fox)
        .pass()
        .cast("Test Summer Haze")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Summer Fox").is_some());
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 0);
}
#[test]
fn cr_118_12_offer_uses_actual_energy_after_replacements() {
    for (double, pay) in [(false, false), (true, false), (true, true)] {
        let (mut s, fox, _) = setup(double);
        s.target_object(fox).pass_all();
        if double {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            assert!(s.has(|_, o| matches!(o,OptionDesc::PayCost{cost} if cost.energy==3)));
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pick("decide", |_, o| {
                matches!(o, OptionDesc::PayCost { .. }) == pay
            });
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Battlefield, "Test Summer Fox").is_some(), pay);
        assert_eq!(
            s.st.player(A).counters_of(CounterKind::ENERGY),
            if pay {
                1
            } else if double {
                4
            } else {
                2
            }
        );
    }
}
#[test]
fn cr_202_3_x_is_zero_and_the_payment_is_optional() {
    for pay in [false, true] {
        let (mut s, _, bell) = setup(false);
        s.target_object(bell).pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("zero energy", |_, o| {
            matches!(o, OptionDesc::Decline) != pay
        });
        assert_eq!(s.find(A, Battlefield, "Test Summer Bell").is_some(), pay);
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 2);
    }
}
#[test]
fn reject_wrong_payer_price_and_switch() {
    for card in [
        SPELL.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        SPELL.replace("CardManaCost", "CardPower"),
        SPELL.replace("Switched$ True", "Switched$ False"),
        SPELL.replace("TargetMax$ 1", "TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
