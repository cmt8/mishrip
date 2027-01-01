//! D-1175. A token Equipment grants its continuous effect only to its own host.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BLADE: &str = "Name:Test Willow Twig\nManaCost:no cost\nTypes:Artifact Equipment\nK:Equip:2\n\
 S:Mode$ Continuous | Affected$ Creature.EquippedBy | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Trample | Description$ Text.\nOracle:Equipped creature gets +1/+1 and has trample.\\nEquip {2}";
const SMITH: &str = "Name:Test Willow Artisan\nManaCost:0\nTypes:Creature Elf\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Forge | TriggerDescription$ Text.\n\
 SVar:Forge:DB$ Token | TokenScript$ test_twig | TokenOwner$ You\nOracle:Text.";
const BEAR: &str = "Name:Test Willow Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/3\nOracle:Text.";
const TAKE: &str = "Name:Test Willow Thief\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Willow Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn re_equipping_changes_the_host_and_stealing_that_creature_does_not_detach() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SMITH, BEAR, TAKE, REMOVE], &[("test_twig", BLADE)]),
        1175,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &["Test Willow Artisan", "Test Willow Cut"]);
    sc.card(B, Hand, "Test Willow Thief");
    sc.cards(A, Battlefield, &["Forest"; 6]);
    let bear = sc.card(A, Battlefield, "Test Willow Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Willow Artisan").pass_all().pass_all();
    let smith = s.find(A, Battlefield, "Test Willow Artisan").unwrap();
    let twig = s.find(A, Battlefield, "Test Willow Twig").unwrap();
    let text = rules_text(s.st.card_def(twig)).join(" ");
    assert!(
        text.contains("Equipped creature gets +1/+1") && text.contains("trample"),
        "{text}"
    );
    assert!(!chars(&s.st, bear).has(Keyword::Trample));
    s.activate("Test Willow Twig")
        .target_object(bear)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, bear).toughness, Some(4));
    assert!(!chars(&s.st, smith).has(Keyword::Trample));
    s.activate("Test Willow Twig").target_object(smith).pay();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut loaded] {
        t.pass_all();
        assert_eq!(chars(&t.st, bear).power, Some(2));
        assert!(chars(&t.st, smith).has(Keyword::Trample));
        t.pass()
            .cast("Test Willow Thief")
            .target_object(smith)
            .pass_all();
        assert_eq!(chars(&t.st, smith).controller, B);
        assert_eq!(chars(&t.st, twig).controller, A);
        assert_eq!(chars(&t.st, smith).power, Some(3));
        t.cast("Test Willow Cut").target_object(smith).pass_all();
        assert!(t.st.object(twig).attached_to.is_none());
        t.activate("Test Willow Twig")
            .target_object(bear)
            .pay()
            .pass_all();
        assert!(chars(&t.st, bear).has(Keyword::Trample));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn reject_unrelated_sources_other_zones_and_unchecked_qualifiers() {
    let blade = BLADE.replace("ManaCost:no cost", "ManaCost:2");
    assert!(forge_test_blockers(&blade).is_empty());
    for bad in [
        blade
            .replace("Artifact Equipment", "Artifact")
            .replace("K:Equip:2\n", ""),
        blade.replace("Creature.EquippedBy", "Creature.EquippedBy+Tapped"),
        blade.replace("Creature.EquippedBy", "Creature.EquippedBy,Creature"),
        blade.replace(
            "Creature.EquippedBy",
            "Creature.EquippedBy | AffectedZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
