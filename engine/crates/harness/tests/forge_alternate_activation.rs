//! D-2027. See docs/rules-notes/d2027-alternate-activation.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOOL: &str = "Name:Test Tide Dial\nManaCost:1\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ 4 T | AlternateCost$ G T | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | UnlessCost$ 2 | UnlessPayer$ TargetedController | SpellDescription$ Text.\nOracle:Text.";
const PET: &str = "Name:Test Tide Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:Text.";

fn scene(tool: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[tool, PET], &[]),
        2027,
    );
    for p in [A, B] {
        sc.library(p, "Island", 20);
    }
    let id = sc.card(A, Battlefield, "Test Tide Dial");
    (sc, id)
}
fn alternative(_: &Script, o: &OptionDesc) -> bool {
    matches!(o, OptionDesc::TapAlternative { .. })
}

#[test]
fn cr602_2b_both_prices_have_identical_targets_and_share_the_tap() {
    for alt in [false, true] {
        let (mut sc, id) = scene(TOOL);
        let pet = sc.card(B, Battlefield, "Test Tide Cat");
        let lands = sc.cards(A, Battlefield, &["Forest", "Island", "Island", "Island"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("{4}, {T} or pay {G}, {T}"), "{text}");
        let abilities: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::TapAlternative { ability, .. }
                | OptionDesc::ActivateAbility { ability, .. } => Some(*ability),
                _ => None,
            })
            .collect();
        assert_eq!(abilities.len(), 2);
        assert_eq!(abilities[0], abilities[1]);
        if alt {
            s.pick("second price", alternative);
        } else {
            s.activate("Test Tide Dial");
        }
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.target_object(pet).pay();
            assert!(g.st.object(id).tapped);
            assert_eq!(
                lands.iter().filter(|&&l| g.st.object(l).tapped).count(),
                if alt { 1 } else { 4 }
            );
            g.pass_all();
            if g.kind() == ChoiceKind::PayUnlessCost {
                g.pick("no", |_, o| *o == OptionDesc::Decline);
            }
            assert_eq!(g.st.zones.list(Hand, B).len(), 1);
            assert!(!g.has(alternative));
        }
        assert_eq!(save_json(&s.st), save_json(&restored.st));
    }
}

#[test]
fn cr118_12_target_controller_pays_separately_on_resolution() {
    let (mut sc, id) = scene(TOOL);
    let pet = sc.card(B, Battlefield, "Test Tide Cat");
    sc.cards(B, Battlefield, &["Plains", "Plains"]);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    s.pick("other price", alternative)
        .target_object(pet)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(pet).zone, Battlefield);
    assert!(s.st.zones.list(Hand, B).is_empty());
}

#[test]
fn cr107_5_shared_source_must_be_available_and_not_tap_for_its_own_price() {
    let mana = TOOL.replace(
        "Oracle:",
        "A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:",
    );
    for variant in 0..4 {
        let t = if variant == 1 {
            mana.replace(
                "Types:Artifact",
                "Types:Artifact Creature Construct\nPT:1/1",
            )
        } else {
            mana.clone()
        };
        let (mut sc, id) = scene(&t);
        if variant != 3 {
            sc.card(B, Battlefield, "Test Tide Cat");
        }
        if variant != 0 {
            sc.card(A, Battlefield, "Forest");
        }
        match variant {
            1 => sc.sick(id),
            2 => sc.tapped(id),
            _ => {}
        }
        let s = Script::new(sc.build());
        assert!(!s.has(alternative), "{variant}");
    }
}

#[test]
fn reject_mismatched_taps_mixed_and_variable_payments() {
    for bad in [
        "G",
        "T",
        "X T",
        "G T PayLife<1>",
        "4 T",
        "G T | ReduceCost$ 1",
    ] {
        assert!(
            !forge_test_blockers(&TOOL.replace("G T", bad)).is_empty(),
            "{bad}"
        );
    }
}
