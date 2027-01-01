//! D-1834. Optional batch entry from the ability's own public exile group.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Reed Herald";
const HERALD:&str="Name:Test Reed Herald
ManaCost:3
Types:Legendary Planeswalker Test
Loyalty:2
A:AB$ Dig | Cost$ SubCounter<2/LOYALTY> | DigNum$ 4 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | Planeswalker$ True | Ultimate$ True | SubAbility$ Rescue | SpellDescription$ Text.
SVar:Rescue:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | ChangeType$ Creature.IsRemembered,Land.IsRemembered | Hidden$ True | ChangeNum$ N | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:N:Count$ValidExile Creature.IsRemembered,Land.IsRemembered
Oracle:You may put any number of those cards onto the battlefield.";
const BIRD: &str = "Name:Test Reed Wren\nManaCost:1\nTypes:Creature Bird\nPT:2/1\nOracle:";
const LAMP: &str = "Name:Test Reed Lamp\nManaCost:1\nTypes:Artifact\nOracle:";
const AURA: &str = "Name:Test Reed Growth\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Land\nOracle:Enchant land";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, BIRD, LAMP, AURA], &[]),
        1834,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 5);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 2);
    sc
}
#[test]
fn any_number_of_two_different_kinds_but_only_from_this_exile() {
    let mut sc = scene(HERALD);
    let old = sc.card(A, Exile, "Swamp");
    let bottom = sc.card(A, Library, "Island");
    sc.cards(
        A,
        Library,
        &["Test Reed Lamp", "Test Reed Wren", "Forest", "Mountain"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number") && text.contains("from among them"),
        "{text}"
    );
    s.activate(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    assert_eq!(s.options().len(), 3);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        let keep = g
            .options()
            .iter()
            .enumerate()
            .filter_map(|(i, opt)| {
                matches!(opt,OptionDesc::Card{card} if g.name(*card)!="Mountain").then_some(i)
            })
            .collect();
        g.respond(Response::Pick(keep));
        for name in ["Forest", "Test Reed Wren"] {
            assert!(!g.st.object(g.find(A, Battlefield, name).unwrap()).tapped);
        }
        assert!(g.find(A, Exile, "Mountain").is_some());
        assert!(g.find(A, Exile, "Test Reed Lamp").is_some());
        assert_eq!(g.st.object(old).zone, Exile);
        assert_eq!(g.st.zones.libraries[A.index()], [bottom]);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn optional_even_with_a_short_library() {
    for count in [0, 2] {
        let mut sc = scene(HERALD);
        sc.cards(A, Library, &["Swamp", "Test Reed Wren"]);
        let mut s = Script::new(sc.build());
        s.activate(NAME).pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        s.respond(Response::Pick((0..count).collect()));
        assert_eq!(s.st.zones.exile.len(), 2 - count);
        assert_eq!(s.st.zones.battlefield.len(), count);
    }
}
#[test]
fn a_newly_exiled_aura_must_have_a_legal_host() {
    for host in [false, true] {
        let mut sc = scene(&HERALD.replace(
            "Creature.IsRemembered,Land.IsRemembered",
            "Enchantment.IsRemembered",
        ));
        if host {
            sc.card(A, Battlefield, "Forest");
        }
        sc.card(A, Library, "Test Reed Growth");
        let mut s = Script::new(sc.build());
        s.activate(NAME).pass_all();
        if host {
            s.respond(Response::Pick(vec![0]));
            assert!(s.find(A, Battlefield, "Test Reed Growth").is_some());
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(A, Exile, "Test Reed Growth").is_some());
        }
    }
}
#[test]
fn reject_different_batches_counts_and_destinations() {
    for bad in [
        HERALD.replace("Count$ValidExile Creature", "Count$ValidExile Artifact"),
        HERALD.replace("Hidden$ True", "Hidden$ True | Mandatory$ True"),
        HERALD.replace("Creature.IsRemembered", "Sorcery.IsRemembered"),
        HERALD.replace("Land.IsRemembered", "Land"),
        HERALD.replace("Destination$ Battlefield", "Destination$ Hand"),
        HERALD.replace("RememberChanged$ True", "RememberChanged$ False"),
        HERALD.replace("You may put any number", "Put all"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
