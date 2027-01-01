//! D-1599. CR 400.7g, 601.3, 608.3g, 702.185 and 707.2 (2026-11-06).
//! See docs/rules-notes/d1599-granted-warp.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Rift Captain\nManaCost:3\nTypes:Creature Human\nPT:2/2\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl+Other | AddKeyword$ Haste | Description$ Text.\n\
 S:Mode$ Continuous | Affected$ Artifact.YouOwn,Creature.Red+YouOwn | EffectZone$ Battlefield | AffectedZone$ Hand | AddKeyword$ Warp:R | Description$ Text.\nOracle:Text.";
const RED: &str =
    "Name:Test Rift Fox\nManaCost:2 R\nTypes:Creature Fox\nPT:2/3\nK:Flash\nOracle:Flash";
const BLUE: &str =
    "Name:Test Rift Bird\nManaCost:U\nTypes:Creature Bird\nPT:2/1\nK:Flash\nOracle:Flash";
const BOTH: &str =
    "Name:Test Rift Hound\nManaCost:4 R\nTypes:Artifact Creature Dog\nPT:3/4\nOracle:";
const RELIC: &str = "Name:Test Rift Charm\nManaCost:3\nTypes:Artifact\nOracle:";
const DUAL: &str = "Name:Test Rift Hall\nManaCost:3 U\nTypes:Enchantment\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Rift Bell\nManaCost:3\nTypes:Artifact\nOracle:";
const DESTROY: &str = "Name:Test Rift End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Rift Mirror\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const FOX: &str = "Test Rift Fox";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, RED, BLUE, BOTH, RELIC, DUAL, DESTROY, COPY], &[]),
        1599,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let grant = sc.card(A, Battlefield, "Test Rift Captain");
    sc.card(A, Battlefield, "Mountain");
    (sc, grant)
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missing step");
}
#[test]
fn one_price_per_matching_card_in_your_hand_only() {
    let (mut sc, grant) = scene();
    sc.card(A, Battlefield, "Test Rift Captain");
    sc.cards(
        A,
        Hand,
        &[
            FOX,
            "Test Rift Bird",
            "Test Rift Charm",
            "Test Rift Hound",
            "Test Rift End",
            "Test Rift Hall",
        ],
    );
    sc.card(A, Graveyard, FOX);
    sc.card(A, Exile, "Test Rift Charm");
    sc.card(B, Battlefield, "Mountain");
    sc.card(B, Hand, FOX);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(text.contains("in your hand have warp {R}"), "{text}");
    let names = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastWith { card, face, .. } => Some(s.face_name(*card, *face)),
            _ => None,
        })
        .collect::<Vec<_>>();
    for name in [FOX, "Test Rift Charm", "Test Rift Hound", "Test Rift Bell"] {
        assert!(names.iter().any(|n| n == name), "{names:?}");
    }
    assert_eq!(names.len(), 4);
    assert!(!s.can_cast(FOX));
    s.pass();
    assert!(!s.can_cast_with(FOX));
}
#[test]
fn removing_the_source_after_casting_preserves_warp_and_the_later_permission() {
    let (mut sc, grant) = scene();
    sc.cards(A, Hand, &[FOX, "Test Rift End"]);
    sc.cards(A, Battlefield, &["Mountain"; 3]);
    let mut s = Script::new(sc.build());
    s.cast_with(FOX).pay();
    s.cast("Test Rift End").target_object(grant).pass_all();
    assert!(!s.st.still_there(grant));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let fox = g.find(A, Battlefield, FOX).unwrap();
        assert_eq!(g.st.delayed.len(), 1);
        assert_eq!(g.st.delayed[0].objects, [fox]);
        until(g, A, Step::End);
        g.pass_all();
        assert!(g.find(A, Exile, FOX).is_some());
        assert!(!g.can_cast(FOX) && !g.can_cast_with(FOX));
        until(g, B, Step::Upkeep);
        g.pass();
        assert!(g.can_cast(FOX) && !g.can_cast_with(FOX));
        g.cast(FOX).pay().pass_all();
        assert!(g.st.delayed.is_empty());
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_copy_did_not_move_from_hand_with_the_grant() {
    let (mut sc, _) = scene();
    sc.card(A, Hand, FOX);
    sc.card(A, Battlefield, "Test Rift Mirror");
    let mut s = Script::new(sc.build());
    s.cast_with(FOX).pay();
    let spell = s.st.stack[0].id;
    s.activate("Test Rift Mirror")
        .target_object(spell)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let original = s.st.delayed[0].objects[0];
    assert!(!s.st.object(original).is_token);
    until(&mut s, A, Step::End);
    s.pass_all();
    let token = s.find(A, Battlefield, FOX).unwrap();
    assert!(s.st.object(token).is_token);
}
#[test]
fn source_departure_before_announcement_and_regular_casting_do_not_warp() {
    for remove in [true, false] {
        let (mut sc, grant) = scene();
        sc.cards(A, Hand, &[FOX, "Test Rift End"]);
        sc.cards(A, Battlefield, &["Mountain"; 2]);
        let mut s = Script::new(sc.build());
        if remove {
            s.cast("Test Rift End").target_object(grant).pass_all();
            assert!(!s.can_cast_with(FOX));
        }
        s.cast(FOX).pay().pass_all();
        assert!(s.st.delayed.is_empty());
    }
}
#[test]
fn reject_invalid_prices_zones_and_recipients() {
    for bad in [
        GRANT.replace("Warp:R", "Warp:X"),
        GRANT.replace("Artifact.YouOwn", "Instant.YouOwn"),
        GRANT.replace("Creature.Red+YouOwn", "Creature.Red+YouCtrl"),
        GRANT.replace("AffectedZone$ Hand", "AffectedZone$ Graveyard"),
        GRANT.replace("EffectZone$ Battlefield", "EffectZone$ Hand"),
        GRANT.replace("Warp:R", "Warp:R | Condition$ Threshold"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
