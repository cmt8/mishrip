//! D-1170. Each creature sees its own controller's actual counters.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOG: &str = "Name:Test Sour Fog\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Poison | Defined$ Opponent | Num$ 1 | SubAbility$ Each | SpellDescription$ Text.\n\
 SVar:Each:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Drop\n\
 SVar:Drop:DB$ PumpAll | ValidCards$ Creature.RememberedPlayerCtrl | NumAtt$ -X | NumDef$ -X\n\
 SVar:X:PlayerCountRemembered$Counters.Poison\nOracle:Text.";
const KEEP: &str = "Name:Test Filter\nManaCost:2\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidPlayer$ You | CounterType$ POISON | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Sour Cloud\nManaCost:1\nTypes:Artifact\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ POISON | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ValidCounterType$ POISON | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const CAT: &str = "Name:Test Fog Cat\nManaCost:4\nTypes:Creature Cat\nPT:6/7\nOracle:Text.";
const RAT: &str = "Name:Test Fog Rat\nManaCost:1\nTypes:Creature Rat\nPT:2/2\nOracle:Text.";
const POISON: &str = "Name:Test Sour Dart\nManaCost:0\nTypes:Instant\nA:SP$ Poison | ValidTgts$ Player | Num$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Snare\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(fog: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[fog, KEEP, DOUBLE, CAT, RAT, POISON, TRADE], &[]),
        1170,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Sour Fog", "Test Sour Dart", "Test Snare"]);
    sc
}
fn stats(s: &Script, id: ObjectId, loss: i32) {
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(6 - loss), Some(7 - loss)));
}
#[test]
fn replacements_precede_the_individual_counts_and_later_changes_do_not_matter() {
    let mut sc = scene(FOG);
    sc.card(A, Battlefield, "Test Sour Cloud");
    sc.card(C, Battlefield, "Test Filter");
    let a = sc.card(A, Battlefield, "Test Fog Cat");
    let b = sc.card(B, Battlefield, "Test Fog Cat");
    let c = sc.card(C, Battlefield, "Test Fog Cat");
    sc.card(B, Battlefield, "Test Fog Rat");
    sc.card(C, Battlefield, "Test Fog Rat");
    let mut st = sc.build();
    for (p, n) in [(A, 4), (B, 1), (C, 1)] {
        st.players[p.index()]
            .counters
            .insert(CounterKind::POISON, n);
    }
    let mut s = Script::new(st);
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Sour Fog").unwrap())).join(" ");
    assert!(
        text.contains("-1/-1 for each poison counter") && text.contains("until end of turn"),
        "{text}"
    );
    s.cast("Test Sour Fog").pass_all();
    stats(&s, a, 0);
    stats(&s, b, 3);
    stats(&s, c, 1);
    assert!(s.find(B, Graveyard, "Test Fog Rat").is_some());
    assert!(s.find(C, Battlefield, "Test Fog Rat").is_some());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.cast("Test Sour Dart").target_player(B).pass_all();
        assert_eq!(t.st.player(B).counters_of(CounterKind::POISON), 5);
        stats(t, b, 3);
        t.cast("Test Snare").target_object(b).pass_all();
        assert_eq!(chars(&t.st, b).controller, A);
        stats(t, b, 3);
        t.pass_all().pass_all();
        assert_eq!(t.st.turn.active, B);
        stats(t, b, 0);
        stats(t, c, 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn positive_modifier_can_use_a_different_supported_player_counter_for_all() {
    let fog = FOG
        .replace("RepeatPlayers$ Opponent", "RepeatPlayers$ Player")
        .replace("-X", "+X")
        .replace("Counters.Poison", "Counters.Experience");
    let mut sc = scene(&fog);
    let a = sc.card(A, Battlefield, "Test Fog Cat");
    let b = sc.card(B, Battlefield, "Test Fog Cat");
    let mut st = sc.build();
    st.players[A.index()]
        .counters
        .insert(CounterKind::EXPERIENCE, 2);
    let mut s = Script::new(st);
    s.cast("Test Sour Fog").pass_all();
    stats(&s, a, -2);
    stats(&s, b, 0);
}
#[test]
fn reject_a_mixed_count_different_recipient_or_extra_duration() {
    for bad in [
        FOG.replace("NumAtt$ -X", "NumAtt$ +X"),
        FOG.replace("Counters.Poison", "Counters.Mist"),
        FOG.replace("PlayerCountRemembered", "PlayerCountOpponents"),
        FOG.replace("Creature.RememberedPlayerCtrl", "Creature.YouCtrl"),
        FOG.replace("NumDef$ -X", "NumDef$ -X | Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
