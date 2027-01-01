//! D-576. See docs/rules-notes/d576-self-and-host.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Moss Wisp";
const WISP: &str = "Name:Test Moss Wisp\nManaCost:0\nTypes:Enchantment Creature Spirit\nPT:0/0\nK:Bestow:1\n\
S:Mode$ Continuous | Affected$ Card.Self,Card.EnchantedBy | AddPower$ X | AddToughness$ X | Description$ Text.\n\
SVar:X:Count$Valid Creature.YouCtrl,Aura.YouCtrl\nOracle:Test Moss Wisp and enchanted creature each get +1/+1 for each creature you control and +1/+1 for each Aura you control.";
const RIDER: &str = "Name:Test Oak Rider\nManaCost:0\nTypes:Creature Elf\nPT:3/3\nOracle:";
const DROP: &str = "Name:Test Felling\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const MANTLE: &str = "Name:Test Oak Mantle\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
fn scene(graves: bool) -> Scenario {
    let mist = WISP
        .replace("Creature.YouCtrl,Aura.YouCtrl", "Creature")
        .replace("Count$Valid ", "Count$ValidGraveyard ")
        .replace(
            "for each creature you control and +1/+1 for each Aura you control",
            "for each creature card in all graveyards",
        );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[if graves { &mist } else { WISP }, RIDER, DROP, MANTLE],
            &[],
        ),
        576,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &[NAME, "Test Felling"]);
    sc
}
#[test]
fn cr_613_4c_creature_counts_itself_and_other_creatures_as_they_arrive() {
    let mut sc = scene(false);
    sc.cards(A, Hand, &["Test Oak Rider", "Test Oak Mantle"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    let wisp = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(wisp)).join(" ");
    assert!(
        text.contains("Enchanted creature") && text.contains("Aura you control"),
        "{text}"
    );
    assert_eq!(chars(&s.st, wisp).power, Some(1));
    s.cast("Test Oak Rider").pay().pass_all();
    assert_eq!(chars(&s.st, wisp).power, Some(2));
    s.cast("Test Oak Mantle")
        .target_object(wisp)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, wisp).power, Some(3));
}
#[test]
fn cr_611_3a_controller_counts_own_objects_even_on_an_opposing_host() {
    let mut sc = scene(false);
    let host = sc.card(B, Battlefield, "Test Oak Rider");
    let rider = sc.card(A, Battlefield, "Test Oak Rider");
    sc.card(B, Battlefield, "Test Oak Rider");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(host).pay().pass_all();
    let wisp = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, host).power, Some(5));
    assert_eq!(chars(&s.st, wisp).power, None);
    s.cast("Test Felling").target_object(rider).pay().pass_all();
    assert_eq!(chars(&s.st, host).power, Some(4));
}
#[test]
fn cr_704_5f_on_detachment_count_the_new_graveyard_card() {
    let mut sc = scene(true);
    sc.cards(B, Graveyard, &["Test Oak Rider", "Forest"]);
    sc.card(A, Graveyard, "Test Oak Rider");
    let host = sc.card(B, Battlefield, "Test Oak Rider");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(host).pay().pass_all();
    let wisp = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, host).power, Some(5));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Felling").target_object(host).pay().pass_all();
        assert_eq!(chars(&g.st, wisp).power, Some(3));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn do_not_guess_other_effects_or_missing_enchant() {
    let plain = WISP.replace(
        "Count$Valid Creature.YouCtrl,Aura.YouCtrl",
        "Count$ValidGraveyard Creature",
    );
    assert!(forge_test_blockers(&plain).is_empty());
    for bad in [
        plain.replace("K:Bestow:1", ""),
        plain.replace("AddToughness$ X", "AddToughness$ 0"),
        plain.replace(
            "Description$ Text.",
            "AddKeyword$ Flying | Description$ Text.",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
