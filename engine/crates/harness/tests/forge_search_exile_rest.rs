//! D-1833. A compulsory search over two zones followed by a private order.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ash Archive";
const SEARCH:&str="Name:Test Ash Archive
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | Origin$ Graveyard,Library | Destination$ Library | ChangeType$ Card | ChangeNum$ 3 | Shuffle$ False | SubAbility$ Ash | RememberChanged$ True | Mandatory$ True | SpellDescription$ Text.
SVar:Ash:DB$ ChangeZoneAll | Defined$ You | Origin$ Graveyard,Library | Destination$ Exile | ChangeType$ Card.!IsRemembered | SubAbility$ Order
SVar:Order:DB$ RearrangeTopOfLibrary | Defined$ You | NumCards$ Total | SubAbility$ Tax
SVar:Tax:DB$ LoseLife | LifeAmount$ Loss | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Total:Count$ValidLibrary Card.YouOwn
SVar:Loss:Count$YourLifeTotal/HalfUp
Oracle:Text.";
const BAR: &str = "Name:Test Quiet Window\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Misty Window\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ LimitSearchLibrary | Description$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Ash Collector\nManaCost:2\nTypes:Creature Human\nPT:1/2\n\
 S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You | Description$ Text.\n\
 R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Catch | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Catch:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Give\n\
 SVar:Give:DB$ Effect | Duration$ Permanent | StaticAbilities$ Permit | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True | Description$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEARCH, BAR, LIMIT, STEAL], &[]),
        1833,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, 37);
    sc.card(A, Hand, NAME);
    sc.library(B, "Plains", 6);
    sc.card(B, Graveyard, "Island");
    sc
}
fn positions(s: &Script, ids: &[ObjectId]) -> Vec<usize> {
    ids.iter()
        .map(|card| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Card { card: *card })
                .unwrap()
        })
        .collect()
}
fn answer(s: &mut Script, ids: &[ObjectId]) {
    let picks = positions(s, ids);
    s.respond(if s.kind() == ChoiceKind::ScryOrder {
        Response::Order(picks)
    } else {
        Response::Pick(picks)
    });
}
#[test]
fn one_private_search_then_one_private_order_interleaving_both_zones() {
    let mut sc = scene();
    let library = sc.cards(A, Library, &["Island", "Swamp", "Mountain", "Forest"]);
    let grave = sc.cards(A, Graveyard, &["Plains", "Swamp"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("library and graveyard") && text.contains("half your life, rounded up"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 6);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    assert!(player_view(&s.st, B).decision.is_none());
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut resumed] {
        answer(g, &[library[0], library[2], grave[0]]);
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ScryOrder, A));
        assert!(player_view(&g.st, B).decision.is_none());
        assert_eq!(g.st.player(A).life, 37);
        assert_eq!(g.st.zones.exile.len(), 3);
        assert!(g.find(A, Graveyard, "Plains").is_some());
        assert!(g.find(B, Graveyard, "Island").is_some());
        answer(g, &[library[2], grave[0], library[0]]);
        let plains = g.find(A, Library, "Plains").unwrap();
        assert_ne!(plains, grave[0]);
        assert_eq!(
            g.st.zones.libraries[A.index()],
            [library[0], plains, library[2]]
        );
        assert_eq!(g.st.player(A).life, 18);
        assert_eq!(g.st.player(B).life, 40);
        assert!(g.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::Shuffled { .. } | Event::Revealed { .. })),
        0
    );
    assert_eq!(&s.events[mark..], resumed.events);
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn search_for_a_quantity_finds_as_many_as_possible_even_with_empty_zones() {
    for n in 0..=2 {
        let mut sc = scene();
        let mut ids = vec![];
        if n > 0 {
            ids.push(sc.card(A, Graveyard, "Plains"));
        }
        if n > 1 {
            ids.push(sc.card(A, Library, "Swamp"));
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
        answer(&mut s, &ids);
        if n > 1 {
            answer(&mut s, &ids);
        }
        assert_eq!(s.st.zones.libraries[A.index()].len(), n);
        assert_eq!(s.st.player(A).life, 18);
        assert!(s.st.zones.exile.is_empty());
    }
}
#[test]
fn a_prohibition_preserves_the_graveyard_search_and_other_instructions() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Quiet Window");
    sc.library(A, "Forest", 6);
    sc.card(A, Graveyard, "Mountain");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 0);
    assert_eq!(s.st.zones.exile.len(), 6);
    assert!(s.find(A, Library, "Mountain").is_some());
    assert_eq!(s.st.player(A).life, 18);
}
#[test]
fn a_partial_search_does_not_limit_the_exile_instruction() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Misty Window");
    let bottom = sc.card(A, Library, "Island");
    let rest = sc.cards(A, Library, &["Swamp", "Forest", "Forest", "Forest"]);
    let grave = sc.card(A, Graveyard, "Plains");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.options().len(), 5);
    assert!(!s.options().contains(&OptionDesc::Card { card: bottom }));
    let keep = [grave, rest[0], rest[1]];
    answer(&mut s, &keep);
    answer(&mut s, &keep);
    assert!(s.find(A, Exile, "Island").is_some());
    assert_eq!(s.st.zones.exile.len(), 3);
}
#[test]
fn controlled_search_exiles_the_found_cards_separately() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Ash Collector");
    let lib = sc.cards(A, Library, &["Island", "Mountain", "Swamp"]);
    let grave = sc.card(A, Graveyard, "Plains");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.who(), B);
    answer(&mut s, &[grave, lib[0], lib[1]]);
    assert!(s.st.zones.libraries[A.index()].is_empty());
    assert_eq!(s.st.zones.exile.len(), 4);
    for name in ["Plains", "Island", "Mountain", "Swamp"] {
        let id = s.find(A, Exile, name).unwrap();
        assert_eq!(s.st.object(id).special_exile.is_some(), name != "Swamp");
    }
    assert_eq!(s.st.player(A).life, 18);
}
#[test]
fn reject_optional_filtered_revealed_or_mismatched_instructions() {
    for (from, to) in [
        ("Mandatory$ True", "Mandatory$ False"),
        ("Shuffle$ False", "Shuffle$ True"),
        (
            "ChangeType$ Card | ChangeNum",
            "ChangeType$ Creature | ChangeNum",
        ),
        ("ChangeNum$ 3", "ChangeNum$ 0"),
        ("!IsRemembered", "IsRemembered"),
        ("HalfUp", "HalfDown"),
        ("Card.YouOwn", "Card"),
        ("Mandatory$ True", "Mandatory$ True | Reveal$ True"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&SEARCH.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
