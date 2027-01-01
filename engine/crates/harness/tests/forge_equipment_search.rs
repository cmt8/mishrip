//! D-1397. See docs/rules-notes/d1397-equipment-search.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SMITH: &str = "Name:Test Workshop\nManaCost:2\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ T | Origin$ Library | Destination$ Battlefield | ChangeType$ Card.Equipment+YouOwn | ChangeNum$ 1 | AttachAfter$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const BOOT: &str = "Name:Test Boot\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nK:Shroud\nOracle:Text.";
const HAWK: &str = "Name:Test High Hawk\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Protection:Artifact:artifacts\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SMITH, BOOT, FOX, HAWK], &[]),
        1397,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.cards(A, Library, &["Test Fox", "Test Workshop", "Test Boot"]);
    sc.cards(A, Battlefield, &["Test Workshop", "Test High Hawk"]);
    sc.card(B, Battlefield, "Test Fox");
    sc
}
fn search(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, "Test Workshop").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("attach it to a creature you control") && text.contains("shuffle"),
        "{text}"
    );
    s.activate("Test Workshop").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 1);
    s
}

#[test]
fn only_the_new_equipment_attaches_after_entry_and_before_the_shuffle() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, "Test Boot");
    let fox = sc.card(A, Battlefield, "Test Fox");
    let mut s = search(sc);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    let new = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != old && s.name(id) == "Test Boot")
        .unwrap();
    assert!(s.st.object(new).attached_to.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let from = g.events.len();
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.object(new).attached_to, Some(fox));
        assert_eq!(g.st.object(old).attached_to, None);
        let events = &g.events[from..];
        let attached = events
            .iter()
            .position(|e| matches!(e,Event::Attached{aura,to} if *aura==new && *to==fox))
            .unwrap();
        let shuffled = events
            .iter()
            .position(|e| matches!(e, Event::Shuffled { player: A }))
            .unwrap();
        assert!(attached < shuffled);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_failed_search_or_no_legal_host_still_shuffles() {
    for find in [true, false] {
        let mut sc = scene();
        if !find {
            sc.card(A, Battlefield, "Test Fox");
        }
        let mut s = search(sc);
        s.respond(Response::Pick(if find { vec![0] } else { vec![] }));
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Battlefield, "Test Boot").is_some(), find);
        assert_eq!(s.count(|e| matches!(e, Event::Attached { .. })), 0);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}

#[test]
fn different_filters_counts_and_zones_stay_blocked() {
    // A standalone fixture also supplies the catalog's Equipment subtype.
    let single = SMITH.replace("Types:Artifact", "Types:Artifact Equipment");
    assert!(forge_test_blockers(&single).is_empty());
    for bad in [
        single.replace("Card.Equipment", "Card.Aura"),
        single.replace("Creature.YouCtrl", "Creature"),
        single.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        single.replace("Library", "Hand"),
        single.replace("AttachAfter$", "NoShuffle$ True | AttachAfter$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
