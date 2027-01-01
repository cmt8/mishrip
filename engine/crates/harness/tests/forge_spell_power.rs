//! D-1822. Read the cast spell's power on resolution, separately
//! from the power of the permanent that observed the cast.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH:&str="Name:Test Cliff Scout
ManaCost:2
Types:Creature Cat
PT:1/2
T:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | Execute$ Grow | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Read
SVar:Read:DB$ Draw | ConditionCheckSVar$ TriggeredSpellAbility$CardPower | ConditionSVarCompare$ GE3 | SubAbility$ Roar
SVar:Roar:DB$ DamageAll | ValidPlayers$ Player.Opponent | ConditionCheckSVar$ TriggeredSpellAbility$CardPower | ConditionSVarCompare$ GE5 | NumDmg$ Strength
SVar:Strength:Count$CardPower
Oracle:Whenever you cast a creature spell, put a +1/+1 counter on this creature. If that spell has power 3 or greater, draw a card. If that spell has power 5 or greater, this creature deals damage equal to its power to each opponent.";
const STOP: &str = "Name:Test Closed Path\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Falling Rock\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(power: i32, watch: &str) -> (Scenario, ObjectId) {
    let cat = format!(
        "Name:Test Mountain Cat\nManaCost:0\nTypes:Creature Cat\nPT:{power}/2\nOracle:Text."
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, STOP, KILL, &cat], &[]),
        1822,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, "Test Cliff Scout");
    sc.card(A, Hand, "Test Mountain Cat");
    (sc, id)
}

#[test]
fn cr_608_2c_each_threshold_tests_the_spell_and_damage_uses_new_source_power() {
    for power in [2, 3, 4, 5, 7] {
        let (sc, id) = setup(power, WATCH);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
        assert!(
            text.contains("that spell has power 3") && text.contains("that spell has power 5"),
            "{text}"
        );
        s.cast("Test Mountain Cat");
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(
            s.st.object(id).counters.get(&CounterKind::PlusOne),
            Some(&1)
        );
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(power >= 3));
        assert_eq!(s.st.player(A).life, 40);
        for p in [B, C] {
            assert_eq!(s.st.player(p).life, if power >= 5 { 38 } else { 40 });
        }
    }
}
#[test]
fn cr_608_2h_departed_spell_and_source_retain_distinct_last_known_values() {
    let (mut sc, id) = setup(5, WATCH);
    sc.card(B, Hand, "Test Closed Path");
    sc.card(B, Hand, "Test Falling Rock");
    let mut s = Script::new(sc.build());
    s.cast("Test Mountain Cat");
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Closed Path")
        .target_object(spell)
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Mountain Cat").is_some());
    s.pass()
        .cast("Test Falling Rock")
        .target_object(id)
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        for p in [B, C] {
            assert_eq!(g.st.player(p).life, 39);
        }
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_107_1b_negative_power_fails_a_zero_minimum() {
    let (sc, _) = setup(-1, &WATCH.replace("GE3", "GE0"));
    let mut s = Script::new(sc.build());
    s.cast("Test Mountain Cat").pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
#[test]
fn refuse_other_subjects_nonspell_events_and_unbound_thresholds() {
    for bad in [
        WATCH.replace(
            "SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You",
            "ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self",
        ),
        WATCH.replace("GE3", "GEX"),
        WATCH.replace(
            "TriggeredSpellAbility$CardPower",
            "TriggeredSpellAbility$CardToughness",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
