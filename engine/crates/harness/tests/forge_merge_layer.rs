//! CR 613.2a, 731.2 and 702.140. Exercise the layer-one action
//! independently of the choice of a casting cost.
use card_model::{CounterKind, FaceDown, Keyword::*};
use engine_core::{
    GameConfig, GameState, ObjectId, PlayerId,
    actions::{GameAction, execute},
    copy,
    layers::chars,
    testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json};
const A: PlayerId = PlayerId(0);
const OWL: &str =
    "Name:Test Dawn Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Flying\nOracle:Flying";
const ELK: &str =
    "Name:Test Dawn Elk\nManaCost:3\nTypes:Creature Elk\nPT:3/4\nK:Vigilance\nOracle:Vigilance";
const WOLF: &str =
    "Name:Test Dawn Wolf\nManaCost:4\nTypes:Creature Wolf\nPT:4/5\nK:Haste\nOracle:Haste";
const FOX: &str =
    "Name:Test Dawn Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nK:Reach\nOracle:Reach";

fn scene() -> (Scenario, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[OWL, ELK, WOLF, FOX], &[]),
        1420,
    );
    let base = sc.card(A, Battlefield, "Test Dawn Owl");
    sc.counters(base, CounterKind::PlusOne, 1);
    sc.tapped(base);
    let other = sc.card(A, Battlefield, "Test Dawn Fox");
    let second = sc.card(A, Stack, "Test Dawn Wolf");
    let first = sc.card(A, Stack, "Test Dawn Elk");
    (sc, base, first, second, other)
}
fn merge(st: &mut GameState, object: ObjectId, spell: ObjectId, above: bool) {
    execute(
        st,
        GameAction::Mutate {
            object,
            spell,
            above,
        },
    );
    assert!(!st.objects.contains_key(&spell));
    st.check_invariants().unwrap();
    *st = load_json(&save_json(st)).unwrap();
}
fn copy_from(st: &mut GameState, object: ObjectId, original: ObjectId, until_end_of_turn: bool) {
    let values = copy::values(st, original);
    execute(
        st,
        GameAction::BecomeCopy {
            object,
            origin: None,
            values,
            until_end_of_turn,
        },
    );
}
#[test]
fn upper_component_supplies_identity_lower_components_supply_abilities_and_no_entry_occurs() {
    for above in [true, false] {
        let (sc, id, elk, wolf, fox) = scene();
        let mut st = sc.build();
        let before = st.object(id).timestamp;
        merge(&mut st, id, elk, above);
        merge(&mut st, id, wolf, !above);
        let o = st.object(id);
        assert!(o.tapped && !o.summoning_sick);
        assert_eq!((o.timestamp, o.merged.len()), (before, 2));
        assert!(st.zone_entries.is_empty() && st.stack.is_empty());
        let c = chars(&st, id);
        assert!(c.has(Flying) && c.has(Vigilance) && c.has(Haste) && !c.has(Reach));
        assert_eq!(c.power, Some(if above { 4 } else { 5 }));
        assert_eq!(c.mana_value(), if above { 3 } else { 4 });
        assert_eq!(
            c.name,
            if above {
                "Test Dawn Elk"
            } else {
                "Test Dawn Wolf"
            }
        );
        copy_from(&mut st, fox, id, false);
        let c = chars(&st, fox);
        assert!(c.has(Flying) && c.has(Vigilance) && c.has(Haste) && !c.has(Reach));
        assert_eq!(c.power, Some(if above { 3 } else { 4 }));
        assert!(st.object(fox).merged.is_empty());
    }
}
#[test]
fn merge_after_a_temporary_copy_still_applies_after_that_copy_expires() {
    for above in [true, false] {
        let (sc, id, elk, wolf, fox) = scene();
        let mut st = sc.build();
        merge(&mut st, id, elk, true);
        copy_from(&mut st, id, fox, true);
        merge(&mut st, id, wolf, above);
        let c = chars(&st, id);
        assert_eq!(c.power, Some(if above { 5 } else { 3 }));
        assert!(c.has(Reach) && c.has(Haste) && !c.has(Vigilance) && !c.has(Flying));
        execute(&mut st, GameAction::ExpireEndOfTurn);
        let c = chars(&st, id);
        assert_eq!(c.power, Some(if above { 5 } else { 4 }));
        assert!(c.has(Flying) && c.has(Vigilance) && c.has(Haste) && !c.has(Reach));
    }
}
#[test]
fn a_later_copy_temporarily_hides_even_a_permanent_copy_and_the_merge_after_it() {
    let (sc, id, elk, wolf, fox) = scene();
    let mut st = sc.build();
    copy_from(&mut st, id, fox, false);
    let elk_card = st.object(elk).card;
    merge(&mut st, id, elk, true);
    let view = engine_core::player_view(&st, PlayerId(1));
    let card = view.battlefield.iter().find(|o| o.id == id).unwrap();
    assert_eq!((card.card, card.printed, card.face), (elk_card, None, 0));
    assert_eq!(card.components.len(), 2);
    copy_from(&mut st, id, wolf, true);
    assert!(chars(&st, id).has(Haste) && !chars(&st, id).has(Reach));
    merge(&mut st, id, wolf, false);
    execute(&mut st, GameAction::ExpireEndOfTurn);
    let c = chars(&st, id);
    assert_eq!(c.power, Some(4));
    assert!(c.has(Reach) && c.has(Vigilance) && c.has(Haste) && !c.has(Flying));
}
#[test]
fn a_token_spell_copy_changes_token_status_only_on_top_and_cannot_reveal_a_hidden_card() {
    for above in [true, false] {
        let (mut sc, id, elk, _, _) = scene();
        sc.st.objects.get_mut(&id).unwrap().face_down = Some(FaceDown::Manifest);
        sc.st.objects.get_mut(&elk).unwrap().spell_copy = true;
        let mut st = sc.build();
        merge(&mut st, id, elk, above);
        let o = st.object(id);
        assert_eq!(o.is_token, above);
        assert_eq!(o.face_down.is_some(), !above);
        assert_eq!(o.merged[0].face_down.is_some(), above);
        let c = chars(&st, id);
        assert!(!c.has(Flying));
        assert_eq!(c.has(Vigilance), above);
    }
}
