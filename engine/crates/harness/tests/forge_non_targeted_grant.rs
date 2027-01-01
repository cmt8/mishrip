//! D-683. See docs/rules-notes/d683-non-targeted-grant.md.
use card_model::Keyword;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Silent Gale\nManaCost:W\nTypes:Instant\nK:Spree\n\
 A:SP$ Charm | Choices$ Quiet,Shield,Break | MinCharmNum$ 1 | CharmNum$ 3\n\
 SVar:Quiet:DB$ AnimateAll | ModeCost$ 1 | ValidCards$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\n\
 SVar:Shield:DB$ ChooseCard | ModeCost$ 1 | Choices$ Creature.YouCtrl | Mandatory$ True | ChoiceTitle$ Select one | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Pump | Defined$ ChosenCard | KW$ Indestructible\n\
 SVar:Break:DB$ DestroyAll | ValidCards$ Creature | ModeCost$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str =
    "Name:Test Silent Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/2\nK:Shroud\nK:Flying\nOracle:";
const WOLF: &str = "Name:Test Silent Wolf\nManaCost:2\nTypes:Creature Wolf\nPT:2/1\nOracle:";
const FALL: &str = "Name:Test Silent Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene(own: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, BIRD, WOLF, FALL], &[]),
        683,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Silent Gale", "Test Silent Fall"]);
    sc.cards(A, Battlefield, &["Plains"; 4]);
    if own {
        sc.cards(A, Battlefield, &["Test Silent Owl", "Test Silent Wolf"]);
    }
    sc.card(B, Battlefield, "Test Silent Wolf");
    sc
}
fn cast(s: &mut Script, modes: &[u8]) {
    s.cast("Test Silent Gale")
        .pick(
            "spree",
            |_, o| matches!(o,OptionDesc::Spree{modes:selected,..} if selected==modes),
        )
        .pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn choose_between_modes_and_apply_keywords_in_order() {
    for quiet in [false, true] {
        let mut s = Script::new(scene(true).build());
        let spell = s.find(A, Hand, "Test Silent Gale").unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("Choose a creature you control. It gains indestructible"),
            "{text}"
        );
        cast(&mut s, if quiet { &[0, 1, 2] } else { &[1, 2] });
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let owl = s.find(A, Battlefield, "Test Silent Owl").unwrap();
        assert_eq!(chars(&s.st, owl).has(Keyword::Shroud), !quiet);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pick(
                "shrouded creature",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==owl),
            );
            let c = chars(&g.st, owl);
            assert_eq!(c.has(Keyword::Flying), !quiet);
            assert!(c.has(Keyword::Indestructible));
            for p in [A, B] {
                assert!(g.find(p, Graveyard, "Test Silent Wolf").is_some());
            }
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn a_mode_can_be_chosen_with_no_permanent_and_the_next_mode_still_resolves() {
    let mut s = Script::new(scene(false).build());
    cast(&mut s, &[1, 2]);
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Silent Wolf").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn responses_change_the_choices_available() {
    let mut s = Script::new(scene(true).build());
    cast(&mut s, &[1, 2]);
    let wolf = s.find(A, Battlefield, "Test Silent Wolf").unwrap();
    s.cast("Test Silent Fall")
        .target_object(wolf)
        .pay()
        .pass_all()
        .pass_all();
    let owl = s.find(A, Battlefield, "Test Silent Owl").unwrap();
    assert!(chars(&s.st, owl).has(Keyword::Indestructible));
    assert!(s.st.stack.is_empty());
}
#[test]
fn an_extra_cost_or_different_recipient_is_not_dropped() {
    for change in [
        SPELL.replace("Mandatory$ True", "Mandatory$ False"),
        SPELL.replace("ChosenCard", "Self"),
        SPELL.replace("ChosenCard", "ChosenCard | Duration$ Permanent"),
        SPELL.replace("Mandatory$ True", "Mandatory$ True | UnlessCost$ 2"),
        SPELL.replace("Mandatory$ True", "Mandatory$ True | ChoiceZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&change).is_empty(), "{change}");
    }
}
