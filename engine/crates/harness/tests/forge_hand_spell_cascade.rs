//! D-2136. CR 601.2i, 702.85a,c, 707.10.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silver Falls";
const GRANT: &str = "Name:Test Silver Falls\nManaCost:2\nTypes:Artifact\nK:Cascade\n\
S:Mode$ Continuous | Affected$ Instant.wasCastByYou+wasCastFromYourHand,Sorcery.wasCastByYou+wasCastFromYourHand | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Silver Beam\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Silver Gift\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Silver Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const BREAK: &str = "Name:Test Silver Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Silver Twin\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, SPELL, GIFT, BELL, BREAK, COPY], &[]),
        2136,
    );
    sc.library(A, "Test Silver Gift", 6);
    sc.library(B, "Forest", 8);
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc
}

#[test]
fn losing_the_grant_before_resolution_preserves_the_original_trigger() {
    let mut sc = scene();
    let grant = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Silver Beam");
    sc.card(B, Hand, "Test Silver Break");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(
        text.contains("Instant and sorcery spells you cast from your hand have cascade"),
        "{text}"
    );
    s.cast("Test Silver Beam").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass().cast("Test Silver Break").target_object(grant);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 45);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn only_instants_and_sorceries_actually_cast_from_your_hand_qualify() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Silver Bell", "Test Silver Beam", "Test Silver Gift"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Silver Bell");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Silver Beam").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack.len(), 2, "casting the instant from exile");
    s.pass_all().pass_all().cast_with("Test Silver Gift").pay();
    assert_eq!(s.st.stack.len(), 1, "flashback");
    s.pass_all().cast("Test Silver Gift");
    assert_eq!(s.st.stack.len(), 2, "later instant from hand");
}

#[test]
fn printed_and_granted_instances_trigger_independently_and_a_spell_copy_is_not_cast() {
    let mut sc = scene();
    sc.cards(A, Hand, &[NAME, "Test Silver Beam"]);
    sc.card(A, Battlefield, "Test Silver Twin");
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .respond(Response::Pick(vec![]))
        .pass_all()
        .cast("Test Silver Beam")
        .pay();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
    let original = s.st.stack[0].id;
    s.activate("Test Silver Twin")
        .target_object(original)
        .pass_all();
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn both_branches_require_the_same_origin_and_caster_and_single_cascade() {
    for bad in [
        GRANT.replacen("+wasCastFromYourHand", "", 1),
        GRANT.replace("Sorcery.wasCastByYou", "Sorcery.YouCtrl"),
        GRANT.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        GRANT.replace("AddKeyword$ Cascade", "AddKeyword$ Cascade & Cascade"),
        GRANT.replace("Instant.wasCastByYou", "Artifact.wasCastByYou"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
