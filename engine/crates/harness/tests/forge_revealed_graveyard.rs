//! D-1376. Count only revealed cards that actually reached the graveyard.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGE: &str = "Name:Test Archive Sage\nManaCost:3 U\nTypes:Legendary Planeswalker Sage\nLoyalty:4\n\
A:AB$ Dig | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | Defined$ You | DigNum$ 3 | Reveal$ True | ChangeNum$ Any | ChangeValid$ Card.Legendary | DestinationZone2$ Graveyard | RememberRevealed$ True | SubAbility$ Reward | SpellDescription$ Text.\n\
SVar:Reward:DB$ Token | TokenScript$ c_a_test_folio | TokenAmount$ N | TokenOwner$ You | SubAbility$ Clear\n\
SVar:N:Count$ValidGraveyard Card.IsRemembered\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
Oracle:[-1]: Reveal the top three cards of your library. Take any number of legendary cards into your hand. Put the rest into your graveyard and create that many Folio tokens.";
const LENS: &str = "Name:Test Lens\nManaCost:1\nTypes:Legendary Artifact\nOracle:";
const FIELD: &str = "Name:Test Endless Fog\nManaCost:3\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
Oracle:If a card or token would be put into a graveyard from anywhere, exile it instead.";
const TOKEN: (&str, &str) = (
    "c_a_test_folio",
    "Name:Test Folio\nManaCost:no cost\nTypes:Artifact\nOracle:",
);

fn board(replace: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SAGE, LENS, FIELD], &[TOKEN]),
        1376,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 12);
    let walker = sc.card(A, Battlefield, "Test Archive Sage");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 4);
    sc.card(A, Graveyard, "Test Lens");
    if replace {
        sc.card(B, Battlefield, "Test Endless Fog");
    }
    sc
}

#[test]
fn cr_614_6_an_exiled_remainder_never_counts() {
    for replace in [false, true] {
        for chosen in 0..=2 {
            let mut sc = board(replace);
            let group = sc.cards(A, Library, &["Test Lens", "Island", "Test Lens"]);
            let mut s = Script::new(sc.build());
            let id = s.find(A, Battlefield, "Test Archive Sage").unwrap();
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("cards put into a graveyard this way"),
                "{text}"
            );
            s.activate("Test Archive Sage").pass_all();
            assert!(matches!(
                s.decision().prim,
                Primitive::PickN { min: 0, max: 2, .. }
            ));
            assert!(
                s.options()
                    .iter()
                    .all(|o| matches!(o,OptionDesc::Card{card} if *card!=group[1]))
            );
            assert_eq!(
                s.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==3)),
                1
            );
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.respond(Response::Pick((0..chosen).collect()));
            let count = if replace { 0 } else { 3 - chosen };
            if count > 1 {
                assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
                assert_eq!(s.options().len(), count);
                s.respond(Response::Order((0..count).rev().collect()));
            }
            assert_eq!(s.st.zones.list(Hand, A).len(), chosen);
            assert_eq!(s.st.zones.list(Graveyard, A).len(), 1 + count);
            assert_eq!(s.st.zones.exile.len(), 3 - chosen - count);
            assert_eq!(
                s.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| s.name(id) == "Test Folio")
                    .count(),
                count
            );
        }
    }
}

#[test]
fn cr_609_3_empty_and_short_libraries() {
    for n in 0..=2 {
        let mut sc = board(false);
        sc.library(A, "Forest", n);
        let mut s = Script::new(sc.build());
        s.activate("Test Archive Sage").pass_all();
        if n == 2 {
            assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
            s.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(s.st.zones.list(Graveyard, A).len(), 1 + n);
        assert_eq!(s.st.zones.battlefield.len(), 1 + n);
    }
}

#[test]
fn no_unbound_memory_or_unrelated_reward() {
    for bad in [
        SAGE.replace("RememberRevealed$ True", "RememberChanged$ True"),
        SAGE.replace("Reveal$ True", "Reveal$ False"),
        SAGE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SAGE.replace(
            "Count$ValidGraveyard Card.IsRemembered",
            "Count$RememberedSize",
        ),
        SAGE.replace("DestinationZone2$ Graveyard", "DestinationZone2$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
