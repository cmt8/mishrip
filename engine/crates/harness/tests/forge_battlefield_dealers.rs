//! D-721. See docs/rules-notes/d721-battlefield-dealers.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DOUBLE: &str = "Name:Test Glass Gallery\nManaCost:3\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Creature.YouCtrl+inZoneBattlefield | ValidTarget$ Permanent,Player | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ X\nSVar:X:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const PING: &str = "Name:Test Coal Beetle\nManaCost:1\nTypes:Creature Insect\nPT:2/3\n\
A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Cinder Beetle\nManaCost:1\nTypes:Creature Insect\nPT:2/3\n\
A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Coal Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STEEL: &str = "Name:Test Coal Golem\nManaCost:1\nTypes:Artifact Creature Golem\nPT:2/3\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PROTECT: &str = "Name:Test Grove Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/5\nR:Event$ DamageDone | Prevent$ True | ValidSource$ Artifact.Creature+inZoneBattlefield | ValidTarget$ Permanent,Player | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DOUBLE, PING, ASH, BOLT, STEEL, PROTECT], &[]),
        721,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn cr_608_2h_source_control_and_its_last_battlefield_zone_both_matter() {
    for (name, sacrificed) in [("Test Coal Beetle", false), ("Test Cinder Beetle", true)] {
        for owner in [A, B] {
            let mut sc = scene();
            let id = sc.card(owner, Battlefield, "Test Glass Gallery");
            sc.card(A, Battlefield, name);
            sc.card(A, Hand, "Test Coal Spark");
            let mut s = Script::new(sc.build());
            let words = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                words.contains("creature you control") && words.contains("damage"),
                "{words}"
            );
            s.activate(name).target_player(B);
            assert_eq!(s.find(A, Graveyard, name).is_some(), sacrificed);
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pass_all()
                .cast("Test Coal Spark")
                .target_player(B)
                .pass_all();
            assert_eq!(s.st.player(B).life, if owner == A { 34 } else { 36 });
        }
    }
}
#[test]
fn the_same_dealer_must_have_both_types() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Coal Golem", "Test Coal Beetle"]);
    let id = sc.card(B, Battlefield, "Test Grove Fox");
    let mut s = Script::new(sc.build());
    s.activate("Test Coal Golem").target_object(id).pass_all();
    assert_eq!(s.st.object(id).damage_marked, 0);
    s.activate("Test Coal Beetle").target_object(id).pass_all();
    assert_eq!(s.st.object(id).damage_marked, 2);
}
#[test]
fn an_unrecognized_zone_or_contamination_by_another_branch_stays_blocked() {
    for bad in [
        "inZoneGraveyard",
        "inZoneBattlefield+Mystery",
        "inZoneBattlefield,Sorcery",
    ] {
        assert!(!forge_test_blockers(&DOUBLE.replace("inZoneBattlefield", bad)).is_empty());
    }
}
#[test]
fn prevent_opponents_creature_damage_only_for_the_rest_of_this_turn() {
    let shelter = "Name:Test Muffled Bells\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | ReplacementEffects$ Quiet | SpellDescription$ Text.\n\
SVar:Quiet:Event$ DamageDone | Prevent$ True | ActiveZones$ Command | ValidSource$ Creature.OppCtrl+inZoneBattlefield | Description$ Text.\nOracle:Prevent all damage that would be dealt this turn by creatures your opponents control.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[shelter, PING, ASH], &[]),
        721,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Cinder Beetle");
    sc.card(B, Battlefield, "Test Coal Beetle");
    sc.card(A, Hand, "Test Muffled Bells");
    let mut s = Script::new(sc.build());
    s.cast("Test Muffled Bells")
        .pass_all()
        .activate("Test Cinder Beetle")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
    s.pass()
        .activate("Test Coal Beetle")
        .target_player(A)
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    for _ in 0..6 {
        if s.who() == B && s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    s.activate("Test Coal Beetle").target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 38);
}

#[test]
fn odd_mana_value_uses_stack_x_and_last_known_departed_sources() {
    let grant = DOUBLE.replace("Creature.YouCtrl+inZoneBattlefield", "Card.YouCtrl+cmcM21");
    let bolt = BOLT.replace("ManaCost:0", "ManaCost:X");
    for owner in [A, B] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&grant, ASH, &bolt], &[]),
            2223,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let gallery = sc.card(owner, Battlefield, "Test Glass Gallery");
        sc.cards(A, Battlefield, &["Test Cinder Beetle", "Forest"]);
        sc.cards(A, Hand, &["Test Coal Spark"; 2]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(gallery)).join(" ");
        assert!(words.contains("odd mana value"), "{words}");
        s.activate("Test Cinder Beetle").target_player(B).pass_all();
        let dealt = if owner == A { 4 } else { 2 };
        assert_eq!(s.st.player(B).life, 40 - dealt);
        s.cast("Test Coal Spark").x(0).target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 38 - dealt);
        s.cast("Test Coal Spark")
            .x(1)
            .target_player(B)
            .pay()
            .pass_all();
        assert_eq!(s.st.player(B).life, 38 - 2 * dealt);
    }
}
