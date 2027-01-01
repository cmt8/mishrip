//! D-913. CR 115.4, 120.9, 608.2b,h. Invented scripts.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Sky Echo\nManaCost:3\nTypes:Creature Bird\nPT:2/5\n\
 T:Mode$ DamageDoneOnce | ValidTarget$ Bird.YouCtrl | TriggerZones$ Battlefield | Execute$ Repeat | TriggerDescription$ Text.\n\
 SVar:Repeat:DB$ DealDamage | NumDmg$ N | DamageSource$ TriggeredTarget | ValidTgts$ Any.!Bird\n\
 SVar:N:TriggerCount$DamageAmount\nOracle:Whenever a Bird you control is dealt damage, it deals that much damage to any target that isn't a Bird.";
const BIRD: &str =
    "Name:Test Cloud Healer\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Lifelink\nOracle:Lifelink";
const CRAB: &str = "Name:Test Crag Crab\nManaCost:2\nTypes:Creature Crab\nPT:2/4\nOracle:";
const SHIFT: &str = "Name:Test Ruffle\nManaCost:0\nTypes:Instant\n\
 A:SP$ Animate | ValidTgts$ Creature | RemoveCreatureTypes$ True | Types$ Bird | SpellDescription$ Text.\nOracle:Text.";
const BURN: &str = "Name:Test Heat Wave\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SAVE: &str = "Name:Test Cool Wave\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Creature | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CAST: &str = "Name:Test Cloud Lore\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.Adventure,Bird | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Burn | TriggerDescription$ Text.\n\
 SVar:Burn:DB$ DealDamage | ValidTgts$ Any.!IsCommander | NumDmg$ N\n\
 SVar:N:TriggeredSpellAbility$CardManaCostLKI\nOracle:Whenever you cast an Adventure or Bird spell, Test Cloud Lore deals damage equal to its mana value to any target that isn't a commander.";
const ROUTE: &str = "Name:Test Crag Pony\nManaCost:1\nTypes:Creature Horse\nPT:1/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\n\
 Name:Test Crag Trail\nManaCost:3\nTypes:Sorcery Adventure\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, BIRD, CRAB, SHIFT, BURN, SAVE, CAST, ROUTE], &[]),
        913,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Heat Wave", "Test Ruffle", "Test Cool Wave"],
    );
    sc
}
fn target(s: &Script, id: ObjectId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Object(id),
    })
}
#[test]
fn the_hit_creature_deals_the_actual_amount_even_after_lethal_damage() {
    for prevent in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Sky Echo");
        let bird = sc.card(A, Battlefield, "Test Cloud Healer");
        let other = sc.card(B, Battlefield, "Test Cloud Healer");
        let creature = sc.card(C, Battlefield, "Test Crag Crab");
        let land = sc.card(B, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("any target that isn't a Bird") && text.contains("it deals that much"),
            "{text}"
        );
        if prevent {
            s.cast("Test Cool Wave").target_object(bird).pass_all();
        }
        s.cast("Test Heat Wave").target_object(bird).pass_all();
        assert_eq!(
            s.find(A, Graveyard, "Test Cloud Healer").is_some(),
            !prevent
        );
        for id in [source, bird, other, land] {
            assert!(!target(&s, id));
        }
        assert!(target(&s, creature));
        for player in [A, B, C] {
            assert!(s.options().contains(&OptionDesc::Target {
                target: Target::Player(player)
            }));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.target_player(B).pass_all();
            let n = if prevent { 1 } else { 2 };
            assert_eq!(g.st.player(B).life, 40 - n);
            assert_eq!(g.st.player(A).life, 40 + n);
        }
        assert!(
            s.events[mark..]
                .iter()
                .any(|e| matches!(e,Event::DamageDealt{source,..}if *source==bird))
        );
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn newly_excluded_targets_are_illegal_and_opposing_recipients_do_not_trigger() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Sky Echo");
    let bird = sc.card(B, Battlefield, "Test Cloud Healer");
    let crab = sc.card(C, Battlefield, "Test Crag Crab");
    sc.card(A, Hand, "Test Heat Wave");
    let mut s = Script::new(sc.build());
    s.cast("Test Heat Wave").target_object(bird).pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Heat Wave")
        .target_object(source)
        .pass_all()
        .target_object(crab);
    s.cast("Test Ruffle")
        .target_object(crab)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(crab).damage_marked, 0);
}
#[test]
fn commander_exclusion_checks_the_designation_and_adventure_uses_the_cast_face() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Cloud Lore");
    let leader = sc.commander(B, Battlefield, "Test Crag Crab");
    let other = sc.card(C, Battlefield, "Test Crag Crab");
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.cards(A, Hand, &["Test Crag Pony", "Test Cloud Healer"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(text.contains("any target that isn't a commander"), "{text}");
    s.cast_face("Test Crag Trail").pay();
    assert!(!target(&s, leader) && target(&s, other));
    s.target_object(other).pass_all().pass_all();
    assert_eq!(s.st.object(other).damage_marked, 3);
    s.cast("Test Crag Pony").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Cloud Healer")
        .pay()
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 39);
}
#[test]
fn unknown_exclusions_and_ambiguous_recipients_stay_blocked() {
    for bad in [
        WATCH.replace("Any.!Bird", "Any.!Mystery"),
        WATCH.replace("Any.!Bird", "Any.!Bird+YouCtrl"),
        WATCH.replace("Any.!Bird", "Any.!Bird | TargetMax$ 2"),
        WATCH.replace("Bird.YouCtrl", "Player"),
        WATCH.replace("DamageDoneOnce", "DamageDealtOnce"),
        WATCH.replace("TriggeredTarget", "TriggeredTargetController"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
