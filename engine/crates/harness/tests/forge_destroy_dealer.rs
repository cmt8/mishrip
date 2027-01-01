//! D-597. See docs/rules-notes/d597-destroy-dealer.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Scalding Wall";
const WALL: &str = "Name:Test Scalding Wall\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ DamageDone | ValidSource$ Creature.inZoneBattlefield | ValidTarget$ You | Execute$ Burn | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Burn:DB$ Destroy | Defined$ TriggeredSourceLKICopy\n\
 Oracle:Whenever a creature deals damage to you, destroy it.";
const SPARK: &str = "Test Glowing Spark";
const CREATURE: &str = "Name:Test Glowing Spark\nManaCost:1\nTypes:Creature Elemental\nPT:3/1\nK:Shroud\n\
 A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Shroud";
const BLINK: &str = "Name:Test Sudden Vanishing\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target creature you control, then return that card to the battlefield under its owner's control.";
const SHIELD: &str = "Name:Test Spark Shield\nManaCost:1\nTypes:Artifact\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | PreventionEffect$ True | ReplaceWith$ Cool | Description$ Text.\n\
 SVar:Cool:DB$ ReplaceDamage | Amount$ 2\nOracle:Text.";
const BOLT: &str = "Name:Test Spark Storm\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(creature: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WALL, creature, BLINK, SHIELD, BOLT], &[]),
        597,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.card(B, Battlefield, NAME);
    sc.card(A, Battlefield, SPARK);
    sc.cards(A, Hand, &["Test Sudden Vanishing", "Test Spark Storm"]);
    sc
}
#[test]
fn combat_and_noncombat_damage_destroy_even_a_shrouded_dealer() {
    for combat in [false, true] {
        let mut s = Script::new(scene(CREATURE).build());
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("a creature deals damage to you, destroy") && !text.contains("target"),
            "{text}"
        );
        let id = s.find(A, Battlefield, SPARK).unwrap();
        if combat {
            s.pass_all().pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: id,
                    defender: B,
                }
            });
            for _ in 0..35 {
                if !s.st.stack.is_empty() {
                    break;
                }
                assert_eq!(s.kind(), ChoiceKind::Priority);
                s.pass();
            }
        } else {
            s.activate(SPARK).target_player(B).pay().pass_all();
        }
        assert_eq!(s.st.player(B).life, if combat { 37 } else { 38 });
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].subject, Some(id));
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert!(g.find(A, Graveyard, SPARK).is_some());
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn a_new_object_or_indestructible_creature_survives() {
    for blink in [false, true] {
        let mut s = Script::new(
            scene(&CREATURE.replace("Shroud", if blink { "Flying" } else { "Indestructible" }))
                .build(),
        );
        let original = s.find(A, Battlefield, SPARK).unwrap();
        s.activate(SPARK).target_player(B).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if blink {
            s.cast("Test Sudden Vanishing")
                .target_object(original)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(A, Battlefield, SPARK).unwrap() != original, blink);
    }
}
#[test]
fn a_sacrificed_dealer_still_triggers_but_nothing_is_destroyed() {
    let mut s = Script::new(scene(&CREATURE.replace("Cost$ 0", "Cost$ Sac<1/CARDNAME>")).build());
    let id = s.find(A, Battlefield, SPARK).unwrap();
    s.activate(SPARK).target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, Some(id));
    let card = s.find(A, Graveyard, SPARK);
    assert!(card.is_some());
    s.pass_all();
    assert_eq!(s.find(A, Graveyard, SPARK), card);
}
#[test]
fn ignore_other_recipients_prevented_damage_and_spell_sources() {
    let mut sc = scene(CREATURE);
    sc.card(B, Hand, "Test Spark Shield");
    let mut s = Script::new(sc.build());
    s.activate(SPARK).target_player(C).pay().pass_all();
    s.cast("Test Spark Storm").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert!(s.st.stack.is_empty());
    let mut sc = scene(CREATURE);
    sc.card(B, Battlefield, "Test Spark Shield");
    let mut s = Script::new(sc.build());
    s.activate(SPARK).target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unsupported_dealers_or_target_links() {
    for bad in [
        WALL.replace("Creature.inZoneBattlefield", "Creature.inZoneHand"),
        WALL.replace("ValidTarget$ You", "ValidTarget$ Player"),
        WALL.replace("TriggeredSourceLKICopy", "TriggeredTargetLKICopy"),
        WALL.replace(
            "Defined$ TriggeredSourceLKICopy",
            "Defined$ TriggeredSourceLKICopy | SubAbility$ Unknown",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
