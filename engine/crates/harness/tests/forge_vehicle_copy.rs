//! D-1056. Vehicle copy exceptions and crew. CR 205.1a, 208.3, 707.9.
use card_model::{CardType, CounterKind, Keyword, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHIP: &str = "Name:Test Mirror Ship\nManaCost:0\nTypes:Artifact Vehicle\nPT:5/1\n\
K:ETBReplacement:Copy:Shape:Optional\n\
SVar:Shape:DB$ Clone | Choices$ Creature.OppCtrl | AddTypes$ Vehicle & Artifact | AddKeywords$ Crew:2 | RemoveCardTypes$ True | RemoveSubTypes$ True | SpellDescription$ Text.\n\
K:Crew:2\nOracle:Crew 2";
const SECOND: &str = "Name:Test Mirror Cast\nManaCost:0\nTypes:Artifact\nK:ETBReplacement:Copy:Cast:Optional\nSVar:Cast:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Wind Fox\nManaCost:2\nTypes:Snow Artifact Creature Equipment Fox\nPT:3/4\nK:Flying\nOracle:Flying";
const PILOT: &str = "Name:Test Hill Pilot\nManaCost:1\nTypes:Creature Human\nPT:2/2\nOracle:Text.";
fn board() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHIP, SECOND, FOX, PILOT], &[]),
        1056,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.cards(A, Hand, &["Test Mirror Ship", "Test Mirror Cast"]);
    let model = sc.card(B, Battlefield, "Test Wind Fox");
    sc.counters(model, CounterKind::PlusOne, 4);
    (sc, model)
}
fn can_crew(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
        .count()
}
#[test]
fn the_granted_crew_and_type_exceptions_are_copiable_and_crew_uses_the_models_power() {
    let (mut sc, model) = board();
    let pilot = sc.card(A, Battlefield, "Test Hill Pilot");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, "Test Mirror Ship").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Vehicle artifact") && text.to_lowercase().matches("crew 2").count() == 2,
        "{text}"
    );
    s.cast("Test Mirror Ship").pass_all();
    assert!(!s.options().contains(&OptionDesc::Card { card: pilot }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    let ship = s.find(A, Battlefield, "Test Mirror Ship").unwrap();
    s.cast("Test Mirror Cast").pass_all();
    s.pick("copy again", |_, o| *o == OptionDesc::Card { card: ship });
    let cast = s.find(A, Battlefield, "Test Mirror Cast").unwrap();
    for id in [ship, cast] {
        let c = chars(&s.st, id);
        assert_eq!(c.card_types, [CardType::Artifact]);
        assert_eq!(c.subtypes, ["Vehicle"]);
        assert!(c.supertypes.contains(&Supertype::Snow) && c.has(Keyword::Flying));
        assert_eq!((c.power, c.toughness), (None, None));
        assert_eq!(can_crew(&s, id), 1);
    }
    s.pick(
        "crew",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==cast),
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("pilot", |_, o| *o == OptionDesc::Card { card: pilot })
        .pass_all();
    let c = chars(&s.st, cast);
    assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
    assert_eq!(c.subtypes, ["Vehicle"]);
    assert!(c.is(CardType::Creature) && s.st.object(pilot).tapped);
    for _ in 0..8 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert!(!chars(&s.st, cast).is(CardType::Creature));
}
#[test]
fn declining_keeps_the_original_vehicle_and_crew_threshold() {
    for enough in [true, false] {
        let (mut sc, _) = board();
        let pilot = sc.card(A, Battlefield, "Test Hill Pilot");
        if !enough {
            sc.tapped(pilot);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Mirror Ship")
            .pass_all()
            .pick("decline", |_, o| *o == OptionDesc::Decline);
        let id = s.find(A, Battlefield, "Test Mirror Ship").unwrap();
        assert_eq!(can_crew(&s, id), usize::from(enough));
        if enough {
            s.activate("Test Mirror Ship")
                .pick("crew", |_, o| *o == OptionDesc::Card { card: pilot })
                .pass_all();
            assert_eq!(chars(&s.st, id).power, Some(5));
        }
    }
}
#[test]
fn reject_malformed_crew_or_incomplete_removal_flags() {
    for bad in [
        SHIP.replace("AddKeywords$ Crew:2", "AddKeywords$ Crew:X"),
        SHIP.replace("RemoveSubTypes$ True", "RemoveSubTypes$ False"),
        SHIP.replace("RemoveCardTypes$ True", "RemoveCardTypes$ False"),
        SHIP.replace("Vehicle & Artifact", "Equipment & Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
