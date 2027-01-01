//! D-2420. CR 202.3, 509.1b, 611.2c.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAW: &str = "Name:Test Evening Bell\nManaCost:4\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Ring | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ GenericChoice | Choices$ High,Low | Defined$ You\n\
 SVar:High:DB$ Effect | StaticAbilities$ HighLaw\n\
 SVar:HighLaw:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Creature.cmcOdd | AddHiddenKeyword$ CARDNAME can't block.\n\
 SVar:Low:DB$ Effect | StaticAbilities$ LowLaw\n\
 SVar:LowLaw:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Creature.cmcEven | AddHiddenKeyword$ CARDNAME can't block.\nOracle:Text.";
const ZERO: &str =
    "Name:Test Insect\nManaCost:0\nTypes:Creature Insect\nPT:1/2\nK:Flash\nOracle:Text.";
const ONE: &str = "Name:Test Finch\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const TWO: &str = "Name:Test Plover\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAW, ZERO, ONE, TWO], &[]),
        2420,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Evening Bell");
    sc
}
fn attack(s: &mut Script) {
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
}
#[test]
fn the_restriction_covers_later_creatures_with_the_chosen_parity_and_expires() {
    for parity in ["odd", "even"] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Finch");
        let odd = sc.card(B, Battlefield, "Test Finch");
        let even = sc.card(B, Battlefield, "Test Plover");
        sc.card(B, Hand, "Test Insect");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        assert_eq!(s.who(), A);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            parity,
            |_, o| matches!(o,OptionDesc::Instruction{text,..} if text.contains(parity)),
        );
        assert_eq!(s.st.lasting.len(), 1);
        s.pass().cast("Test Insect").pass_all();
        let zero = s.find(B, Battlefield, "Test Insect").unwrap();
        s.pass_all();
        let mut offered = vec![];
        while s.kind() == ChoiceKind::DeclareBlockers {
            let [OptionDesc::Block { blocker, .. }] = s.options() else {
                panic!("one attacker")
            };
            offered.push(*blocker);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            offered,
            if parity == "odd" {
                vec![even, zero]
            } else {
                vec![odd]
            }
        );
        for _ in 0..40 {
            if s.st.turn.active == B {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.active, B);
        assert!(s.st.lasting.is_empty());
    }
}
#[test]
fn one_choice_even_when_two_attackers_are_declared() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Finch", "Test Plover"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s);
    attack(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.options().len(), 2);
}
#[test]
fn reject_unknown_parities_and_unsupported_effect_contexts() {
    for law in [
        LAW.replace("cmcOdd", "cmcUnknown"),
        LAW.replace("Creature.cmcEven", "Card.cmcEven"),
        LAW.replace("AffectedZone$ Battlefield", "AffectedZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&law).is_empty(), "{law}");
    }
}
