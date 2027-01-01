//! CR 731.3d–e. A token merged with a card can have two destinations.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD: &str = "Name:Test Dust Well\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Send | Description$ Text.\n\
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | WithCountersType$ VOID\nOracle:Text.";
const ALL: &str = "Name:Test Storm Well\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const WATCH: &str = "Name:Test Dust Bell\nManaCost:1\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Creature | Origin$ Battlefield | Destination$ Graveyard | Execute$ Prize | TriggerDescription$ Text.\n\
SVar:Prize:DB$ GainLife | LifeAmount$ 2\n\
A:AB$ Destroy | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const OTTER: &str = "Name:Test Dust Otter\nManaCost:1\nTypes:Creature Otter\nPT:1/1\nOracle:";
const CAT: &str =
    "Name:Test Dust Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/2\nK:Mutate:1\nOracle:Text.";

fn destruction(token: bool, above: bool, all: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FIELD, ALL, WATCH, OTTER, CAT], &[]),
        1423,
    );
    let id = sc.card(A, Battlefield, "Test Dust Otter");
    sc.st.objects.get_mut(&id).unwrap().is_token = token;
    let well = sc.card(B, Battlefield, "Test Dust Well");
    if all {
        sc.card(B, Battlefield, "Test Storm Well");
    }
    sc.cards(A, Battlefield, &["Test Dust Bell", "Forest"]);
    sc.card(A, Hand, "Test Dust Cat");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Dust Cat")
        .target_object(id)
        .pay()
        .pass_all();
    s.pick("merge", |_, o| *o == OptionDesc::Mutate { above });
    s.activate("Test Dust Bell")
        .target_object(id)
        .pay()
        .pass_all();
    (s, id, well)
}
fn choose_order(s: &mut Script, id: ObjectId) {
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: id,
            zone: Exile
        }
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Order(vec![1, 0]));
}
#[test]
fn upper_token_dies_and_the_lower_card_is_exiled_with_the_counter() {
    let (mut s, id, _) = destruction(true, false, false);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e,Event::ZoneChange{old,to:Graveyard,..} if *old==id)),
        1
    );
    let cat = s.find(A, Exile, "Test Dust Cat").unwrap();
    assert_eq!(s.st.object(cat).counters_of(CounterKind::VOID), 1);
    assert!(s.find(A, Graveyard, "Test Dust Otter").is_none());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn upper_card_carries_every_component_through_the_same_replacement() {
    for token in [true, false] {
        let (mut s, id, _) = destruction(token, true, false);
        choose_order(&mut s, id);
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e,Event::ZoneChange{old,to:Exile,..} if *old==id)),
            1
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::MergedSeparated{old,to:Exile,..} if *old==id)),
            1
        );
        let cat = s.find(A, Exile, "Test Dust Cat").unwrap();
        assert_eq!(s.st.object(cat).counters_of(CounterKind::VOID), 1);
        if !token {
            let otter = s.find(A, Exile, "Test Dust Otter").unwrap();
            assert_eq!(s.st.object(otter).counters_of(CounterKind::VOID), 1);
        }
    }
}
#[test]
fn only_the_token_can_still_be_redirected_after_a_card_only_replacement() {
    for mark in [false, true] {
        let (mut s, id, well) = destruction(true, false, true);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            "first replacement",
            |_, o| matches!(o, OptionDesc::Replacement{source,..} if (*source==well)==mark),
        );
        choose_order(&mut s, id);
        assert!(s.st.stack.is_empty());
        let cat = s.find(A, Exile, "Test Dust Cat").unwrap();
        assert_eq!(
            s.st.object(cat).counters_of(CounterKind::VOID),
            u32::from(mark)
        );
    }
}
