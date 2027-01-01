//! D-2547. One post-replacement owner decision per simultaneous group.
use engine_core::{
    ChoiceKind, DecisionVersion, Event, GameConfig, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CARDS: &[&str] = &[
    "Name:Test Red Tile\nManaCost:1\nTypes:Artifact\nOracle:",
    "Name:Test Blue Tile\nManaCost:1\nTypes:Artifact\nOracle:",
    "Name:Test Shallow Water
ManaCost:0
Types:Instant
A:SP$ Mill | Defined$ Player | NumCards$ 2 | SubAbility$ Life | SpellDescription$ Text.
SVar:Life:DB$ GainLife | Defined$ You | LifeAmount$ 1
Oracle:Text.",
    "Name:Test Distant Water
ManaCost:0
Types:Instant
A:SP$ Mill | NumCards$ 2 | SubAbility$ Again | SpellDescription$ Text.
SVar:Again:DB$ Mill | NumCards$ 2
Oracle:Text.",
    "Name:Test Sandstorm
ManaCost:0
Types:Instant
A:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 2 | SpellDescription$ Text.
Oracle:Each player discards two cards at random.",
    "Name:Test Reflection
ManaCost:0
Types:Instant
A:SP$ Surveil | Amount$ 2 | SpellDescription$ Text.
Oracle:Text.",
    "Name:Test Drift Net
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.",
];
const TILES: [&str; 2] = ["Test Blue Tile", "Test Red Tile"];
const ALL: &str = "Test Shallow Water";

fn scene(version: DecisionVersion) -> Scenario {
    let mut cfg = GameConfig::commander(3);
    cfg.decision_version = version;
    let mut sc = Scenario::new(cfg, forge_test_catalog(CARDS, &[]), 2547);
    sc.turn(B, Step::PrecombatMain);
    for player in [A, B, C] {
        sc.card(player, Graveyard, "Forest");
        sc.cards(player, Library, &TILES);
    }
    sc
}

fn put_second_first(game: &mut Script, owner: PlayerId) {
    assert_eq!(
        (game.kind(), game.who()),
        (ChoiceKind::OrderGraveyard, owner)
    );
    assert_eq!(game.options().len(), 2);
    let cards: Vec<_> = game
        .options()
        .iter()
        .map(|option| {
            let &OptionDesc::Card { card } = option else {
                panic!("expected a graveyard card")
            };
            assert_eq!(game.st.object(card).owner, owner);
            assert_ne!(game.name(card), "Forest");
            card
        })
        .collect();
    for viewer in [A, B, C] {
        assert_eq!(
            player_view(&game.st, viewer).decision.is_some(),
            owner == viewer
        );
    }
    let prior = game.st.state_hash();
    assert!(engine_core::step(&mut game.st, Response::Order(vec![1, 1])).is_err());
    assert_eq!(game.st.state_hash(), prior);
    game.respond(Response::Order(vec![1, 0]));
    let grave = game.st.zones.list(Graveyard, owner);
    assert_eq!(game.name(grave[0]), "Forest");
    let positions = cards
        .iter()
        .map(|id| grave.iter().position(|x| x == id).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(positions[0], positions[1] + 1);
}

#[test]
fn each_owner_orders_only_new_milled_cards_before_the_next_instruction() {
    let mut sc = scene(DecisionVersion::CURRENT);
    sc.card(B, Hand, ALL);
    let mut s = Script::new(sc.build());
    s.cast(ALL).pass_all();
    put_second_first(&mut s, B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for game in [&mut s, &mut saved] {
        assert_eq!(game.st.config.decision_version, DecisionVersion::V3);
        assert_eq!(game.st.player(B).life, 40);
        put_second_first(game, C);
        assert_eq!(game.st.player(B).life, 40);
        put_second_first(game, A);
        assert_eq!(game.st.player(B).life, 41);
        assert!(game.st.stack.is_empty());
        game.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 3);
}

#[test]
fn older_mill_streams_have_no_new_question_even_after_a_save() {
    for version in [DecisionVersion::V1, DecisionVersion::V2] {
        let mut sc = scene(version);
        sc.card(B, Hand, ALL);
        let mut s = Script::new(sc.build());
        s.cast(ALL);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            assert_eq!(game.st.config.decision_version, version);
            game.pass_all();
            assert_eq!(game.kind(), ChoiceKind::Priority);
            assert_eq!(game.st.player(B).life, 41);
            assert_eq!(
                game.count(|e| matches!(e, Event::GraveyardOrdered { .. })),
                0
            );
            assert!(game.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn separate_mill_instructions_are_never_combined() {
    let mut sc = scene(DecisionVersion::CURRENT);
    sc.cards(B, Library, &TILES);
    sc.card(B, Hand, "Test Distant Water");
    let mut s = Script::new(sc.build());
    s.cast("Test Distant Water").pass_all();
    assert_eq!(s.st.zones.list(Library, B).len(), 2);
    put_second_first(&mut s, B);
    assert!(s.st.zones.list(Library, B).is_empty());
    put_second_first(&mut s, B);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 2);
}

#[test]
fn no_order_for_cards_redirected_to_exile() {
    let mut sc = scene(DecisionVersion::CURRENT);
    sc.card(B, Battlefield, "Test Drift Net");
    sc.card(B, Hand, ALL);
    let mut s = Script::new(sc.build());
    s.cast(ALL).pass_all();
    put_second_first(&mut s, B);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.exile.len(), 4);
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 1);
}

#[test]
fn owners_choose_the_order_of_random_discards() {
    let mut sc = scene(DecisionVersion::CURRENT);
    for player in [A, B, C] {
        sc.cards(player, Hand, &TILES);
    }
    sc.card(B, Hand, "Test Sandstorm");
    let mut s = Script::new(sc.build());
    s.cast("Test Sandstorm").pass_all();
    for player in [B, C, A] {
        put_second_first(&mut s, player);
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 3);
}

#[test]
fn a_private_surveil_choice_does_not_set_the_graveyard_order() {
    let mut sc = scene(DecisionVersion::CURRENT);
    sc.card(B, Hand, "Test Reflection");
    let mut s = Script::new(sc.build());
    s.cast("Test Reflection").pass_all();
    assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
    assert!(player_view(&s.st, A).revealed.is_empty());
    s.respond(Response::Pick(vec![0, 1]));
    put_second_first(&mut s, B);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 1);
}
