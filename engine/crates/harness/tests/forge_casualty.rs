//! CR 702.153. The payment and the copy trigger are independent.
use card_model::{CounterKind, OptionalCostKind};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Split Pages";
const MILL: &str = "Name:Test Split Pages\nManaCost:0\nTypes:Sorcery\nK:Casualty:2\n\
A:SP$ Mill | ValidTgts$ Player | NumCards$ N | SpellDescription$ Text.\nSVar:N:TargetedPlayer$CardsInLibrary/HalfDown\nOracle:Casualty 2 (Text.)\\nText.";
const DRAW: &str = "Name:Test Shared Lesson\nManaCost:X U\nTypes:Instant\nK:Casualty:1\n\
A:SP$ Draw | NumCards$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Casualty 1\\nText.";
const DENY: &str = "Name:Test Quiet Class\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Page\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
const TUTOR: &str = "Name:Test Tutor\nManaCost:2\nTypes:Creature Wizard\nPT:2/2\n\
A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MILL, DRAW, DENY, ELF, TUTOR], &[]),
        1316,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 9);
    sc.library(B, "Forest", 7);
    sc.card(B, Battlefield, "Test Tutor");
    sc
}
fn accept(s: &mut Script, n: u16) {
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::Casualty(n))
    );
    s.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }));
}
#[test]
fn current_power_and_controller_gate_the_sacrifice_and_the_copy_retargets() {
    let mut sc = setup();
    sc.card(A, Hand, NAME);
    let pages = sc.cards(A, Battlefield, &["Test Page", "Test Page"]);
    sc.counters(pages[0], CounterKind::PlusOne, 1);
    sc.card(A, Battlefield, "Test Tutor");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    accept(&mut s, 2);
    s.target_player(A).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 2);
    let mut second = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut second] {
        g.pick(
            "boosted",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==pages[0]),
        );
        assert_eq!(g.st.stack[0].optional, Some(OptionalCostKind::Casualty(2)));
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().target_player(B);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().keep_graveyard_order();
        assert_eq!(g.st.zones.list(Library, B).len(), 4);
        assert_eq!(g.st.zones.list(Library, A).len(), 9);
        g.pass_all().keep_graveyard_order();
        assert_eq!(g.st.zones.list(Library, A).len(), 5);
        assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::SpellCast { .. })), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&second.st));
}
#[test]
fn casualty_with_no_eligible_creature_or_a_declined_cost_never_copies() {
    for eligible in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, NAME);
        sc.card(
            A,
            Battlefield,
            if eligible { "Test Tutor" } else { "Test Page" },
        );
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if eligible {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        s.target_player(B).pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
        assert_eq!(s.st.zones.list(Library, B).len(), 4);
    }
}
#[test]
fn countering_the_spell_does_not_erase_the_paid_trigger_or_its_x() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Shared Lesson");
    sc.card(B, Hand, "Test Quiet Class");
    sc.card(A, Battlefield, "Test Page");
    sc.cards(A, Battlefield, &["Island"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shared Lesson");
    accept(&mut s, 1);
    s.x(2)
        .pay()
        .pick("page", |_, o| matches!(o, OptionDesc::Card { .. }));
    let id = s.st.stack[0].id;
    s.pass()
        .cast("Test Quiet Class")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.stack[0].x, 2);
    s.pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
}
#[test]
fn a_single_creature_cannot_pay_both_the_mana_and_the_casualty_sacrifice() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Tutor");
    sc.card(A, Hand, "Test Shared Lesson");
    let mut s = Script::new(sc.build());
    s.cast("Test Shared Lesson");
    assert_ne!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::Casualty(1))
    );
}
#[test]
fn unsupported_casualty_costs_do_not_enable_the_copy() {
    assert!(!forge_test_blockers(&MILL.replace("Casualty 2", "Casualty 3")).is_empty());
    for bad in ["X", "0", "2:Other", "2\nK:Casualty:1"] {
        assert!(
            !forge_test_blockers(&MILL.replace("Casualty:2", &format!("Casualty:{bad}")))
                .is_empty()
        );
    }
}
