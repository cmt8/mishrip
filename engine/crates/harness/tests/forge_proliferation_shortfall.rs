//! D-1750. See docs/rules-notes/d1750-proliferation-shortfall.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GROW:&str="Name:Test Frond
ManaCost:0
Types:Sorcery
A:SP$ Dig | DigNum$ 3 | ChangeNum$ 2 | ChangeValid$ Land | Optional$ True | DestinationZone$ Battlefield | Tapped$ True | RestRandomOrder$ True | RememberChanged$ True | SubAbility$ More | SpellDescription$ Text.
SVar:More:DB$ Proliferate | Amount$ Number$2/Minus.Planted | SubAbility$ Clear
SVar:Planted:Count$RememberedSize
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Look at the top three cards of your library. Put up to two lands from among them onto the battlefield tapped and the rest on the bottom in random order. Proliferate once per missing land.";
const HILL: &str =
    "Name:Test Walking Ridge\nManaCost:no cost\nTypes:Land Creature Giant\nPT:3/4\nOracle:";
const WARD:&str="Name:Test Fog Seal
ManaCost:2
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Divert | Description$ Text.
SVar:Divert:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True
Oracle:Text.";
const DOUBLE:&str="Name:Test Fern Echo
ManaCost:2
Types:Enchantment
R:Event$ Proliferate | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ Num | VarValue$ ReplaceCount$Num/Twice
Oracle:If you would proliferate, proliferate twice instead.";

#[test]
fn subtract_actual_entries_even_when_a_chosen_card_was_diverted() {
    for (take, divert, double) in [
        (0, false, false),
        (1, false, false),
        (2, false, false),
        (2, true, false),
        (2, true, true),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[GROW, HILL, WARD, DOUBLE], &[]),
            1750,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.library(B, "Island", 5);
        let dial = sc.card(A, Battlefield, "Forest");
        sc.counters(dial, CounterKind::CHARGE, 1);
        if divert {
            sc.card(B, Battlefield, "Test Fog Seal");
        }
        if double {
            sc.card(A, Battlefield, "Test Fern Echo");
        }
        let spell = sc.card(A, Hand, "Test Frond");
        let deck = sc.cards(
            A,
            Library,
            &["Island", "Mountain", "Test Walking Ridge", "Test Frond"],
        );
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("proliferate") && words.contains("difference"),
            "{words}"
        );
        s.cast("Test Frond").pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Pick((0..take).collect()));
        let times = (2 - take + usize::from(divert)) * if double { 2 } else { 1 };
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert_eq!(g.st.zones.list(Library, A).len(), 4 - take);
            assert_eq!(g.st.zones.list(Library, A).last(), Some(&deck[0]));
            assert_eq!(g.find(A, Exile, "Test Walking Ridge").is_some(), divert);
            if take == 2 {
                assert!(
                    g.st.object(g.find(A, Battlefield, "Mountain").unwrap())
                        .tapped
                );
            }
            for _ in 0..times {
                assert_eq!(g.kind(), ChoiceKind::Proliferate);
                g.pick("charge", |_, o| *o == OptionDesc::Card { card: dial });
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(
                g.st.object(dial).counters_of(CounterKind::CHARGE),
                1 + times as u32
            );
        }
    }
}

#[test]
fn reject_unrelated_memory_different_bounds_and_other_destinations() {
    for bad in [
        GROW.replace("Number$2", "Number$1"),
        GROW.replace("Count$RememberedSize", "Count$CardsInYourHand"),
        GROW.replace("RememberChanged$ True | ", ""),
        GROW.replace(
            "DestinationZone$ Battlefield | Tapped$ True",
            "DestinationZone$ Hand",
        ),
        GROW.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
