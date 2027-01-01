//! D-2250. See docs/rules-notes/d2250-hand-entry-slots.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    seat_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test New Paths";
const SPELL: &str = "Name:Test New Paths\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Charm | Choices$ Pay,Recover\n\
SVar:Pay:DB$ Sacrifice | SacValid$ Creature | RememberSacrificed$ True | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Take:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card.Creature | SubAbility$ Place\n\
SVar:Place:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ EACH Creature & Land | ConditionDefined$ Remembered | ConditionPresent$ Card.Creature | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Recover:DB$ ChangeZone | TargetMin$ 1 | TargetMax$ 2 | ValidTgts$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Choose one —\\n• Test. If you do, draw a card.\\n• Test.";
const CAT: &str = "Name:Test Vale Cat\nManaCost:2\nTypes:Creature Cat\nPT:2/1\nOracle:";
const BOTH: &str =
    "Name:Test Vale Bird\nManaCost:no cost\nTypes:Land Creature Bird\nPT:1/2\nOracle:";
const BEAR: &str = "Name:Test Vale Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const FLEX: &str = "Test Vale Bird";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, CAT, BOTH, BEAR], &[]),
        2250,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.library(B, "Forest", 6);
    sc.library(A, FLEX, 6);
    sc.card(B, Battlefield, "Test Vale Cat");
    sc
}

fn choose(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}

fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::Card { card: id })
}

#[test]
fn cr_118_12_no_creature_is_legal_at_cast_and_stops_the_draw() {
    let mut s = Script::new(scene().build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("a creature card and/or a land card from your hand"),
        "{text}"
    );
    s.cast(NAME).mode(0).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, FLEX).is_none());
    assert!(s.find(B, Battlefield, "Test Vale Cat").is_some());
}

#[test]
fn cr_305_4_choose_after_drawing_and_assign_a_dual_type_card_to_either_slot_on_reload() {
    let mut sc = scene();
    sc.st.players[A.index()].lands_played_this_turn = 1;
    let cost = sc.card(A, Battlefield, "Test Vale Bear");
    let cat = sc.card(A, Hand, "Test Vale Cat");
    let land = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(0).pay().pass_all();
    choose(&mut s, cost);
    assert!(s.find(A, Graveyard, "Test Vale Bear").is_some());
    let dual = s.find(A, Hand, FLEX).unwrap();
    assert_eq!(s.who(), A);
    let original = save_json(&s.st);
    choose(&mut s, dual);
    assert!(offered(&s, land) && offered(&s, cat) && !offered(&s, dual));
    assert!(s.find(A, Battlefield, FLEX).is_none());
    let mut other = Script::new(load_json(&original).unwrap());
    choose(&mut other, cat);
    for seat in [Seat::Player(B), Seat::Spectator] {
        assert_eq!(seat_view(&s.st, seat), seat_view(&other.st, seat));
    }
    for partner in [cat, land] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        choose(&mut g, partner);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.find(A, Battlefield, FLEX).is_some());
        assert!(g.find(A, Battlefield, &s.name(partner)).is_some());
        assert_eq!(g.st.player(A).lands_played_this_turn, 1);
        assert_eq!(
            g.count(|e| matches!(e, Event::SearchedLibrary { .. } | Event::Shuffled { .. })),
            0
        );
    }
}

#[test]
fn cr_608_2d_sacrifice_is_mandatory_but_hand_entry_is_optional_and_each_slot_is_unique() {
    for pick in [None, Some("Forest"), Some("Test Vale Cat")] {
        let mut sc = scene();
        let cost = sc.card(A, Battlefield, "Test Vale Bear");
        sc.card(A, Battlefield, "Test Vale Cat");
        sc.cards(
            A,
            Hand,
            &["Test Vale Cat", "Test Vale Bear", "Forest", "Forest", NAME],
        );
        let mut s = Script::new(sc.build());
        s.cast(NAME).mode(0).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options().len(), 2);
        choose(&mut s, cost);
        assert_eq!(s.options().len(), 5);
        if let Some(name) = pick {
            let id = s.find(A, Hand, name).unwrap();
            choose(&mut s, id);
            assert_eq!(s.options().len(), 3);
            assert!(s.options().iter().all(|o|matches!(o,OptionDesc::Card {card} if s.name(*card)==FLEX || (s.name(*card)=="Forest")!=(name=="Forest"))));
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            6 - usize::from(pick.is_some())
        );
    }
}

#[test]
fn cr_601_2c_the_other_mode_requires_one_or_two_distinct_permanent_cards_in_your_graveyard() {
    for take_both in [false, true] {
        let mut sc = scene();
        let land = sc.card(A, Graveyard, "Forest");
        let cat = sc.card(A, Graveyard, "Test Vale Cat");
        sc.card(A, Graveyard, NAME);
        sc.card(B, Graveyard, "Test Vale Bear");
        let mut s = Script::new(sc.build());
        s.cast(NAME).mode(1);
        assert_eq!(s.options().len(), 2);
        s.target_object(land);
        assert!(
            !s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==land))
        );
        if take_both {
            s.target_object(cat);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        assert!(s.find(A, Hand, "Forest").is_some());
        assert_eq!(s.find(A, Hand, "Test Vale Cat").is_some(), take_both);
    }
}

#[test]
fn cr_118_12_a_redirected_sacrifice_still_pays_once() {
    const EXILE: &str = "Name:Test Vale Rule\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, CAT, EXILE], &[]),
        2250,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    sc.library(B, "Forest", 6);
    sc.card(A, Hand, NAME);
    sc.card(B, Battlefield, "Test Vale Rule");
    let cost = sc.card(A, Battlefield, "Test Vale Cat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(0).pay().pass_all();
    choose(&mut s, cost);
    assert!(s.find(A, Exile, "Test Vale Cat").is_some());
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn cr_608_2d_a_second_entry_cannot_provide_an_aura_host_for_the_group() {
    const AURA: &str = "Name:Test Vale Polish\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Artifact\nOracle:Text.";
    const TOOL: &str = "Name:Test Vale Rod\nManaCost:1\nTypes:Artifact\nOracle:";
    let spell = SPELL.replace("EACH Creature & Land", "EACH Artifact & Enchantment");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&spell, CAT, AURA, TOOL], &[]),
        2250,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    sc.library(B, "Forest", 6);
    sc.card(A, Hand, NAME);
    let tool = sc.card(A, Hand, "Test Vale Rod");
    let aura = sc.card(A, Hand, "Test Vale Polish");
    let cost = sc.card(A, Battlefield, "Test Vale Cat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(0).pay().pass_all();
    choose(&mut s, cost);
    assert!(!offered(&s, aura));
    choose(&mut s, tool);
    assert!(!offered(&s, aura));
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Hand, "Test Vale Polish").is_some());
    assert!(s.find(A, Battlefield, "Test Vale Rod").is_some());
}

#[test]
fn reject_unrelated_memories_incomplete_costs_and_incompatible_slot_types() {
    for (from, to) in [
        ("SacValid$ Creature", "SacValid$ Permanent"),
        (
            "ConditionPresent$ Card.Creature",
            "ConditionPresent$ Card.Land",
        ),
        ("Origin$ Hand", "Origin$ Exile"),
        ("Optional$ True", "Optional$ False"),
        ("EACH Creature & Land", "EACH Creature & Instant"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let bad = SPELL.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
