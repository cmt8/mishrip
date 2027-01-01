//! D-1880. CR 107.3, 608.2d, 701.20 (2026-11-06).
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ocean Bounty";
const FIND: &str = "Name:Test Ocean Bounty\nManaCost:X U\nTypes:Sorcery\n\
A:SP$ DigMultiple | DigNum$ SVar$X/Plus.1 | Reveal$ True | ChangeValid$ Creature,Enchantment | ChangeLater$ True | RememberChanged$ True | ImprintRest$ True | SubAbility$ Move | SpellDescription$ Text.\n\
SVar:Move:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | DestinationAlternative$ Battlefield | DestAltSVar$ X | DestAltSVarCompare$ GE3 | SubAbility$ Bottom\n\
SVar:Bottom:DB$ ChangeZone | Defined$ Imprinted | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\n\
SVar:X:Count$xPaid\nOracle:Reveal the top X plus one cards of your library. Choose a creature card and/or an enchantment card. Put the rest on the bottom in a random order.";
const SWIM: &str = "Test Ocean Fish";
const FOAM: &str = "Test Ocean Foam";
const WAVE: &str = "Test Ocean Wave";
fn scene(cards: &[&str]) -> (Script, Vec<ObjectId>) {
    let defs = [
        FIND,
        "Name:Test Ocean Fish\nManaCost:1\nTypes:Creature Fish\nPT:1/1\nOracle:",
        "Name:Test Ocean Foam\nManaCost:2\nTypes:Enchantment\nOracle:",
        "Name:Test Ocean Wave\nManaCost:2\nTypes:Enchantment Creature Elemental\nPT:1/3\nOracle:",
    ];
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&defs, &[]),
        1880,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 10);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Island"; 6]);
    let ids = sc.cards(A, Library, cards);
    (Script::new(sc.build()), ids)
}
fn pick(s: &mut Script, card: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card });
}

#[test]
fn the_destination_is_shared_and_chosen_only_after_both_categories() {
    let (mut s, cards) = scene(&["Mountain", "Forest", "Island", SWIM, FOAM]);
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("and/or") && text.contains("X is 3 or more") && text.contains("random order"),
        "{text}"
    );
    s.cast(NAME).x(3).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::TakeRevealedType(CardType::Creature));
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==4)),
        1
    );
    pick(&mut s, cards[3]);
    assert_eq!(
        s.kind(),
        ChoiceKind::TakeRevealedType(CardType::Enchantment)
    );
    assert!(s.st.zones.hands[A.index()].is_empty());
    pick(&mut s, cards[4]);
    assert_eq!(s.kind(), ChoiceKind::ChooseGroupDestination);
    assert_eq!(
        s.options(),
        [
            OptionDesc::MoveTo { zone: Hand },
            OptionDesc::MoveTo { zone: Battlefield }
        ]
    );
    assert_eq!(player_view(&s.st, A).revealed.len(), 2);
    let saved = save_json(&s.st);
    for zone in [Hand, Battlefield] {
        let mut g = Script::new(load_json(&saved).unwrap());
        g.pick("zone", |_, o| *o == OptionDesc::MoveTo { zone });
        assert!(g.find(A, zone, SWIM).is_some() && g.find(A, zone, FOAM).is_some());
        let rest = g.st.zones.list(Library, A);
        assert_eq!(rest.len(), 3);
        assert_eq!(rest[2], cards[0]);
        assert!(rest[..2].iter().all(|id| cards[1..3].contains(id)));
    }
}

#[test]
fn one_required_if_possible_no_double_use_and_no_battlefield_below_threshold() {
    let (mut s, cards) = scene(&["Forest", WAVE, FOAM]);
    s.cast(NAME).x(2).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let saved = save_json(&s.st);
    pick(&mut s, cards[1]);
    assert_eq!(s.options(), [OptionDesc::Card { card: cards[2] }]);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Hand, WAVE).is_some() && s.find(A, Library, FOAM).is_some());
    let mut g = Script::new(load_json(&saved).unwrap());
    g.respond(Response::Pick(vec![]));
    assert_eq!(g.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let hash = g.st.state_hash();
    assert!(engine_core::step(&mut g.st, Response::Pick(vec![])).is_err());
    assert_eq!(hash, g.st.state_hash());
    pick(&mut g, cards[1]);
    assert!(g.find(A, Hand, WAVE).is_some());
}

#[test]
fn zero_reveals_one_and_a_short_library_does_not_reduce_x() {
    let (mut s, cards) = scene(&["Island", SWIM]);
    s.cast(NAME).x(0).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    pick(&mut s, cards[1]);
    assert!(s.find(A, Hand, SWIM).is_some());
    let (mut g, ids) = scene(&[FOAM]);
    g.cast(NAME).x(4).pay().pass_all();
    pick(&mut g, ids[0]);
    g.pick("enter", |_, o| {
        *o == OptionDesc::MoveTo { zone: Battlefield }
    });
    assert!(g.find(A, Battlefield, FOAM).is_some());
    let (mut miss, _) = scene(&["Forest", "Island", "Mountain"]);
    miss.cast(NAME).x(4).pay().pass_all();
    assert_eq!(miss.kind(), ChoiceKind::Priority);
    assert_eq!(miss.st.zones.list(Library, A).len(), 3);
}
#[test]
fn altered_choice_or_memory_chains_are_rejected() {
    for bad in [
        FIND.replace("Creature,Enchantment", "Land,Land"),
        FIND.replace("Creature,Enchantment", "Land,Instant"),
        FIND.replace("Plus.1", "Plus.2"),
        FIND.replace("GE3", "LT3"),
        FIND.replace("ChangeLater$ True", "ChangeLater$ False"),
        FIND.replace("RandomOrder$ True", "RandomOrder$ False"),
        FIND.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
