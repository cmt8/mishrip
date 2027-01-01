//! D-937. CR 202.3, 601.2i and 702.85.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FALLS: &str = "Name:Test Quiet Falls\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Card.Colorless+YouCtrl+YouOwn+wasCastFromHand+cmcGE4 | AffectedZone$ Stack | AddKeyword$ Cascade & Cascade | Description$ Text.\n\
 Oracle:Colorless spells you cast from your hand with mana value 4 or greater have cascade twice.";
const STAR: &str = "Name:Test Clear Star\nManaCost:X X\nTypes:Artifact\nOracle:";
const GREEN: &str = "Name:Test Green Stone\nManaCost:3 G\nTypes:Artifact\nOracle:";
const TALON: &str = "Name:Test Clear Talon\nManaCost:4\nTypes:Artifact\nOracle:";
const CHIEF: &str = "Name:Test Quiet Chief\nManaCost:4\nTypes:Legendary Creature Fox\nPT:2/3\nK:Cascade\nOracle:Cascade";
const STARLING: &str = "Name:Test Quiet Starling\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const STOP: &str = "Name:Test Quiet Cut\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Quiet Crash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(holder: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[FALLS, STAR, GREEN, TALON, CHIEF, STARLING, STOP, OUT],
            &[],
        ),
        937,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(holder, Battlefield, "Test Quiet Falls");
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc
}
fn order(s: &mut Script, n: usize) {
    if s.kind() == ChoiceKind::OrderTriggers {
        assert_eq!(s.options().len(), n);
        s.respond(Response::Order((0..n).collect()));
    }
    assert_eq!(s.st.stack.len(), 1 + n);
}
#[test]
fn each_instance_survives_loss_of_the_grant_and_spell_and_cascades_separately() {
    let mut sc = scene(A);
    sc.cards(
        A,
        Hand,
        &["Test Clear Star", "Test Quiet Cut", "Test Quiet Crash"],
    );
    sc.cards(
        A,
        Library,
        &["Test Quiet Starling", "Island", "Test Clear Talon"],
    );
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Quiet Falls").unwrap())).join(" ");
    assert_eq!(text.matches("cascade").count(), 2, "{text}");
    assert!(
        text.contains("Colorless")
            && text.contains("from your hand")
            && text.contains("4 or greater"),
        "{text}"
    );
    s.cast("Test Clear Star").x(3).pay();
    order(&mut s, 2);
    for cascade in &s.st.stack[1..] {
        assert_eq!(cascade.facts.amount, 6);
    }
    let original = s.st.stack[0].id;
    s.cast("Test Quiet Crash")
        .target("Test Quiet Falls")
        .pay()
        .pass_all();
    s.cast("Test Quiet Cut")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        g.pick(
            "talon",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Clear Talon"),
        );
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Clear Talon").is_some());
        g.pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        g.respond(Response::Pick(vec![]));
        assert!(g.find(A, Library, "Test Quiet Starling").is_some());
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn color_mana_value_caster_and_casting_origin_all_matter() {
    for (holder, name, x, n) in [
        (A, "Test Clear Star", Some(1), 0),
        (A, "Test Clear Star", Some(2), 2),
        (B, "Test Clear Star", Some(2), 0),
        (A, "Test Green Stone", None, 0),
    ] {
        let mut sc = scene(holder);
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(name);
        if let Some(x) = x {
            s.x(x);
        }
        s.pay();
        order(&mut s, n);
    }
    for (zone, n) in [(Hand, 3), (Command, 1)] {
        let mut sc = scene(A);
        sc.commander(A, zone, "Test Quiet Chief");
        let mut s = Script::new(sc.build());
        s.cast("Test Quiet Chief").pay();
        order(&mut s, n);
    }
}
#[test]
fn casting_the_eligible_card_from_exile_does_not_add_more_cascades() {
    let mut sc = scene(A);
    sc.card(A, Hand, "Test Clear Star");
    sc.card(A, Library, "Test Clear Talon");
    let mut s = Script::new(sc.build());
    s.cast("Test Clear Star").x(3).pay();
    order(&mut s, 2);
    s.pass_all().respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, "Test Clear Talon").is_some());
}
#[test]
fn mismatched_grants_stay_blocked() {
    for bad in [
        FALLS.replace("YouOwn+", ""),
        FALLS.replace("Colorless+", ""),
        FALLS.replace("cmcGE4", "cmcGEX"),
        FALLS.replace("wasCastFromHand", "wasCastFromExile"),
        FALLS.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        FALLS.replace("Cascade & Cascade", "Cascade"),
        FALLS.replace("Cascade & Cascade", "Cascade & Cascade & Cascade"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
