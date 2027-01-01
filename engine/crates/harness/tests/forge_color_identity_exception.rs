//! D-2417. CR 101.1, 604.3, 613.1e, 702.51a, 903.4.
use card_model::{Color, color_identity, deck::StartingDeck, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, mana::ManaType, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Prism Guide";
const GUIDE: &str = "Name:Test Prism Guide\nManaCost:1 G\nTypes:Creature Human\nPT:2/2\n\
 S:Mode$ Continuous | EffectZone$ All | Affected$ Card.Self | CharacteristicDefining$ False | SetColor$ All\n\
 S:Mode$ Continuous | Affected$ Card.YouCtrl+MultiColor+wasCast | AffectedZone$ Stack | AddKeyword$ Convoke\n\
 Oracle:This creature is all colors. This ability doesn't affect its color identity.";
const CAPTAIN: &str =
    "Name:Test Prism Captain\nManaCost:2 G\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";
const STUDY: &str = "Name:Test Prism Study\nManaCost:B W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PLAIN: &str = "Name:Test Prism Light\nManaCost:W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BLUE: &str = "Name:Test Prism Rain\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | SetColor$ Blue\nOracle:Text.";

#[test]
fn the_card_is_all_colors_in_each_zone_but_only_mana_symbols_contribute_to_identity() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, BLUE], &[]),
        2417,
    );
    let ids = [Hand, Library, Graveyard, Exile, Battlefield].map(|z| sc.card(A, z, NAME));
    let mut s = Script::new(sc.build());
    for id in ids {
        assert_eq!(chars(&s.st, id).colors, Color::ALL);
        assert_eq!(color_identity(s.st.card_def(id)), [Color::Green]);
    }
    let words = rules_text(s.st.card_def(ids[0])).join(" ");
    assert!(
        words.contains("all colors")
            && words.contains("color identity")
            && words.contains("convoke"),
        "{words}"
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(chars(&s.st, ids[0]).colors, Color::ALL);
    assert_eq!(color_identity(s.st.card_def(ids[0])), [Color::Green]);
    let extra = GUIDE.replace(
        "Oracle:",
        "A:AB$ GainLife | Cost$ R | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:",
    );
    let catalog = forge_test_catalog(&[&extra], &[]);
    let colors = color_identity(catalog.get(catalog.find(NAME).unwrap()));
    assert_eq!(colors.len(), 2);
    assert!(colors.contains(&Color::Red) && colors.contains(&Color::Green));
}

#[test]
fn the_exception_applies_only_to_the_card_that_prints_it() {
    let ordinary = GUIDE
        .replace("EffectZone$ All | ", "")
        .replace(
            "CharacteristicDefining$ False",
            "CharacteristicDefining$ True",
        )
        .replace(" This ability doesn't affect its color identity.", "");
    for (script, legal) in [(GUIDE, true), (ordinary.as_str(), false)] {
        let cat = forge_test_catalog(&[script, CAPTAIN], &[]);
        let mut library = vec![cat.find("Forest").unwrap(); 98];
        library.push(cat.find(NAME).unwrap());
        let deck = StartingDeck {
            library: &library,
            commander: cat.find("Test Prism Captain"),
            partner: None,
            companion: None,
        };
        let errors = deck.problems(&cat, true);
        if legal {
            assert!(errors.is_empty(), "{errors:?}");
        } else {
            assert!(errors.iter().any(|e| e.contains("903.5c")), "{errors:?}");
        }
    }
}

#[test]
fn a_multicolored_spell_can_use_a_symbol_outside_the_color_identity() {
    for recolor in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[GUIDE, STUDY, PLAIN, BLUE], &[]),
            2417,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let source = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, "Swamp");
        if recolor {
            sc.card(B, Battlefield, "Test Prism Rain");
        }
        sc.cards(A, Hand, &["Test Prism Light", "Test Prism Study"]);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Prism Light"));
        assert_eq!(s.can_cast("Test Prism Study"), !recolor);
        if !recolor {
            s.cast("Test Prism Study")
                .tap("Swamp", ManaType::Black)
                .pick("convoke", |_, o| {
                    *o == OptionDesc::TapToPay {
                        source,
                        mana: Some(ManaType::White),
                    }
                })
                .pay()
                .pass_all();
            assert!(s.st.object(source).tapped);
            assert_eq!(s.st.player(A).life, 42);
        } else {
            assert_eq!(chars(&s.st, source).colors, [Color::Blue]);
        }
        assert_eq!(color_identity(s.st.card_def(source)), [Color::Green]);
    }
}

#[test]
fn do_not_infer_an_exception_without_explicit_evidence() {
    for bad in [
        GUIDE.replace("doesn't affect", "affects"),
        GUIDE.replace("EffectZone$ All", "EffectZone$ Hand"),
        GUIDE.replace("Card.Self", "Creature"),
        GUIDE.replace("SetColor$ All", "SetColor$ All | Condition$ Metalcraft"),
        GUIDE.replace("Types:Creature", "Colors:green\nTypes:Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
