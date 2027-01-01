//! D-882. A power floor for spells cast from the top of a library.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Iron Lens\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | MayLookAt$ You | Affected$ Card.TopLibrary+YouOwn | AffectedZone$ Library | Description$ Text.\n\
 S:Mode$ Continuous | MayPlay$ True | Affected$ Card.TopLibrary+YouOwn+nonLand | AffectedZone$ Library | ValidAfterStack$ Spell.Creature+powerGE3 | Description$ Text.\n\
 T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidActivatingPlayer$ You | ValidCard$ Creature | ValidSA$ Spell.MayPlaySource | Secondary$ True | Static$ True | Execute$ Swift | TriggerDescription$ Text.\n\
 SVar:Swift:DB$ Animate | Keywords$ Haste | Defined$ TriggeredCardLKICopy\nOracle:You may look at the top card of your library any time.";
const OTHER: &str = "Name:Test Silver Lens\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | MayLookAt$ You | Affected$ Card.TopLibrary+YouOwn | AffectedZone$ Library | Description$ Text.\n\
 S:Mode$ Continuous | Affected$ Creature.TopLibrary+YouCtrl+nonLand | AffectedZone$ Library | MayPlay$ True | Description$ Text.\nOracle:Text.";
const BEAR: &str =
    "Name:Test Heavy Bear\nManaCost:1\nTypes:Creature Bear\nPT:3/3\nK:Morph:0\nOracle:Text.";
const FOX: &str = "Name:Test Summer Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Winter Fox\nManaCost:0\nTypes:Creature Fox\nPT:4/4\nOracle:";
const CUB: &str = "Name:Test Pawling\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const GIANT: &str = "Name:Test Sea Giant\nManaCost:9\nTypes:Creature Giant\nPT:7/8\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LENS, OTHER, BEAR, FOX, CUB, GIANT], &[]),
        882,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.cards(
        A,
        Battlefield,
        &["Test Iron Lens", "Forest", "Forest", "Forest"],
    );
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn eligible_face_only_with_no_per_turn_limit() {
    let mut sc = scene();
    sc.cards(
        A,
        Library,
        &["Test Pawling", "Test Summer Fox", "Test Heavy Bear"],
    );
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Iron Lens").unwrap())).join(" ");
    assert!(
        text.contains("power 3 or greater") && text.contains("haste until end of turn"),
        "{text}"
    );
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::ZoneCast {
            face_down: Some(_),
            ..
        }
    )));
    s.pick("bear", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
    assert!(player_view(&s.st, A).players[0].library_top.is_none());
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pay();
    assert_eq!(s.st.stack.len(), 1);
    assert!(chars(&s.st, s.st.stack[0].id).has(Keyword::Haste));
    s.pass_all();
    let bear = s.find(A, Battlefield, "Test Heavy Bear").unwrap();
    assert!(chars(&s.st, bear).has(Keyword::Haste));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ZoneCast { face: 0, .. })));
    s.pick("fox", |_, o| {
        matches!(o, OptionDesc::ZoneCast { face: 1, .. })
    })
    .pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).face == 1 && chars(&s.st, id).has(Keyword::Haste))
    );
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. })));
    for _ in 0..40 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            _ => s.respond(Response::Pick(vec![])),
        };
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!chars(&s.st, bear).has(Keyword::Haste));
}
#[test]
fn using_a_different_permission_does_not_grant_haste() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Silver Lens");
    let id = sc.card(A, Library, "Test Heavy Bear");
    let mut s = Script::new(sc.build());
    assert!(s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. })));
    s.pick("other permission", |_, o| {
        *o == OptionDesc::CastSpell { card: id }
    })
    .pay()
    .pass_all();
    assert!(!chars(&s.st, s.find(A, Battlefield, "Test Heavy Bear").unwrap()).has(Keyword::Haste));
}
#[test]
fn cannot_bypass_timing_or_payment() {
    for timing in [false, true] {
        let mut sc = scene();
        sc.card(A, Library, "Test Heavy Bear");
        if timing {
            sc.turn(A, Step::BeginningOfCombat);
        } else {
            sc.card(A, Library, "Test Sea Giant");
        }
        let s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. })));
    }
}
#[test]
fn require_the_paired_benefit_and_power_filter() {
    assert!(forge_test_blockers(LENS).is_empty());
    for (old, new) in [
        ("Spell.Creature+powerGE3", "Spell.Creature+powerGT3"),
        ("Card.TopLibrary+YouOwn+nonLand", "Card.TopLibrary+YouOwn"),
        ("Spell.MayPlaySource", "Spell"),
        ("Secondary$ True", "Secondary$ False"),
        ("Static$ True", "Static$ False"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        ("Keywords$ Haste", "Keywords$ Haste | Duration$ Permanent"),
        ("Keywords$ Haste", "Keywords$ Flying"),
        ("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
    ] {
        assert!(
            !forge_test_blockers(&LENS.replace(old, new)).is_empty(),
            "{old} -> {new}"
        );
    }
}
