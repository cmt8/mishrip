//! D-743. See docs/rules-notes/d743-choose-card-name.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json,
    script::Script,
    text::{decision_prompt, option_line},
};
use std::sync::Arc;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Long Odds";
const SPELL: &str = "Name:Test Long Odds\nManaCost:0\nTypes:Instant\n\
 A:SP$ NameCard | Defined$ You | SubAbility$ Skip | SpellDescription$ Text.\n\
 SVar:Skip:DB$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | SubAbility$ Show\n\
 SVar:Show:DB$ DigUntil | Valid$ Card.NamedCard | FoundDestination$ Hand | RevealedDestination$ Exile | ValidDescription$ named card\n\
 Oracle:Choose a card name. Exile the top two cards of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.";
const SPLIT: &str = "Name:Test Day\nManaCost:W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nAlternateMode:Split\nOracle:You gain 2 life.\n\nALTERNATE\n\nName:Test Night\nManaCost:B\nTypes:Sorcery\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 2\nOracle:You lose 2 life.";
const MODAL: &str = "Name:Test North\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test South\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Last Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const FULL: &str = "Test Day // Test Night";
const PET: &str = "Test Last Fox";
const ALIAS: &str = "Test First Fox";
const TOKEN: &str = "Test Token Only";
fn naming(library: &[&str]) -> Script {
    let mut cat = forge_test_catalog(&[SPELL, FOX, SPLIT, MODAL], &[]);
    let it = cat.find(PET).unwrap();
    let mut token = cat.get(it).clone();
    token.name = TOKEN.into();
    token.token = true;
    let entries = Arc::make_mut(&mut cat);
    assert!(entries.add_printing_name(ALIAS.into(), it));
    entries.add(token);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 743);
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, library);
    sc.library(B, "Forest", 9);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("Exile the top two cards"), "{text}");
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCardName);
    assert_eq!(s.who(), A);
    assert_eq!(s.st.zones.libraries[A.index()].len(), library.len());
    assert!(s.st.zones.exile.is_empty());
    assert!(player_view(&s.st, B).decision.is_none());
    s
}
fn choose(s: &mut Script, wanted: &str) {
    s.pick(
        "choose a name",
        |_, o| matches!(o,OptionDesc::CardName{name} if name==wanted),
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::Shuffled { .. } | Event::SearchedLibrary { .. }))
    );
}
#[test]
fn menu_depends_only_on_the_public_catalog_and_includes_absent_names() {
    let mut s = naming(&["Forest", PET, "Island"]);
    let other = naming(&["Test North", FULL, "Swamp"]);
    assert_eq!(s.options(), other.options());
    let v = player_view(&s.st, A);
    assert!(decision_prompt(&v, s.decision()).starts_with("Choose a card name"));
    let names: Vec<_> = s.options().iter().map(|o| option_line(&v, o)).collect();
    assert!(names.windows(2).all(|a| a[0] < a[1]));
    for n in [
        "Test Day",
        "Test Night",
        "Test North",
        "Test South",
        ALIAS,
        PET,
    ] {
        assert!(names.iter().any(|a| a == n), "{n}");
    }
    for n in [TOKEN, FULL] {
        assert!(!names.iter().any(|a| a == n));
    }
    choose(&mut s, "Test Night");
    assert!(s.st.zones.libraries[A.index()].is_empty());
    assert!(s.st.zones.hands[A.index()].is_empty());
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.st.result.is_none());
}
#[test]
fn publish_the_choice_first_and_ignore_the_first_two_exiles() {
    let mut s = naming(&["Island", PET, "Forest", PET, "Swamp"]);
    let reveal: Vec<_> = s.st.zones.libraries[A.index()]
        .iter()
        .rev()
        .skip(2)
        .take(2)
        .copied()
        .collect();
    let start = s.events.len();
    let mut observer = EventView::new(&s.st, Seat::Spectator);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, ALIAS);
        assert!(g.find(A, Hand, PET).is_some());
        assert!(g.find(A, Exile, PET).is_some());
        assert_eq!(g.st.zones.exile.len(), 3);
        assert_eq!(g.st.zones.libraries[A.index()].len(), 1);
        assert!(g.find(A, Library, "Island").is_some());
    }
    assert_eq!(&s.events[start..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert!(
        matches!(saved.events.first(),Some(Event::CardNameChosen{player:A,name,..}) if name==ALIAS)
    );
    assert!(
        saved
            .events
            .iter()
            .any(|e| matches!(e,Event::Revealed{player:A,cards} if *cards==reveal))
    );
    let redacted = observer.redact(&saved.events);
    assert!(
        redacted
            .iter()
            .any(|e| matches!(e,Event::CardNameChosen{player:A,name,..} if name==ALIAS))
    );
}
#[test]
fn both_split_names_match_in_a_library_but_only_the_front_of_a_modal_card_does() {
    for (card, chosen, found) in [
        (FULL, "Test Day", true),
        (FULL, "Test Night", true),
        ("Test North", "Test North", true),
        ("Test North", "Test South", false),
    ] {
        let mut s = naming(&[card, "Island", "Forest"]);
        choose(&mut s, chosen);
        assert_eq!(s.find(A, Hand, card).is_some(), found);
        assert_eq!(s.find(A, Exile, card).is_some(), !found);
    }
}
#[test]
fn a_short_library_never_draws_or_reveals_the_initial_batch() {
    let mut s = naming(&[PET]);
    choose(&mut s, PET);
    assert!(s.find(A, Exile, PET).is_some());
    assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    assert!(s.st.result.is_none());
}
#[test]
fn do_not_lose_name_restrictions_or_change_the_destination() {
    for bad in [
        SPELL.replace("NameCard |", "NameCard | ValidCards$ Creature |"),
        SPELL.replace("DigNum$ 2", "DigNum$ X"),
        SPELL.replace(
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
        SPELL.replace("Defined$ You", "Defined$ Opponent"),
        SPELL.replace("Card.NamedCard", "Card.nonLand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
