//! D-2515. See docs/rules-notes/d2515-dig-visibility.md.
use card_model::{ManaType, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "Test Distant Windows";
const GUIDE: &str =
    "Name:Test Elder Guide\nManaCost:1\nTypes:Legendary Creature Human\nPT:1/1\nOracle:";
const SMALL: &str = "Name:Test Double Bell\nManaCost:4\nTypes:Legendary Artifact\nOracle:";
const LARGE: &str = "Name:Test Heavy Bell\nManaCost:5\nTypes:Legendary Artifact\nOracle:";
const ORDINARY: &str = "Name:Test Plain Bell\nManaCost:1\nTypes:Artifact\nOracle:";
const RELIC: &str = "Name:Test Doorway\nManaCost:X\nTypes:Legendary Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
 Oracle:If a card would go to a graveyard, exile it instead.";
const ASH: &str = "Name:Test Drifting Ash\nManaCost:0\nTypes:Artifact\n\
 R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
 Oracle:If this card would go to a graveyard, exile it instead.";
const FIELD: &str = "Name:Test Distant Windows\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 3 | ChangeNum$ 1 | ChangeValid$ Land | DestinationZone$ Battlefield | Tapped$ True | DestinationZone2$ Graveyard | SpellDescription$ Text.\n\
 Oracle:Reveal the top three cards of your library. Put a land card from among them onto the battlefield tapped and the rest into your graveyard.";
const HAND: &str = "Name:Test Distant Windows\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 3 | ChangeNum$ Any | ChangeValid$ Creature,Land | RestRandomOrder$ True | DestinationZone$ Hand | SpellDescription$ Text.\n\
 Oracle:Reveal the top three cards of your library. Put any number of creature and/or land cards from among them into your hand and the rest on the bottom of your library in a random order.";

fn private(valid: &str, kinds: &str) -> String {
    format!(
        "Name:{KEY}\nManaCost:X\nTypes:Legendary Sorcery\n\
        A:SP$ Dig | DigNum$ X | Reveal$ True | ChangeNum$ Any | ChangeValid$ {valid} | DestinationZone$ Battlefield | DestinationZone2$ Graveyard | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nOracle:Look at the top X cards of your library. You may put any number of {kinds} cards with mana value X or less from among them onto the battlefield. Put the rest into your graveyard."
    )
}
fn choice() -> String {
    private(
        "Land,Permanent.Legendary+cmcLEX",
        "land and/or legendary permanent",
    )
}

fn scene(text: &str) -> Scenario {
    let c = forge_test_catalog(&[text, GUIDE, SMALL, LARGE, ORDINARY, RELIC, ASH], &[]);
    let mut s = Scenario::new(GameConfig::commander(2), c, 2515);
    s.library(A, "Island", 6);
    s.library(B, "Forest", 6);
    s.card(A, Hand, KEY);
    s.st.players[0].mana_pool.add(ManaType::Colorless, 4);
    s
}

#[test]
fn a_private_choice_cannot_advertise_the_matches() {
    let mut before = Vec::new();
    for name in ["Test Double Bell", "Test Heavy Bell"] {
        let mut s = scene(&choice());
        s.cards(
            A,
            Library,
            &[
                name,
                "Test Plain Bell",
                "Test Heavy Bell",
                "Test Plain Bell",
            ],
        );
        assert!(!Script::new(scene(&choice()).build()).can_cast(KEY));
        s.card(A, Battlefield, "Test Elder Guide");
        let initial = s.build();
        let mut g = Script::new(initial.clone());
        g.cast(KEY).x(4).pay().pass_all();
        assert_eq!(g.kind(), ChoiceKind::ChooseCards);
        assert_eq!(g.options().len(), usize::from(name == "Test Double Bell"));
        assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 0);
        before.push((
            player_view(&g.st, B),
            EventView::new(&initial, Seat::Spectator).redact(&g.events),
        ));
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.kind(), ChoiceKind::OrderGraveyard);
        assert_eq!(g.options().len(), 4);
    }
    assert_eq!(before[0], before[1]);
}

