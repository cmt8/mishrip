//! D-653. Before an entry from a named zone. See docs/rules-notes/d653-prohibit-entries.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEAL: &str = "Name:Test Closed Gate\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\n\
S:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Creature cards in graveyards and libraries can't enter the battlefield.\\nPlayers can't cast spells from graveyards or libraries.";
const BIRD: &str = "Name:Test Gate Swallow\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Greet | TriggerDescription$ Text.\nSVar:Greet:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const RETURN: &str = "Name:Test Wake Up\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Permanent.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const SEARCH: &str = "Name:Test Bird Call\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GEM: &str = "Name:Test Quiet Gem\nManaCost:1\nTypes:Artifact\nOracle:";
const REMOVE: &str = "Name:Test Unseal\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Test Gate Swallow";
const GATE: &str = "Test Closed Gate";
fn scene(ban: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[ban, BIRD, RETURN, SEARCH, GEM, REMOVE], &[]),
        653,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.card(B, Battlefield, GATE);
    sc.cards(
        A,
        Hand,
        &["Test Wake Up", "Test Bird Call", OWL, "Test Unseal"],
    );
    sc
}
#[test]
fn graveyard_object_stays_put_without_entry_triggers_but_a_spell_can_enter() {
    let mut sc = scene(SEAL);
    let bird = sc.card(A, Graveyard, OWL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Battlefield, GATE).unwrap())).join(" ");
    assert!(
        text.contains("Creature cards in graveyards and libraries can't enter")
            && text.contains("can't cast"),
        "{text}"
    );
    s.cast("Test Wake Up").target_object(bird).pass_all();
    assert_eq!(s.find(A, Graveyard, OWL), Some(bird));
    assert!(s.st.stack.is_empty());
    s.cast(OWL).pass_all().pass_all();
    assert!(s.find(A, Battlefield, OWL).is_some());
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn the_library_search_and_shuffle_happen_even_when_the_card_cannot_enter() {
    for also_library in [false, true] {
        let ban = if also_library {
            SEAL.to_string()
        } else {
            SEAL.replace("Graveyard,Library", "Graveyard")
                .replace(" and libraries", "")
                .replace(" or libraries", "")
        };
        let mut sc = scene(&ban);
        let bird = sc.card(A, Library, OWL);
        let mut s = Script::new(sc.build());
        s.cast("Test Bird Call").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        let mut both = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut both] {
            g.pick("find bird", |_, o| *o == OptionDesc::Card { card: bird });
            assert_eq!(g.find(A, Battlefield, OWL).is_none(), also_library);
            assert_eq!(g.find(A, Library, OWL).is_some(), also_library);
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        }
        assert_eq!(s.st.state_hash(), both.st.state_hash());
    }
}
#[test]
fn restriction_depends_on_graveyard_characteristics_and_current_source() {
    for (which, name, barred) in [
        ("Creature.Other", "Test Quiet Gem", false),
        ("Permanent.nonLand", "Test Quiet Gem", true),
        ("Permanent.nonLand", "Forest", false),
        ("Permanent", "Forest", true),
    ] {
        let mut sc = scene(&SEAL.replace("Creature.Other", which).replace(
            "Creature cards",
            if which == "Creature.Other" {
                "Creature cards"
            } else if which == "Permanent.nonLand" {
                "Nonland permanent cards"
            } else {
                "Permanent cards"
            },
        ));
        let id = sc.card(A, Graveyard, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Wake Up").target_object(id).pass_all();
        assert_eq!(
            s.find(A, Graveyard, name).is_some(),
            barred,
            "{which} {name}"
        );
        assert_eq!(
            s.find(A, Battlefield, name).is_none(),
            barred,
            "{which} {name}"
        );
    }
    let mut sc = scene(SEAL);
    let bird = sc.card(A, Graveyard, OWL);
    let mut s = Script::new(sc.build());
    s.cast("Test Wake Up")
        .target_object(bird)
        .cast("Test Unseal")
        .target(GATE)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Battlefield, OWL).is_some());
}
#[test]
fn reject_other_zones_qualifiers_and_actions() {
    for bad in [
        SEAL.replace("Creature.Other", "Creature.Red"),
        SEAL.replace("Graveyard,Library", "Hand,Library"),
        SEAL.replace("Prevent$ True", "Prevent$ False"),
        SEAL.replace("CantHappen", "Updated"),
        SEAL.replace("ValidLKI$", "ValidCard$"),
        SEAL.replace("ActiveZones$ Battlefield", "ActiveZones$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
