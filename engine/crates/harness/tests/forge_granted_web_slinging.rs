//! D-2401. CR 601.2a–b, 601.3e, 702.188a.
//! See docs/rules-notes/d2401-stack-alternatives.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Silk Guide\nManaCost:2\nTypes:Creature Human\nPT:1/2\n\
 S:Mode$ Continuous | Affected$ Legendary.YouCtrl+wasCast+nonColorless | AffectedZone$ Stack | AddKeyword$ Web-slinging:G:Spell.Legendary+nonColorless | Description$ Text.\nOracle:Text.";
const LEGEND: &str = "Name:Test Silk Crown\nManaCost:5 R\nTypes:Legendary Artifact\nOracle:";
const GRAY: &str = "Name:Test Silk Mask\nManaCost:5\nTypes:Legendary Artifact\nOracle:";
const PLAIN: &str = "Name:Test Silk Robe\nManaCost:5 R\nTypes:Creature Elf\nPT:1/1\nOracle:";
const DOUBLE: &str = "Name:Test Silk Post\nManaCost:5\nTypes:Legendary Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Silk Fort\nManaCost:3 U\nTypes:Legendary Enchantment\nOracle:";
const CROWN: &str = "Test Silk Crown";
fn scene(owner: PlayerId) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GUIDE, LEGEND, GRAY, PLAIN, DOUBLE], &[]),
        2401,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let grant = sc.card(owner, Battlefield, "Test Silk Guide");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, CROWN);
    (sc, grant)
}

#[test]
fn the_grantor_itself_can_be_returned_and_the_cast_resumes() {
    let (mut sc, grant) = scene(A);
    sc.tapped(grant);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(text.contains("web-slinging {G}"), "{text}");
    assert!(!s.can_cast(CROWN));
    s.cast_with(CROWN).pay();
    assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
    assert_eq!(s.options(), [OptionDesc::Card { card: grant }]);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.respond(Response::Pick(vec![0])).pass_all();
        assert!(game.find(A, Hand, "Test Silk Guide").is_some());
        assert!(game.find(A, Battlefield, CROWN).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn price_uses_color_and_legendary_status_on_the_selected_face_once() {
    let (mut sc, grant) = scene(A);
    sc.tapped(grant);
    sc.card(A, Battlefield, "Test Silk Guide");
    sc.cards(
        A,
        Hand,
        &["Test Silk Mask", "Test Silk Robe", "Test Silk Post"],
    );
    sc.card(A, Graveyard, CROWN);
    let mut s = Script::new(sc.build());
    let names: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastWith { card, face, .. } => Some(s.face_name(*card, *face)),
            _ => None,
        })
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(s.can_cast_with(CROWN));
    assert!(!s.can_cast_with("Test Silk Post"));
    s.cast_with("Test Silk Fort")
        .pay()
        .respond(Response::Pick(vec![0]))
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Silk Fort").is_some());
}

#[test]
fn wrong_caster_or_missing_return_cannot_use_the_price() {
    for owner in [A, B] {
        let (mut sc, _) = scene(owner);
        if owner == B {
            let ours = sc.card(A, Battlefield, "Test Silk Robe");
            sc.tapped(ours);
        }
        let s = Script::new(sc.build());
        assert!(!s.can_cast_with(CROWN));
    }
}

#[test]
fn mismatched_scopes_and_variable_prices_stay_blocked() {
    for card in [
        GUIDE.replace("Legendary.YouCtrl", "Creature.YouCtrl"),
        GUIDE.replace("Spell.Legendary+nonColorless", "Spell.Legendary"),
        GUIDE.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        GUIDE.replace("Web-slinging:G", "Web-slinging:X"),
        GUIDE.replace(
            "AffectedZone$ Stack",
            "AffectedZone$ Stack | EffectZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
