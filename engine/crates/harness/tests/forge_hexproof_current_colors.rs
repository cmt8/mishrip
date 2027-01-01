//! D-1782. CR 613.1e–f and 702.11d. One restriction per color.
use card_model::{Color, Keyword, Quality, TargetFilter, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, layers::chars, stack::Target, targeting::is_legal,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE:&str="Name:Test Prism Guard
ManaCost:W
Types:Creature Soldier
PT:1/3
S:Mode$ Continuous | Affected$ Creature.Other+YouCtrl | AddKeyword$ Hexproof:CardColors | Description$ Text.
A:AB$ Animate | Cost$ T | ValidTgts$ Creature.YouCtrl | Colors$ All | SpellDescription$ Text.
Oracle:{T}: Target creature you control becomes all colors until end of turn.";
const OTTER: &str = "Name:Test Dusk Otter\nManaCost:B U\nTypes:Creature Otter\nPT:2/4\nOracle:";
const GOLEM: &str =
    "Name:Test Small Golem\nManaCost:2\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";
const RED: &str = "Name:Test Red Stroke\nManaCost:R\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLUE: &str = "Name:Test Blue Stroke\nManaCost:U\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIX: &str = "Name:Test Mixed Stroke\nManaCost:R B\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Clear Stroke\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Prism Mist\nManaCost:0\nTypes:Instant\nA:SP$ AnimateAll | ValidCards$ Creature.OppCtrl | RemoveKeywords$ Hexproof | CantHaveKeyword$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Prism Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SOURCE, OTTER, GOLEM, RED, BLUE, MIX, CLEAR, FOG, BOUNCE],
            &[],
        ),
        1782,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Mountain");
    sc.card(B, Battlefield, "Test Prism Guard");
    sc
}
fn legal(g: &Script, source: ObjectId, player: PlayerId, target: ObjectId) -> bool {
    is_legal(
        &g.st,
        &TargetFilter::Creature,
        Target::Object(target),
        player,
        Some(source),
        None,
    )
}
#[test]
fn each_other_creature_gets_its_own_set_of_colors() {
    let mut sc = scene();
    let otter = sc.card(B, Battlefield, "Test Dusk Otter");
    let other = sc.card(A, Battlefield, "Test Dusk Otter");
    let golem = sc.card(B, Battlefield, "Test Small Golem");
    let red = sc.card(A, Hand, "Test Red Stroke");
    let mix = sc.card(A, Hand, "Test Mixed Stroke");
    let blue = sc.card(A, Hand, "Test Blue Stroke");
    let own = sc.card(B, Hand, "Test Blue Stroke");
    sc.card(A, Hand, "Test Prism Wind");
    let mut s = Script::new(sc.build());
    let guard = s.find(B, Battlefield, "Test Prism Guard").unwrap();
    let text = rules_text(s.st.card_def(guard)).join(" ");
    assert!(
        text.contains("hexproof from each") && text.contains("Other creatures"),
        "{text}"
    );
    for id in [guard, other, golem] {
        assert!(!chars(&s.st, id).has(Keyword::Hexproof));
    }
    assert!(!legal(&s, blue, A, otter));
    assert!(!legal(&s, mix, A, otter));
    assert!(legal(&s, red, A, otter));
    assert!(legal(&s, own, B, otter));
    assert!(legal(&s, blue, A, golem));
    s.cast("Test Prism Wind").target_object(guard).pass_all();
    assert!(legal(&s, blue, A, otter));
}
#[test]
fn changing_color_in_response_invalidates_only_the_matching_spell() {
    for tinted in [true, false] {
        let mut sc = scene();
        let golem = sc.card(B, Battlefield, "Test Small Golem");
        let spell = if tinted {
            "Test Red Stroke"
        } else {
            "Test Clear Stroke"
        };
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell)
            .target_object(golem)
            .pay()
            .pass()
            .activate("Test Prism Guard")
            .target_object(golem)
            .pay()
            .pass_all();
        for c in Color::ALL {
            assert!(chars(&s.st, golem).has(Keyword::HexproofFrom(Quality::Color(c))));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            assert_eq!(
                game.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(tinted)
            );
            assert_eq!(game.st.object(golem).tapped, !tinted);
            game.pass_all().pass_all();
            assert!(!chars(&game.st, golem).has(Keyword::Hexproof));
            game.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn losing_hexproof_and_prohibiting_it_stops_all_quality_grants() {
    let mut sc = scene();
    let otter = sc.card(B, Battlefield, "Test Dusk Otter");
    sc.card(A, Hand, "Test Prism Mist");
    let blue = sc.card(A, Hand, "Test Blue Stroke");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Mist").pass_all();
    assert!(legal(&s, blue, A, otter));
    s.pass()
        .activate("Test Prism Guard")
        .target_object(otter)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, otter).colors, Color::ALL);
    assert!(!chars(&s.st, otter).has(Keyword::Hexproof));
}
#[test]
fn reject_unknown_qualities_and_grants_in_other_zones() {
    assert!(forge_test_blockers(SOURCE).is_empty());
    for script in [
        SOURCE.replace("CardColors", "SourceColors"),
        SOURCE.replace("CardColors", "CardColors | AffectedZone$ Graveyard"),
        SOURCE.replace("CardColors", "CardColors & Unknown"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
