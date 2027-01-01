//! CR 731.3. Build the merged position, then move it by ordinary spells.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response,
    objects::MergedPart,
    testing::Scenario,
    zones::Zone::{self, *},
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const CARDS: [&str; 3] = ["Test Silver Owl", "Test Amber Elk", "Test Copper Cub"];
const OWL: &str = "Name:Test Silver Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/1\nOracle:";
const ELK: &str = "Name:Test Amber Elk\nManaCost:2\nTypes:Creature Elk\nPT:2/2\nOracle:";
const CUB: &str = "Name:Test Copper Cub\nManaCost:3\nTypes:Creature Bear\nPT:3/2\nOracle:";
const BREAK: &str = "Name:Test Sever\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PASSAGE: &str = "Name:Test Wild Path\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const GUST: &str = "Name:Test Bright Gust\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(token: Option<usize>) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[OWL, ELK, CUB, BREAK, PASSAGE, GUST], &[]),
        1419,
    );
    let [top, second, third] = CARDS.map(|name| sc.card(A, Battlefield, name));
    if let Some(index) = token {
        sc.st
            .objects
            .get_mut(&[top, second, third][index])
            .unwrap()
            .is_token = true;
    }
    for id in [second, third] {
        let part = MergedPart::of(sc.st.object(id));
        sc.st.zones.battlefield.retain(|&p| p != id);
        sc.st.objects.remove(&id);
        sc.st.objects.get_mut(&top).unwrap().merged.push(part);
    }
    sc.tapped(top);
    for name in ["Test Sever", "Test Bright Gust", "Test Wild Path"] {
        sc.card(A, Hand, name);
    }
    (Script::new(sc.build()), top)
}
fn order(s: &mut Script, id: ObjectId, zone: Zone) {
    assert_eq!(s.kind(), ChoiceKind::OrderMeld { object: id, zone });
    assert_eq!(s.options().len(), 3);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Order(vec![1, 2, 0]));
    assert_eq!(
        s.count(|e| matches!(e,Event::ZoneChange{old,from:Battlefield,..} if *old==id)),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::MergedSeparated{old,..} if *old==id)),
        2
    );
}
#[test]
fn one_death_leaves_three_cards_and_no_mutations() {
    let (mut s, id) = scene(None);
    s.cast("Test Sever").target_object(id).pass_all();
    order(&mut s, id, Graveyard);
    assert!(s.st.zones.battlefield.is_empty());
    for name in CARDS {
        let card = s.find(A, Graveyard, name).unwrap();
        assert!(s.st.object(card).merged.is_empty());
        assert!(!s.st.object(card).is_token);
    }
}
#[test]
fn blink_finds_the_whole_group_and_each_returns_independently() {
    let (mut s, id) = scene(None);
    s.cast("Test Wild Path").target_object(id).pass_all();
    order(&mut s, id, Exile);
    assert_eq!(s.st.zones.battlefield.len(), 3);
    assert!(s.st.zones.exile.is_empty());
    for name in CARDS {
        let returned = s.find(A, Battlefield, name).unwrap();
        assert_ne!(returned, id);
        let o = s.st.object(returned);
        assert!(o.merged.is_empty() && !o.tapped);
    }
}
#[test]
fn return_to_hand_leaves_the_token_out_whichever_part_is_on_top() {
    for token in 0..3 {
        let (mut s, id) = scene(Some(token));
        s.cast("Test Bright Gust").target_object(id).pass_all();
        assert!(s.st.zones.battlefield.is_empty());
        for (idx, name) in CARDS.iter().enumerate() {
            assert_eq!(s.find(A, Hand, name).is_some(), idx != token);
        }
    }
}
