//! D-1839. CR 400.7b, 611.3d and 702.74. See d1839-granted-evoke.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Orchard Mentor\nManaCost:3\nTypes:Creature Elf\nPT:2/2\n\
 S:Mode$ Continuous | Affected$ Permanent.Fox+YouOwn | AffectedZone$ Hand | AddKeyword$ Evoke:G | Description$ Text.\n\
 Oracle:Fox permanent spells you cast from your hand gain evoke {G} as you cast them.";
const FOX: &str = "Test Ember Cub";
const CUB: &str =
    "Name:Test Ember Cub\nManaCost:4\nTypes:Creature Fox\nPT:2/1\nK:Flash\nOracle:Flash";
const OWL: &str = "Name:Test Silver Owl\nManaCost:4\nTypes:Creature Bird\nPT:3/1\nOracle:";
const DOUBLE: &str =
    "Name:Test Tempest Cub\nManaCost:4\nTypes:Creature Fox\nPT:2/1\nK:Evoke:U\nOracle:Evoke {U}";
const END: &str = "Name:Test Brief Frost\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Amber Mirror\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const MODAL: &str = "Name:Test Wind Bird\nManaCost:4\nTypes:Creature Bird\nPT:1/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Wind Cub\nManaCost:4\nTypes:Creature Fox\nPT:2/1\nOracle:";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GIFT, CUB, OWL, DOUBLE, END, MIRROR, MODAL], &[]),
        1839,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let grant = sc.card(A, Battlefield, "Test Orchard Mentor");
    (sc, grant)
}
#[test]
fn hand_owner_and_proposed_permanent_face_determine_the_price() {
    let (mut sc, grant) = scene();
    sc.cards(A, Hand, &[FOX, "Test Silver Owl", "Test Wind Bird"]);
    sc.card(A, Graveyard, FOX);
    for p in [A, B] {
        sc.card(p, Battlefield, "Forest");
    }
    sc.card(B, Hand, FOX);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(
        text.contains(
            "Fox permanent spells you cast from your hand gain evoke {G} as you cast them."
        ),
        "{text}"
    );
    let names = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastWith { card, face, .. } => Some(s.face_name(*card, *face)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 2, "{names:?}");
    for name in [FOX, "Test Wind Cub"] {
        assert!(names.iter().any(|n| n == name));
    }
    assert!(!s.can_cast(FOX));
    s.pass();
    assert!(!s.can_cast_with(FOX));
}
#[test]
fn source_removal_and_save_do_not_erase_a_grant_from_the_spell() {
    let (mut sc, grant) = scene();
    sc.cards(A, Hand, &[FOX, "Test Brief Frost"]);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast_with(FOX).pay();
    s.cast("Test Brief Frost").target_object(grant).pass_all();
    assert!(!s.st.still_there(grant));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert!(g.find(A, Battlefield, FOX).is_some());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(A, Graveyard, FOX).is_some());
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_printed_price_observes_both_evoke_triggers() {
    let (mut sc, _) = scene();
    sc.card(A, Hand, "Test Tempest Cub");
    sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Tempest Cub").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Tempest Cub").is_some());
}
#[test]
fn neither_a_copy_nor_a_regular_cast_has_to_sacrifice() {
    for copy in [true, false] {
        let (mut sc, _) = scene();
        sc.card(A, Hand, FOX);
        sc.cards(A, Battlefield, &["Forest"; 4]);
        sc.card(A, Battlefield, "Test Amber Mirror");
        let mut s = Script::new(sc.build());
        if copy {
            s.cast_with(FOX).pay();
            let spell = s.st.stack[0].id;
            s.activate("Test Amber Mirror")
                .target_object(spell)
                .pass_all()
                .pass_all();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all().pass_all();
            assert!(s.find(A, Graveyard, FOX).is_some());
        } else {
            s.cast(FOX).pay().pass_all();
        }
        let survivor = s.find(A, Battlefield, FOX).unwrap();
        assert_eq!(s.st.object(survivor).is_token, copy);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn reject_incompatible_zones_prices_and_filters() {
    let original = GIFT.replace("gain evoke {G} as you cast them.", "have evoke {G}.");
    assert!(forge_test_blockers(&original).is_empty());
    for bad in [
        GIFT.replace("Hand", "Graveyard"),
        GIFT.replace("Evoke:G", "Evoke:X"),
        GIFT.replace("YouOwn", "OppOwn"),
        GIFT.replace("Permanent.Fox", "Creature.Fox"),
        GIFT.replace("Fox permanent", "Bird permanent"),
        GIFT.replace("Evoke:G", "Evoke:G | Condition$ Metalcraft"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
