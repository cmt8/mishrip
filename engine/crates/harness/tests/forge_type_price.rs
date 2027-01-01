//! D-880. A zero price for a creature spell with a particular type.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ALT: &str = "Name:Test Sea Bargain\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ AlternativeCost | ValidPlayer$ You | ValidCard$ Creature.Fish | Cost$ 0 | ValidSA$ Spell | Description$ Text.\nOracle:Text.";
const FISH: &str = "Name:Test Sea Fluke\nManaCost:4 U\nTypes:Creature Fish\nPT:3/5\nOracle:";
const RELIC: &str = "Name:Test Glowing Fin\nManaCost:5\nTypes:Kindred Artifact Fish\nOracle:";
const SHIFTER: &str = "Name:Test Wave Mask\nManaCost:4 G\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const MODAL: &str = "Name:Test Moss Crab\nManaCost:2 G\nTypes:Creature Crab\nPT:1/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Marsh Carp\nManaCost:3 B\nTypes:Creature Fish\nPT:2/2\nOracle:";
const EXTRA: &str = "Name:Test Sea Pike\nManaCost:3 G\nTypes:Creature Fish\nPT:4/4\n\
 A:SP$ PermanentCreature | Cost$ 3 G Discard<1/Card>\nOracle:As an additional cost to cast this spell, discard a card.";
const DOOR: &str = "Name:Test Sea Gate\nManaCost:1\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.Fish+YouOwn | MayPlay$ True | Condition$ PlayerTurn | MayPlayLimit$ 1 | AffectedZone$ Graveyard | EffectZone$ Battlefield | Description$ Text.\nOracle:Text.";

fn scene(owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ALT, FISH, RELIC, SHIFTER, MODAL, EXTRA, DOOR], &[]),
        880,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(owner, Battlefield, "Test Sea Bargain");
    sc
}

#[test]
fn require_both_types_and_the_right_controller_on_the_chosen_face() {
    for owner in [A, B] {
        let mut sc = scene(owner);
        sc.cards(
            A,
            Hand,
            &[
                "Test Sea Fluke",
                "Test Glowing Fin",
                "Test Wave Mask",
                "Test Moss Crab",
            ],
        );
        sc.card(B, Hand, "Test Sea Fluke");
        sc.card(A, Graveyard, "Test Sea Fluke");
        let s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(owner, Battlefield, "Test Sea Bargain").unwrap()))
                .join(" ");
        assert!(
            text.contains("pay {0}") && text.contains("Fish creature spells"),
            "{text}"
        );
        let mut prices: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::CastWith { card, face, .. } => Some(s.face_name(*card, *face)),
                _ => None,
            })
            .collect();
        prices.sort();
        if owner == B {
            assert!(prices.is_empty());
            continue;
        }
        assert_eq!(
            prices,
            ["Test Marsh Carp", "Test Sea Fluke", "Test Wave Mask"]
        );
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pick("fish face", |_, o| {
            matches!(o, OptionDesc::CastWith { face: 1, .. })
        })
        .pass_all();
        assert!(
            g.st.zones
                .battlefield
                .iter()
                .any(|&id| g.st.object(id).face == 1)
        );
    }
}

#[test]
fn the_zero_price_does_not_omit_a_discard() {
    for discard in [false, true] {
        let mut sc = scene(A);
        sc.card(A, Hand, "Test Sea Pike");
        if discard {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Sea Pike"), discard);
        if discard {
            s.cast_with("Test Sea Pike")
                .respond(Response::Pick(vec![0]))
                .pay()
                .pass_all();
            assert!(s.find(A, Battlefield, "Test Sea Pike").is_some());
            assert!(s.find(A, Graveyard, "Island").is_some());
        }
    }
}

#[test]
fn casting_from_a_graveyard_requires_a_separate_permission() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, "Test Sea Gate");
    sc.cards(A, Graveyard, &["Test Sea Fluke"; 2]);
    let mut s = Script::new(sc.build());
    s.pick("allowance", |_, o| {
        matches!(o, OptionDesc::ZoneCast { alt: Some(_), .. })
    })
    .pass_all();
    assert!(s.find(A, Battlefield, "Test Sea Fluke").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. } | OptionDesc::CastWith { .. })));
}

#[test]
fn reject_prices_for_other_players_in_other_zones_or_with_extra_conditions() {
    assert!(forge_test_blockers(ALT).is_empty());
    for (old, new) in [
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ("Creature.Fish", "Fish"),
        ("Creature.Fish", "Creature.Fish+YouOwn"),
        ("Creature.Fish", "Creature.PretendKind"),
        ("Cost$ 0", "Cost$ 1"),
        ("Cost$ 0", "Cost$ 0 | EffectZone$ All"),
        ("Cost$ 0", "Cost$ 0 | Condition$ PlayerTurn"),
        ("ValidSA$ Spell", "ValidSA$ Activated"),
        ("Types:Artifact", "Types:Instant"),
    ] {
        assert!(
            !forge_test_blockers(&ALT.replace(old, new)).is_empty(),
            "{old} -> {new}"
        );
    }
}
