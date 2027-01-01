//! D-649. See docs/rules-notes/d649-land-search-after-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Feather Road";
const ROAD: &str = "Name:Test Feather Road\nManaCost:1\nTypes:Sorcery\n\
A:SP$ ChangeZone | ValidTgts$ Creature.YouDontCtrl | Origin$ Battlefield | Destination$ Exile | RememberLKI$ True | SubAbility$ Tracks | SpellDescription$ Text.\n\
SVar:Tracks:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Map | SubAbility$ Clear\n\
SVar:Map:DB$ ChangeZone | DefinedPlayer$ Player.IsRemembered | ChangeType$ Land.Basic | ChangeNum$ Routes | Optional$ True | Origin$ Library | Destination$ Battlefield | Tapped$ True | ConditionCheckSVar$ Routes | ConditionSVarCompare$ GE1\n\
SVar:Routes:RememberedLKI$Valid Card.RememberedPlayerCtrl\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nK:Overload:2\nOracle:Text.";
const BIRD: &str = "Name:Test Pale Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const OWL: &str = "Test Pale Owl";
const NIGHT: &str =
    "Name:Test Dark Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Hexproof\nOracle:Hexproof";
const PATH: &str = "Name:Test Orchard\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:{T}: Add {C}.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[
                ROAD,
                BIRD,
                NIGHT,
                PATH,
                "Name:Test Bright Wing\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Mutate:1\nOracle:Text.",
                "Name:Test Feather Beam\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        649,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Plains", "Plains", OWL]);
    for p in [A, B, C, D] {
        sc.cards(
            p,
            Library,
            &["Forest", "Island", "Swamp", "Test Orchard", OWL],
        );
    }
    sc
}
fn searches(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::SearchedLibrary{player} if *player==p))
}
fn shuffles(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Shuffled{player} if *player==p))
}
fn options(s: &Script, p: PlayerId, limit: usize) {
    assert_eq!(s.who(), p);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(matches!(s.decision().prim,Primitive::PickN{min:0,max} if max==limit));
    assert_eq!(s.options().len(), 3);
    assert!(s.options().iter().all(
        |o| matches!(o,OptionDesc::Card{card} if matches!(s.name(*card).as_str(),"Island"|"Forest"|"Swamp"))
    ));
    for other in [A, B, C, D] {
        if p != other {
            let v = player_view(&s.st, other);
            assert!(v.decision.is_none() && v.revealed.is_empty());
        }
    }
}
#[test]
fn single_target_has_one_mandatory_search_but_finding_is_optional() {
    let mut sc = setup();
    let bird = sc.card(B, Battlefield, OWL);
    sc.card(C, Battlefield, "Test Dark Owl");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("for each creature exiled this way")
            && words.contains("battlefield tapped")
            && words.contains("Overload"),
        "{words}"
    );
    s.cast(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(bird).pay().pass_all();
    assert!(s.find(C, Battlefield, "Test Dark Owl").is_some());
    options(&s, B, 1);
    s.respond(Response::Pick(vec![]));
    assert_eq!((searches(&s, B), shuffles(&s, B)), (1, 1));
    assert!(s.find(B, Battlefield, "Forest").is_none());
    for p in [A, C, D] {
        assert_eq!((searches(&s, p), shuffles(&s, p)), (0, 0));
    }
}
#[test]
fn overload_uses_last_controllers_in_apnap_order_then_puts_all_the_lands_in_tapped() {
    let mut sc = setup();
    let borrowed = sc.card(B, Battlefield, OWL);
    sc.st.objects.get_mut(&borrowed).unwrap().owner = D;
    sc.card(B, Battlefield, "Test Dark Owl");
    sc.card(C, Battlefield, OWL);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.find(A, Battlefield, OWL).is_some());
    options(&s, B, 2);
    s.respond(Response::Pick(vec![0, 1]));
    options(&s, C, 1);
    assert_eq!(s.st.zones.libraries[1].len(), 5);
    assert_eq!(shuffles(&s, B), 0);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![1]));
        for (p, n) in [(B, 2), (C, 1)] {
            let lands: Vec<_> =
                g.st.zones
                    .battlefield
                    .iter()
                    .map(|&id| g.st.object(id))
                    .filter(|o| o.controller == p)
                    .collect();
            assert_eq!(lands.len(), n);
            assert!(lands.iter().all(|o| o.tapped));
            assert_eq!(shuffles(g, p), 1);
        }
    }
    for p in [A, D] {
        assert_eq!((searches(&s, p), shuffles(&s, p)), (0, 0));
    }
    for p in [B, C] {
        assert_eq!(searches(&s, p), 1);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn no_exiled_creatures_no_search() {
    let mut s = Script::new(setup().build());
    s.cast_with(NAME).pay().pass_all();
    for p in [A, B, C, D] {
        assert_eq!((searches(&s, p), shuffles(&s, p)), (0, 0));
    }
}
#[test]
fn reject_a_different_beneficiary_destination_or_count() {
    for bad in [
        ROAD.replace("Card.RememberedPlayerCtrl", "Card.YouOwn"),
        ROAD.replace("Tapped$ True", "Tapped$ False"),
        ROAD.replace("Land.Basic", "Land"),
        ROAD.replace("Player.IsRemembered", "You"),
        ROAD.replace("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        ROAD.replace("Destination$ Exile", "Destination$ Hand"),
        ROAD.replace("ConditionSVarCompare$ GE1", "ConditionSVarCompare$ GE2"),
        ROAD.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2819. CR 731.3c, 608.2h–i. A merged creature earns one basic land.
#[test]
fn merged_creature_earns_one_land() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, OWL);
    sc.card(A, Hand, "Test Bright Wing");
    sc.card(B, Hand, "Test Feather Beam");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Bright Wing")
        .target_object(id)
        .pay()
        .pass_all();
    s.pick("merge", |_, o| *o == OptionDesc::Mutate { above: false });
    s.pass()
        .cast("Test Feather Beam")
        .target_object(id)
        .pass_all();
    s.cast(NAME).target_object(id).pay().pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: id,
            zone: Exile
        }
    );
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.zones.exile.len(), 2);
    options(&s, B, 1);
}
