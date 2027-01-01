//! D-516. See docs/rules-notes/d516-subtype-alternative.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Command, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HALL: &str = "Name:Test Hall\nManaCost:7\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Wolf | MayPlay$ True | MayPlayWithoutManaCost$ True | MayPlayDontGrantZonePermissions$ True | AffectedZone$ Hand,Graveyard,Library,Exile,Command | Description$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Leader\nManaCost:7 W\nTypes:Legendary Creature Wolf\nPT:5/4\nOracle:";
const MODAL: &str = "Name:Test Moth\nManaCost:3\nTypes:Creature Insect\nPT:1/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Pack\nManaCost:8\nTypes:Creature Wolf\nPT:5/5\nOracle:";
const DOOR: &str = "Name:Test Door\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Creature | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const PLAY: &str = "Name:Test Fresh Start\nManaCost:0\nTypes:Instant\n\
A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ PlayIt | SpellDescription$ Text.\n\
SVar:PlayIt:DB$ Play | Defined$ Remembered | Controller$ You | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile the top card of your library. You may play that card now.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HALL, WOLF, MODAL, DOOR, PLAY], &[]),
        516,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Hall");
    sc
}
#[test]
fn cr_712_8_check_the_proposed_face_and_the_zone_separately() {
    let mut sc = setup();
    let hand = sc.card(A, Hand, "Test Moth");
    sc.card(A, Graveyard, "Test Leader");
    sc.card(B, Hand, "Test Leader");
    let mut s = Script::new(sc.build());
    let alts: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::CastWith { card, face, .. } = o {
                Some((*card, *face))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(alts, [(hand, 1)]);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("back", |_, o| {
        matches!(o, OptionDesc::CastWith { face: 1, .. })
    })
    .pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).face == 1)
    );
}
#[test]
fn cr_118_9a_use_an_unrelated_graveyard_permission_once() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Door");
    sc.cards(A, Graveyard, &["Test Leader"; 2]);
    let mut s = Script::new(sc.build());
    s.pick("type", |_, o| {
        matches!(o, OptionDesc::GraveyardPlay { alt: Some(_), .. })
    })
    .pass_all();
    assert!(s.find(A, Battlefield, "Test Leader").is_some());
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::GraveyardPlay { .. } | OptionDesc::CastWith { .. }
    )));
}
#[test]
fn cr_903_8_the_command_zone_still_taxes_the_spell() {
    for lands in 1..=2 {
        let mut sc = setup();
        let card = sc.commander(A, Command, "Test Leader");
        sc.cards(A, Battlefield, &vec!["Forest"; lands]);
        let mut st = sc.build();
        let ci = st.object(card).card_instance;
        st.players[0].commander_casts.insert(ci, 1);
        let mut s = Script::new(st);
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::CastWith { .. })),
            lands == 2
        );
        if lands == 2 {
            s.cast_with("Test Leader").pay().pass_all();
            assert_eq!(s.st.player(A).commander_casts[&ci], 2);
        }
    }
}
#[test]
fn cr_608_2g_the_resolving_permission_has_no_required_price() {
    let mut sc = setup();
    sc.card(A, Library, "Test Leader");
    sc.card(A, Hand, "Test Fresh Start");
    let mut s = Script::new(sc.build());
    s.cast("Test Fresh Start").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.options().len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("free", |_, o| matches!(o, OptionDesc::CastWith { .. }))
            .pass_all();
        assert!(g.find(A, Battlefield, "Test Leader").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn reject_unknown_filters_and_zone_changes() {
    for bad in [
        HALL.replace("Wolf", "Card"),
        HALL.replace("Wolf", "Wolf.YouOwn"),
        HALL.replace(
            "DontGrantZonePermissions$ True",
            "DontGrantZonePermissions$ False",
        ),
        HALL.replace(",Exile", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
