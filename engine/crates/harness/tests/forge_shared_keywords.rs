//! D-397. See docs/rules-notes/d397-share-keywords.md.
use card_model::{BasicLandType, Color, Keyword, LandwalkTest, Quality, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Array Captain";
const CAPTAIN: &str = "Name:Test Array Captain\nManaCost:0\nTypes:Creature Human\nPT:2/2\nT:Mode$ Phase | Phase$ BeginCombat | TriggerZones$ Battlefield | Execute$ Share | TriggerDescription$ Text.\nSVar:Share:DB$ PumpAll | ValidCards$ Creature.YouCtrl | KW$ Flying & Skulk & Hexproof & Landwalk & Protection & Haste | SharedKeywordsZone$ Battlefield | SharedRestrictions$ Creature.YouCtrl\nOracle:Text.";
const DONOR: &str = "Name:Test Lake Drake\nManaCost:0\nTypes:Creature Drake\nPT:2/2\nK:Flash\nK:Flying\nK:Skulk\nK:Lifelink\nK:Hexproof:Red\nK:Landwalk:Island\nK:Protection from green\nOracle:Text.";
const OTHER: &str = "Name:Test Snow Elf\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nK:Landwalk:Land.Snow\nK:Haste\nK:Protection from black\nOracle:Text.";
const VANILLA: &str =
    "Name:Test Plain Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nK:Flash\nOracle:Flash";
const BOUNCE: &str = "Name:Test Empty Lake\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, DONOR, OTHER, VANILLA, BOUNCE], &[]),
        397,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Empty Lake");
    sc
}
#[test]
fn cr_702_1c_share_actual_variants_but_never_unlisted_abilities() {
    let mut sc = scene(CAPTAIN);
    sc.card(A, Battlefield, "Test Lake Drake");
    sc.card(A, Battlefield, "Test Snow Elf");
    let id = sc.card(A, Battlefield, "Test Plain Cat");
    let other = sc.card(B, Battlefield, "Test Plain Cat");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        let c = chars(&game.st, id);
        for kw in [
            Keyword::Flying,
            Keyword::Skulk,
            Keyword::Haste,
            Keyword::HexproofFrom(Quality::Color(Color::Red)),
            Keyword::Protection(Quality::Color(Color::Black)),
            Keyword::Protection(Quality::Color(Color::Green)),
            Keyword::Landwalk(BasicLandType::Island),
            Keyword::LandwalkWith(LandwalkTest::Snow(None)),
        ] {
            assert!(c.keywords.contains(&kw), "{kw:?}");
        }
        assert!(!c.keywords.contains(&Keyword::Hexproof));
        assert!(!c.has(Keyword::Lifelink));
        assert!(!chars(&game.st, other).has(Keyword::Flying));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_608_2h_take_the_snapshot_only_on_resolution() {
    for before in [true, false] {
        let mut sc = scene(CAPTAIN);
        let id = sc.card(A, Battlefield, "Test Plain Cat");
        let donor = sc.card(A, Battlefield, "Test Lake Drake");
        let mut s = Script::new(sc.build());
        s.pass_all();
        if !before {
            s.pass_all();
        }
        s.cast("Test Empty Lake")
            .target_object(donor)
            .pay()
            .pass_all();
        if before {
            s.pass_all();
        }
        assert_eq!(chars(&s.st, id).has(Keyword::Flying), !before);
    }
}
#[test]
fn cr_611_2c_later_creatures_do_not_gain_the_keywords_and_grants_expire() {
    let mut sc = scene(CAPTAIN);
    sc.card(A, Battlefield, "Test Lake Drake");
    sc.card(A, Hand, "Test Plain Cat");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.pass_all().pass_all();
    s.cast("Test Plain Cat").pay().pass_all();
    let late = s.find(A, Battlefield, "Test Plain Cat").unwrap();
    assert!(!chars(&s.st, late).has(Keyword::Flying));
    assert!(chars(&s.st, id).has(Keyword::Flying));
    for _ in 0..90 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        } else {
            s.pass();
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!chars(&s.st, id).has(Keyword::Flying));
}
#[test]
fn a_graveyard_donor_must_be_your_creature_card() {
    let mut sc = scene(&CAPTAIN.replace(
        "SharedKeywordsZone$ Battlefield",
        "SharedKeywordsZone$ Graveyard",
    ));
    sc.card(A, Battlefield, "Test Snow Elf");
    sc.card(A, Graveyard, "Test Lake Drake");
    sc.card(B, Graveyard, "Test Snow Elf");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("creature card in your graveyard") && words.contains("landwalk"),
        "{words}"
    );
    s.pass_all().pass_all();
    assert!(chars(&s.st, id).has(Keyword::Flying));
    assert!(!chars(&s.st, id).has(Keyword::Haste));
}
#[test]
fn a_self_grant_changes_only_the_source() {
    let mut sc = scene(&CAPTAIN.replace(
        "PumpAll | ValidCards$ Creature.YouCtrl",
        "Pump | Defined$ Self",
    ));
    sc.card(A, Battlefield, "Test Lake Drake");
    let other = sc.card(A, Battlefield, "Test Plain Cat");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.pass_all().pass_all();
    assert!(chars(&s.st, id).has(Keyword::Flying));
    assert!(!chars(&s.st, other).has(Keyword::Flying));
}
#[test]
fn incomplete_or_unsupported_sharing_is_blocked() {
    for bad in [
        CAPTAIN.replace(
            "SharedKeywordsZone$ Battlefield",
            "SharedKeywordsZone$ Exile",
        ),
        CAPTAIN.replace(
            "SharedRestrictions$ Creature.YouCtrl",
            "SharedRestrictions$ Creature",
        ),
        CAPTAIN.replace("Flying & Skulk", "Fishing & Skulk"),
        CAPTAIN.replace("KW$", "Duration$ Permanent | KW$"),
        CAPTAIN.replace("ValidCards$ Creature.YouCtrl", "ValidCards$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
