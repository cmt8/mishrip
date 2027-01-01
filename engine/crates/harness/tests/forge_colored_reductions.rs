//! D-505. See docs/rules-notes/d505-colored-reduction.md.
use engine_core::mana::ManaType::{Blue, Green, White};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MARK: &str = "Name:Test Gleaming Mark\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Other:ChooseCT\n\
SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ As CARDNAME enters, choose a creature type.\n\
S:Mode$ ReduceCost | ValidCard$ Card.ChosenType | Type$ Spell | Activator$ You | Amount$ 1 | Color$ W U B R G | IgnoreGeneric$ True | Description$ Text.\nOracle:As this artifact enters, choose a creature type.\\nSpells of the chosen type you cast cost {W}{U}{B}{R}{G} less to cast. This effect reduces only the amount of colored mana you pay.";
const GATE: &str = "Name:Test Gleaming Gate\nManaCost:2\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Elf | Type$ Spell | Activator$ You | Amount$ 1 | Color$ W U | IgnoreGeneric$ True | Description$ Text.\nOracle:Text.";
const WHEEL: &str = "Name:Test Gleaming Wheel\nManaCost:3\nTypes:Artifact\n\
S:Mode$ ManaConvert | ValidPlayer$ You | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:Text.";
const NAME: &str = "Test Mossling";
fn scene(price: &str, gate: &str) -> Scenario {
    let target = format!("Name:{NAME}\nManaCost:{price}\nTypes:Creature Elf\nPT:1/1\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&target, gate, MARK, WHEEL], &[]),
        505,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn cr_607_2d_colored_symbols_only_for_the_linked_type() {
    for (ty, price, legal) in [
        ("Elf", "1 W U B R G", true),
        ("Elf", "W W U", false),
        ("Elf", "C G", false),
        ("Elf", "2 G", false),
        ("Goblin", "1 W U B R G", false),
    ] {
        let mut sc = scene(price, GATE);
        sc.card(A, Hand, "Test Gleaming Mark");
        sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Gleaming Mark").pass_all().pick(
            "choose subtype",
            |_, o| matches!(o,OptionDesc::CreatureType{name}if name.name()==ty),
        );
        assert_eq!(s.can_cast(NAME), legal, "{ty} {price}");
        if legal {
            s.cast(NAME).tap("Forest", Green);
            let spell = s.st.stack[0].id;
            assert_eq!(s.st.object(spell).spent_to_cast.total(), 1);
            assert_eq!(engine_core::layers::chars(&s.st, spell).mana_value(), 6);
        }
    }
}
#[test]
fn cr_601_2b_announce_hybrid_before_reducing_each_color() {
    let mut sc = scene("WU WU", GATE);
    sc.card(A, Battlefield, "Test Gleaming Gate");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(
            |e| matches!(e,Event::HybridChosen{choices,..}if choices[0].units().eq([White,Blue]))
        ),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
}
#[test]
fn cr_601_2b_reduction_can_make_a_phyrexian_mana_option_affordable() {
    let mut sc = scene("WP U", GATE);
    sc.card(A, Battlefield, "Test Gleaming Gate");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChoosePhyrexian);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "life",
            |_, o| matches!(o,OptionDesc::PhyrexianMana{choice}if choice.life==2),
        );
        assert_eq!(g.st.player(A).life, 18);
        assert_eq!(g.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_609_4b_a_reduction_is_not_mana_that_may_be_converted() {
    let mut sc = scene("B", GATE);
    sc.cards(
        A,
        Battlefield,
        &["Test Gleaming Gate", "Test Gleaming Wheel"],
    );
    let s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
}
#[test]
fn cr_601_2f_lock_before_sacrificing_the_reducer() {
    let gate=GATE.replace("Oracle:Text.","A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ G | SpellDescription$ Text.\nOracle:Text.");
    let mut sc = scene("W U G", &gate);
    sc.card(A, Battlefield, "Test Gleaming Gate");
    let mut s = Script::new(sc.build());
    s.cast(NAME).tap("Test Gleaming Gate", Green);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e,Event::ManaPaid{mana,..}if mana==&[Green])),
        1
    );
}
#[test]
fn block_other_color_cost_shapes() {
    for bad in [
        GATE.replace("IgnoreGeneric$ True", "IgnoreGeneric$ False"),
        GATE.replace("W U", "W C"),
        GATE.replace("W U", "W W"),
        GATE.replace("W U", "WU"),
        GATE.replace("Elf", "Card.ChosenType"),
        GATE.replace("Amount$ 1", "Amount$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2355. Excess symbols may pay only generic mana.
const FLEX:&str="Name:Test Gleaming Gate
ManaCost:3
Types:Artifact
S:Mode$ ReduceCost | ValidCard$ Card | Type$ Spell | Activator$ You | Amount$ 1 | Color$ W U B R G | Description$ Text.
Oracle:Text.";

#[test]
fn the_five_symbols_cover_matching_and_generic_costs_and_supply_color_identity() {
    for (price, allowed) in [
        ("5", true),
        ("6", false),
        ("4 G", true),
        ("3 W U", true),
        ("W U B R G", true),
        ("C", false),
        ("G G", false),
        ("3 WU WU", true),
    ] {
        let mut sc = scene(price, FLEX);
        let gate = sc.card(A, Battlefield, "Test Gleaming Gate");
        let mut s = Script::new(sc.build());
        let def = s.st.card_def(gate);
        assert_eq!(card_model::color_identity(def), card_model::Color::ALL);
        let text = card_model::describe::rules_text(def).join(" ");
        assert!(
            text.contains("{W}{U}{B}{R}{G}") && text.contains("reduce generic"),
            "{text}"
        );
        assert_eq!(s.can_cast(NAME), allowed, "{price}");
        if allowed {
            s.cast(NAME);
            assert_eq!(s.kind(), ChoiceKind::Priority, "{price}");
            assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
            assert_eq!(
                engine_core::layers::chars(&s.st, s.st.stack[0].id).mana_value(),
                5
            );
        }
    }
    let mut sc = scene("5", FLEX);
    sc.card(B, Battlefield, "Test Gleaming Gate");
    let s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
}
#[test]
fn colored_only_reductions_can_leave_more_symbols_for_generic_costs() {
    let mut sc = scene("5 W", FLEX);
    sc.card(A, Battlefield, "Test Gleaming Gate");
    sc.card(A, Hand, "Test Gleaming Mark");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    s.cast("Test Gleaming Mark").pass_all().pick(
        "Elf",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Elf"),
    );
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
}
#[test]
fn stay_closed_for_other_payment_scopes_and_compound_symbols() {
    for bad in [
        FLEX.replace("Type$ Spell", "Type$ Activated"),
        FLEX.replace("Activator$ You", "Activator$ Opponent"),
        FLEX.replace("W U B R G", "W W"),
        FLEX.replace("W U B R G", "GU"),
        FLEX.replace("W U B R G", "C"),
        FLEX.replace("ValidCard$ Card", "ValidCard$ Card.ChosenType"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
