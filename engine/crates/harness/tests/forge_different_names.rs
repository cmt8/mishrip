//! D-746. See docs/rules-notes/d746-different-names.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEARCH: &str = "Name:Test Thorn Path\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature | ChangeNum$ 2 | Reveal$ True | DifferentNames$ True | SpellDescription$ Text.\nOracle:Search your library for up to two creature cards with different names, reveal them, put them into your hand, then shuffle.";
const LAND: &str = "Name:Test Thorn Trail\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Library | DifferentNames$ True | Destination$ Battlefield | ChangeType$ Land.Basic,Town | ChangeNum$ 2 | Tapped$ True | SpellDescription$ Text.\nOracle:Search your library for up to two basic land cards and/or Town cards with different names, put them onto the battlefield tapped, then shuffle.";
const REVIVE: &str = "Name:Test Thorn Dusk\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Permanent.YouOwn | DifferentNames$ True | ChangeNum$ X | Hidden$ True | SpellDescription$ Text.\nSVar:X:Count$ValidGraveyard Permanent.YouOwn$DifferentCardNames\nOracle:Return any number of permanent cards with different names from your graveyard to the battlefield.";
const FOX: &str = "Name:Test Thorn Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const DOG: &str = "Name:Test Thorn Dog\nManaCost:1\nTypes:Creature Dog\nPT:1/1\nOracle:";
const PLACE: &str = "Name:Test Thorn Town\nManaCost:no cost\nTypes:Land Town\nOracle:";
const PET: &str = "Test Thorn Fox";
const OTHER: &str = "Test Thorn Dog";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEARCH, LAND, REVIVE, FOX, DOG, PLACE], &[]),
        746,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn one_private_search_filters_duplicates_even_across_reload() {
    for take in 0..=2 {
        let mut sc = setup();
        sc.card(A, Hand, "Test Thorn Path");
        let fox = sc.card(A, Library, PET);
        sc.card(A, Library, PET);
        let dog = sc.card(A, Library, OTHER);
        let mut s = Script::new(sc.build());
        s.cast("Test Thorn Path").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 3);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        if take > 0 {
            s.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
            assert_eq!(s.options(), [OptionDesc::Card { card: dog }]);
            assert!(s.st.still_there(fox));
        }
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        let cut = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(if take == 2 { vec![0] } else { vec![] }));
            assert_eq!(g.st.zones.list(Hand, A).len(), take);
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
            assert_eq!(
                g.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==take)),
                usize::from(take > 0)
            );
        }
        assert_eq!(&s.events[cut..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn empty_second_pool_is_still_a_private_search_decision() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Thorn Path");
    sc.cards(A, Library, &[PET, PET]);
    let mut s = Script::new(sc.build());
    s.cast("Test Thorn Path")
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(s.options().is_empty());
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
}
#[test]
fn basic_and_town_enter_tapped_without_an_extra_reveal() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Thorn Trail");
    let town = sc.card(A, Library, "Test Thorn Town");
    let mut s = Script::new(sc.build());
    s.cast("Test Thorn Trail").pay().pass_all();
    s.pick(
        "basic",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
    );
    assert_eq!(s.options(), [OptionDesc::Card { card: town }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.battlefield.len(), 2);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|id| s.st.object(*id).tapped)
    );
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn choose_any_number_in_your_graveyard_without_searching() {
    let mut sc = setup();
    let spell = sc.card(A, Hand, "Test Thorn Dusk");
    let fox = sc.card(A, Graveyard, PET);
    sc.cards(A, Graveyard, &[PET, OTHER, "Forest", "Test Thorn Path"]);
    sc.card(B, Graveyard, OTHER);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("X is the number of different names among permanent cards in your graveyard")
            && text.contains("up to X permanent cards you own with different names"),
        "{text}"
    );
    s.cast("Test Thorn Dusk").pay().pass_all();
    assert_eq!(s.options().len(), 4);
    s.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
    assert_eq!(s.options().len(), 2);
    s.pick(
        "dog",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==OTHER),
    );
    assert!(s.st.still_there(fox));
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.zones.battlefield.len(), 2);
    assert!(s.find(A, Graveyard, PET).is_some());
    assert!(s.find(B, Graveyard, OTHER).is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { .. } | Event::Shuffled { .. })),
        0
    );
}
#[test]
fn reject_mixed_constraints_and_malformed_flags() {
    for value in [
        "False",
        "True | ShareLandType$ True",
        "True | Mandatory$ True",
        "True | AtRandom$ True",
    ] {
        let bad = SEARCH.replace("DifferentNames$ True", &format!("DifferentNames$ {value}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{value}");
    }
}

// D-2224. One random linked card enters per end step.
const ROAD:&str="Name:Test Thorn Road
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Find | TriggerDescription$ Text.
SVar:Find:DB$ ChangeZone | ChangeType$ Land.YouOwn | ChangeNum$ 2 | DifferentNames$ True | Origin$ Library | Destination$ Exile
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Settle | TriggerDescription$ Text.
SVar:Settle:DB$ ChangeZone | Hidden$ True | AtRandom$ True | Tapped$ True | ChangeType$ Card.ExiledWithSource | Origin$ Exile | Destination$ Battlefield
Oracle:Text.";
fn road(cards: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                ROAD,
                "Name:Test Thorn Detour\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Enchantment\nOracle:Text.",
                "Name:Test Thorn Toll\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment\nOracle:Text.",
            ],
            &[],
        ),
        2224,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Library, &["Island", "Forest", "Island"]);
    sc.card(A, Exile, "Mountain");
    sc.cards(A, Hand, &["Test Thorn Road", "Test Thorn Detour"]);
    sc.card(B, Hand, "Test Thorn Toll");
    let mut s = Script::new(sc.build());
    s.cast("Test Thorn Road").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    for &name in cards {
        s.pick(
            "land",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
        );
    }
    if cards.len() < 2 {
        s.respond(Response::Pick(Vec::new()));
    }
    assert_eq!(s.st.zones.exile.len(), cards.len() + 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    s
}
fn reach_end(s: &mut Script, p: PlayerId) {
    for _ in 0..200 {
        if s.st.turn.active == p && s.st.turn.step == Step::End && !s.st.stack.is_empty() {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
    }
    panic!("expected an end step trigger")
}
#[test]
fn replay_random_entry_from_just_the_remaining_group() {
    let mut s = road(&["Island", "Forest"]);
    let id = s.find(A, Battlefield, "Test Thorn Road").unwrap();
    let desc = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        desc.contains("different names") && desc.contains("at random"),
        "{desc}"
    );
    reach_end(&mut s, A);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for left in [2, 1, 1] {
            reach_end(g, A);
            g.pass_all();
            assert_eq!(g.st.zones.exile.len(), left);
            assert!(g.find(A, Exile, "Mountain").is_some());
            assert_eq!(g.st.zones.battlefield.len(), 4 - left);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn changed_controller_puts_the_old_owners_land_into_play_tapped() {
    let mut s = road(&["Island"]);
    let id = s.find(A, Battlefield, "Test Thorn Road").unwrap();
    s.pass()
        .cast("Test Thorn Toll")
        .target_object(id)
        .pass_all();
    reach_end(&mut s, B);
    s.pass_all();
    let land = s.find(A, Battlefield, "Island").unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, land).controller, B);
    assert!(s.st.object(land).tapped);
}
#[test]
fn removing_the_source_does_not_cancel_its_pending_entry() {
    let mut s = road(&["Forest"]);
    reach_end(&mut s, A);
    let id = s.find(A, Battlefield, "Test Thorn Road").unwrap();
    s.cast("Test Thorn Detour")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Thorn Road").is_some());
    assert!(s.find(A, Battlefield, "Forest").is_some());
}
#[test]
fn empty_group_never_uses_an_unrelated_exiled_card() {
    let mut s = road(&[]);
    reach_end(&mut s, A);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(A, Exile, "Mountain").is_some());
    for invalid in [
        ROAD.replace("ValidPlayer$ You", "ValidPlayer$ Player"),
        ROAD.replace("DifferentNames$ True", "DifferentNames$ False"),
        ROAD.replace("Land.YouOwn", "Creature.YouOwn"),
        ROAD.replace("Tapped$ True", "Tapped$ False"),
        ROAD.replace("AtRandom$ True", "AtRandom$ False"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