#[test]
fn spell_x_bounds_each_card_and_the_owner_orders_the_actual_remainder() {
    let mut s = scene(&choice());
    s.card(A, Battlefield, "Test Elder Guide");
    let looked = s.cards(
        A,
        Library,
        &[
            "Forest",
            "Test Heavy Bell",
            "Test Double Bell",
            "Test Plain Bell",
        ],
    );
    let mut g = Script::new(s.build());
    g.cast(KEY).x(4).pay().pass_all();
    assert_eq!(g.options().len(), 2);
    for id in [looked[0], looked[2]] {
        assert!(g.options().contains(&OptionDesc::Card { card: id }));
    }
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        game.respond(Response::Pick(vec![0, 1]));
        assert!(game.find(A, Battlefield, "Forest").is_some());
        assert!(game.find(A, Battlefield, "Test Double Bell").is_some());
        assert_eq!(game.kind(), ChoiceKind::OrderGraveyard);
        assert_eq!(game.who(), A);
        let ordered: Vec<_> = game
            .options()
            .iter()
            .rev()
            .map(|o| match o {
                OptionDesc::Card { card } => *card,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(ordered.len(), 2);
        game.respond(Response::Order(vec![1, 0]));
        assert_eq!(&game.st.zones.list(Graveyard, A)[..2], ordered.as_slice());
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(game.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}

#[test]
fn selected_permanents_enter_before_the_graveyard_instruction() {
    for (valid, kinds) in [
        ("Permanent.Legendary+cmcLEX", "legendary permanent"),
        ("Permanent.cmcLEX", "permanent"),
    ] {
        let mut s = scene(&private(valid, kinds));
        s.card(A, Battlefield, "Test Elder Guide");
        let id = s.card(A, Library, "Test Doorway");
        s.cards(A, Library, &["Test Heavy Bell", "Test Heavy Bell"]);
        let mut g = Script::new(s.build());
        g.cast(KEY).x(3).pay().pass_all();
        assert_eq!(g.options(), [OptionDesc::Card { card: id }]);
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(A, Battlefield, "Test Doorway").is_some());
        assert_eq!(
            g.st.zones
                .list(Exile, A)
                .iter()
                .filter(|&&id| g.name(id) == "Test Heavy Bell")
                .count(),
            2
        );
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn public_land_choice_must_take_one_and_replacements_precede_ordering() {
    let mut s = scene(FIELD);
    let group = s.cards(A, Library, &["Forest", "Plains", "Test Drifting Ash"]);
    let start = s.build();
    let mut g = Script::new(start.clone());
    g.cast(KEY).pay().pass_all();
    assert_eq!(g.kind(), ChoiceKind::ChooseCards);
    let events = EventView::new(&start, Seat::Player(B)).redact(&g.events);
    assert!(events.iter().any(|e|matches!(e,Event::Revealed{cards,..}if cards.len()==3&&group.iter().all(|id|cards.contains(id)))));
    assert!(g.decision().validate(&Response::Pick(vec![])).is_err());
    g.pick("take land", |_, o| {
        *o == OptionDesc::Card { card: group[0] }
    });
    assert!(
        g.st.object(g.find(A, Battlefield, "Forest").unwrap())
            .tapped
    );
    assert!(g.find(A, Exile, "Test Drifting Ash").is_some());
    assert!(g.find(A, Graveyard, "Plains").is_some());
    assert_eq!(g.kind(), ChoiceKind::Priority);
}

#[test]
fn reveal_the_entire_group_before_collecting_a_subset() {
    for (valid, kinds) in [
        ("Creature,Land", "creature and/or land"),
        ("Human", "Human"),
    ] {
        let card = HAND
            .replace("Creature,Land", valid)
            .replace("creature and/or land", kinds);
        let mut s = scene(&card);
        let ids = s.cards(
            A,
            Library,
            &["Forest", "Test Elder Guide", "Test Plain Bell"],
        );
        let mut g = Script::new(s.build());
        let def = g.st.catalog.get(g.st.catalog.find(KEY).unwrap());
        let text = rules_text(def).join(" ").to_lowercase();
        assert!(
            text.contains("reveal the top three") && text.contains("random order"),
            "{text}"
        );
        g.cast(KEY).pay().pass_all();
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==3)),
            1
        );
        assert_eq!(g.options().len(), if valid == "Human" { 1 } else { 2 });
        g.pick("take", |_, o| *o == OptionDesc::Card { card: ids[1] });
        assert!(g.find(A, Hand, "Test Elder Guide").is_some());
        assert_eq!(g.st.zones.list(Library, A).len(), 8);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn reject_inconsistent_counts_destinations_filters_and_visibility() {
    for bad in [
        choice().replace("Look at", "You may look at"),
        choice().replace("mana value X", "mana value 3"),
        choice().replace("ChangeNum$ Any", "ChangeNum$ 1"),
        choice().replace("Legendary+cmcLEX", "Legendary+cmcLE3"),
        choice().replace("DestinationZone2$ Graveyard", "DestinationZone2$ Exile"),
        FIELD.replace("Tapped$ True", "Tapped$ False"),
        FIELD.replace("Tapped$ True | ", ""),
        FIELD.replace("DigNum$ 3", "DigNum$ 4"),
        HAND.replace("Creature,Land", "Creature,Artifact"),
        HAND.replace("Reveal the top", "You may reveal the top"),
        HAND.replace("Reveal the top", "Do not reveal the top"),
        HAND.replace("in a random order.", "in a random order. Then draw a card."),
        HAND.replace("ChangeNum$ Any", "ChangeNum$ All"),
        HAND.replace("DigNum$ 3", "DigNum$ 3 | Reveal$ False"),
        HAND.replace("DigNum$ 3", "DigNum$ 3 | Reveal$ True | NoReveal$ False"),
        FIELD.replace("Tapped$ True", "Reveal$ True | Tapped$ False"),
        HAND.replace("RestRandomOrder$ True", "RestRandomOrder$ False"),
        HAND.replace("DigNum$ 3", "DigNum$ 3 | SubAbility$ More")
            + "\nSVar:More:DB$ Draw | NumCards$ 1",
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
