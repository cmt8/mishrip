//! D-681. See docs/rules-notes/d681-milled-this-turn.md.
use card_model::Color;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FERRY: &str = "Name:Test Silt Ferry\nManaCost:2\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | ValidTgts$ Land.milledThisTurn | Tapped$ True | SpellDescription$ Text.\n\
 Oracle:{T}: Put target land card in a graveyard that was milled this turn onto the battlefield under your control tapped.";
const ALTER: &str = "Name:Test Silt Alterer\nManaCost:2\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | ValidTgts$ Creature.milledThisTurn | StaticEffect$ Alter | SpellDescription$ Text.\n\
 SVar:Alter:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Mutant | SetColor$ Green | SetPower$ 3 | SetToughness$ 3 | RemoveCreatureTypes$ True\n\
 Oracle:{T}: Put target creature card in a graveyard that was milled this turn onto the battlefield under your control. It's a green Mutant with base power and toughness 3/3.";
const SURGE: &str = "Name:Test Silt Surge\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Each player mills two cards.";
const BIRD: &str = "Name:Test Silt Owl\nManaCost:U\nTypes:Creature Bird\nPT:1/2\nOracle:";
const FALL: &str = "Name:Test Silt Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
const EXILE: &str = "Name:Test Silt Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Exile target card from a graveyard.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FERRY, ALTER, SURGE, BIRD, FALL, EXILE], &[]),
        681,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &["Test Silt Surge", "Test Silt Fall", "Test Silt Dust"],
    );
    sc.cards(
        A,
        Battlefield,
        &["Test Silt Ferry", "Test Silt Alterer", "Test Silt Alterer"],
    );
    sc.cards(A, Graveyard, &["Island", "Test Silt Owl"]);
    sc.cards(B, Library, &["Test Silt Owl", "Island"]);
    Script::new(sc.build())
}
fn can(s: &Script, name: &str) -> bool {
    s.options()
        .iter()
        .any(|o| matches!(o, OptionDesc::ActivateAbility{source,..} if s.name(*source)==name))
}
fn mill(s: &mut Script) {
    s.cast("Test Silt Surge").pay().pass_all();
    while s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
#[test]
fn only_milled_cards_can_be_chosen_and_the_owner_is_unchanged() {
    let mut s = scene();
    assert!(!can(&s, "Test Silt Ferry"));
    mill(&mut s);
    s.activate("Test Silt Ferry");
    assert_eq!(s.options().len(), 3);
    let id = s.find(B, Graveyard, "Island").unwrap();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(id).pay().pass_all();
        let land = g.find(B, Battlefield, "Island").unwrap();
        assert_eq!(chars(&g.st, land).controller, A);
        assert!(g.st.object(land).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn entry_changes_the_new_creature_and_death_ends_the_mill_link() {
    let mut s = scene();
    mill(&mut s);
    s.activate("Test Silt Alterer");
    assert_eq!(s.options().len(), 1);
    s.target("Test Silt Owl").pay().pass_all();
    let owl = s.find(B, Battlefield, "Test Silt Owl").unwrap();
    let c = chars(&s.st, owl);
    assert!(c.has_subtype("Mutant") && !c.has_subtype("Bird"));
    assert!(c.colors.contains(&Color::Green) && !c.colors.contains(&Color::Blue));
    assert_eq!((c.controller, c.power, c.toughness), (A, Some(3), Some(3)));
    s.cast("Test Silt Fall").target_object(owl).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Silt Owl").is_some());
    assert!(!can(&s, "Test Silt Alterer"));
}
#[test]
fn a_missing_target_stays_exiled() {
    let mut s = scene();
    mill(&mut s);
    let id = s.find(B, Graveyard, "Island").unwrap();
    s.activate("Test Silt Ferry")
        .target_object(id)
        .pay()
        .cast("Test Silt Dust")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, "Island").is_some());
    assert!(s.find(B, Battlefield, "Island").is_none());
}
#[test]
fn mill_restriction_expires_even_when_the_card_stays_put() {
    let mut s = scene();
    mill(&mut s);
    assert!(can(&s, "Test Silt Alterer"));
    for _ in 0..70 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            _ => {
                s.pass();
            }
        }
    }
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert!(s.find(B, Graveyard, "Test Silt Owl").is_some());
    assert!(!can(&s, "Test Silt Alterer"));
}
#[test]
fn do_not_drop_additional_mill_restrictions() {
    for filter in [
        "Land.milledThisTurn+YouOwn",
        "Land.milledThisTurn+White",
        "Land.milledLastTurn",
    ] {
        assert!(!forge_test_blockers(&FERRY.replace("Land.milledThisTurn", filter)).is_empty());
    }
}
