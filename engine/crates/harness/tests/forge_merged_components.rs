//! D-1418. Structural checks before the mutation casting path.
use card_model::{CardDefId, FaceDown};
use engine_core::{
    GameConfig, GameState, ObjectId, PlayerId, objects::MergedPart, testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json};
const FOX: &str = "Name:Test Midnight Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Dawn Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/2\nOracle:";
fn scene() -> (GameState, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, BIRD], &[]),
        1418,
    );
    let a = PlayerId(0);
    let top = sc.card(a, Battlefield, "Test Midnight Fox");
    let under = sc.card(a, Battlefield, "Test Dawn Owl");
    (sc.build(), top, under)
}
#[test]
fn one_object_with_distinct_physical_ids_round_trips() {
    let (mut st, top, under) = scene();
    let mut lower = MergedPart::of(st.object(under));
    assert_eq!(lower.visible_card(), st.object(under).card);
    lower.face_down = Some(FaceDown::Manifest);
    assert_eq!(lower.visible_card(), CardDefId::FACE_DOWN);
    st.zones.battlefield.retain(|id| *id != under);
    st.objects.remove(&under);
    st.objects.get_mut(&top).unwrap().merged.push(lower);
    st.check_invariants().unwrap();
    let again = load_json(&save_json(&st)).unwrap();
    assert_eq!(again.object(top).merged, [lower]);
    assert_eq!(st.state_hash(), again.state_hash());
    st.objects.get_mut(&top).unwrap().merged.push(lower);
    assert!(st.check_invariants().is_err());
}
#[test]
fn a_card_cannot_be_in_the_stack_of_components_and_a_different_permanent() {
    let (mut st, top, under) = scene();
    let lower = MergedPart::of(st.object(under));
    st.objects.get_mut(&top).unwrap().merged.push(lower);
    assert!(st.check_invariants().is_err());
}
