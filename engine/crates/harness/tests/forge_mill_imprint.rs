//! D-2246. See docs/rules-notes/d2246-mill-and-recover.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Harborfall Voyage";
const VOYAGE: &str = "Name:Test Harborfall Voyage\nManaCost:0\nTypes:Enchantment Saga\n\
K:Chapter:4:See,See,See,Fare\n\
SVar:See:DB$ Mill | NumCards$ 3 | Defined$ You | Imprint$ True | SubAbility$ Keep | SpellDescription$ Text.\n\
SVar:Keep:DB$ ChangeZone | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Card.Historic+YouOwn+IsImprinted | Hidden$ True | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearImprinted$ True\n\
SVar:Fare:DB$ Effect | StaticAbilities$ Rule | SpellDescription$ Text.\n\
SVar:Rule:Mode$ ReduceCost | ValidCard$ Card.Historic | Type$ Spell | Activator$ You | Amount$ 2\nOracle:Text.";
const RELIC: &str = "Name:Test Harborfall Spire\nManaCost:2\nTypes:Artifact\nOracle:";
const HERO: &str =
    "Name:Test Harborfall Captain\nManaCost:2\nTypes:Legendary Creature Human\nPT:1/2\nOracle:";
const BAND: &str = "Name:Test Harborfall Crew\nManaCost:1\nTypes:Creature Human\nPT:1/1\nOracle:";
const DOUBLE: &str = "Name:Test Harborfall Peak\nManaCost:3\nTypes:Legendary Artifact\nOracle:";
const COLOR: &str = "Name:Test Harborfall Wave\nManaCost:U\nTypes:Artifact\nOracle:";
const TALE: &str = "Name:Test Harborfall Passage\nManaCost:2\nTypes:Enchantment Saga\n\
K:Chapter:2:Life,Life\n\
SVar:Life:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ADVANCE: &str = "Name:Test Harborfall Page\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Harborfall Gust\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[VOYAGE, RELIC, HERO, BAND, DOUBLE, COLOR, TALE, ADVANCE, ASH],
            &[],
        ),
        2246,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn a_chapter_only_offers_its_own_public_historic_results_including_exile() {
    for exile in [false, true] {
        let mut sc = scene();
        sc.cards(
            A,
            Hand,
            &[NAME, "Test Harborfall Page", "Test Harborfall Page"],
        );
        sc.cards(
            A,
            Library,
            &[
                "Test Harborfall Wave",
                "Forest",
                "Test Harborfall Crew",
                "Test Harborfall Captain",
                "Test Harborfall Passage",
                "Test Harborfall Spire",
            ],
        );
        sc.card(A, Graveyard, "Test Harborfall Peak");
        sc.card(A, Exile, "Test Harborfall Peak");
        if exile {
            sc.card(B, Battlefield, "Test Harborfall Gust");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all().keep_graveyard_order();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 3);
        let at = if exile { Exile } else { Graveyard };
        for name in [
            "Test Harborfall Captain",
            "Test Harborfall Passage",
            "Test Harborfall Spire",
        ] {
            let id = s.find(A, at, name).unwrap();
            assert!(s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id)));
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let tale = s.find(A, at, "Test Harborfall Passage").unwrap();
        s.pick(
            "take the Saga",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==tale),
        );
        assert!(s.find(A, Hand, "Test Harborfall Passage").is_some());
        for expected in [2, 3] {
            s.cast("Test Harborfall Page")
                .target(NAME)
                .pass_all()
                .pass_all()
                .keep_graveyard_order();
            if expected == 2 {
                let wave = s.find(A, at, "Test Harborfall Wave").unwrap();
                assert_eq!(s.options(), [OptionDesc::Card { card: wave }]);
                s.respond(Response::Pick(Vec::new()));
                assert!(s.find(A, at, "Test Harborfall Wave").is_some());
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            let id = s.find(A, Battlefield, NAME).unwrap();
            assert_eq!(s.st.object(id).counters_of(CounterKind::LORE), expected);
        }
    }
}

#[test]
fn final_chapter_discount_survives_the_saga_and_expires_at_end_of_turn() {
    let mut sc = scene();
    let saga = sc.card(A, Battlefield, NAME);
    sc.counters(saga, CounterKind::LORE, 3);
    sc.cards(
        A,
        Hand,
        &[
            "Test Harborfall Page",
            "Test Harborfall Spire",
            "Test Harborfall Passage",
            "Test Harborfall Captain",
            "Test Harborfall Crew",
            "Test Harborfall Peak",
            "Test Harborfall Wave",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(saga)).join(" ").to_lowercase();
    assert!(
        text.contains("historic") && text.contains("milled cards"),
        "{text}"
    );
    assert!(!s.can_cast("Test Harborfall Spire"));
    s.cast("Test Harborfall Page")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.can_cast("Test Harborfall Passage"));
    for name in [
        "Test Harborfall Crew",
        "Test Harborfall Peak",
        "Test Harborfall Wave",
    ] {
        assert!(!s.can_cast(name), "{name}");
    }
    for name in ["Test Harborfall Spire", "Test Harborfall Captain"] {
        s.cast(name).pass_all();
    }
    for _ in 0..64 {
        if s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
            && s.st.turn.turn_number > 1
        {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.turn.active, A);
    assert!(!s.can_cast("Test Harborfall Passage"));
}

#[test]
fn other_scopes_and_uncleared_or_ambiguous_choices_stay_blocked() {
    for bad in [
        VOYAGE.replace("Defined$ You", "Defined$ Player"),
        VOYAGE.replace("NumCards$ 3", "NumCards$ X"),
        VOYAGE.replace("Imprint$ True", "Imprint$ False"),
        VOYAGE.replace("+IsImprinted", ""),
        VOYAGE.replace("Card.Historic", "Land,Card.Historic"),
        VOYAGE.replace("ClearImprinted$ True", "ClearRemembered$ True"),
        VOYAGE.replace("Optional$ True", "Optional$ False"),
        VOYAGE.replace(
            "ValidCard$ Card.Historic",
            "ValidCard$ Card.Historic,Creature",
        ),
        VOYAGE.replace("Amount$ 2", "Amount$ X"),
        VOYAGE.replace("Activator$ You", "Activator$ Opponent"),
        VOYAGE.replace("Hidden$ True", "FutureConstraint$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
