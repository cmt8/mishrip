//! D-2005. A conditional entry replacement and a separate trigger.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Fox Captain";
const CAPTAIN: &str = "Name:Test Fox Captain\nManaCost:0\nTypes:Creature Fox\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Rally | CheckSVar$ Lost | TriggerDescription$ Text.\n\
 SVar:Rally:DB$ PutCounterAll | ValidCards$ Fox.YouCtrl+StrictlyOther | CounterType$ P1P1 | CounterNum$ 2\n\
 K:ETBReplacement:Other:Equip:Mandatory:Battlefield:Fox.YouCtrl+Other\n\
 SVar:Equip:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterType$ P1P1 | CounterNum$ 1 | ConditionCheckSVar$ Lost | SpellDescription$ Text.\n\
 SVar:Lost:Count$LifeOppsLostThisTurn\nOracle:Text.";
const FOX: &str = "Name:Test Fox Cub\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const HERON: &str = "Name:Test Fox Heron\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const TOKEN: &str =
    "Name:Test Fox Kit\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CREATE: &str = "Name:Test Vixen\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_kit | ValidTgts$ Player | TokenOwner$ Targeted | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Dull Edge\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Balm\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
fn scene(captain: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[captain, FOX, HERON, CREATE, LOSE, GAIN],
            &[("test_kit", TOKEN)],
        ),
        2005,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Fox Cub",
            "Test Fox Heron",
            "Test Dull Edge",
            "Test Balm",
            "Test Vixen",
        ],
    );
    sc
}
#[test]
fn cr_614_4_and_603_4_only_later_entrants_get_the_extra_counter() {
    for p in [A, B, C] {
        let mut sc = scene(CAPTAIN);
        let src = sc.card(A, Hand, NAME);
        let old = sc.card(A, Battlefield, "Test Fox Cub");
        let enemy = sc.card(B, Battlefield, "Test Fox Cub");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("additional +1/+1 counter")
                && words.contains("if an opponent lost life this turn"),
            "{words}"
        );
        s.cast("Test Dull Edge").target_player(p).pass_all();
        s.cast("Test Balm").target_player(p).pass_all();
        assert!(s.st.player(p).life > 40);
        s.cast(NAME).pass_all();
        let n = u32::from(p != A);
        assert_eq!(s.st.object(old).counters_of(CounterKind::PlusOne), 0);
        if n != 0 {
            s.pass_all();
        }
        let captain = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(s.st.object(captain).counters_of(CounterKind::PlusOne), 0);
        assert_eq!(s.st.object(old).counters_of(CounterKind::PlusOne), 2 * n);
        assert_eq!(s.st.object(enemy).counters_of(CounterKind::PlusOne), 0);
        s.cast("Test Fox Cub");
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let new = *g.st.zones.battlefield.last().unwrap();
            assert_eq!(g.st.object(new).counters_of(CounterKind::PlusOne), n);
            g.cast("Test Fox Heron").pass_all();
            let bird = g.find(A, Battlefield, "Test Fox Heron").unwrap();
            assert_eq!(g.st.object(bird).counters_of(CounterKind::PlusOne), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_614_12_the_condition_uses_the_controller_of_the_replacement_not_the_token() {
    for p in [A, B] {
        let mut sc = scene(&CAPTAIN.replace("Fox.YouCtrl+Other", "Fox.Other"));
        sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Dull Edge").target_player(p).pass_all();
        s.cast("Test Vixen").target_player(B).pass_all();
        let kit = s.find(B, Battlefield, "Test Fox Kit").unwrap();
        assert_eq!(
            s.st.object(kit).counters_of(CounterKind::PlusOne),
            u32::from(p == B)
        );
    }
}
#[test]
fn reject_unavailable_checks_dynamic_amounts_and_extra_clauses() {
    for bad in [
        CAPTAIN.replace("ConditionCheckSVar$ Lost", "ConditionCheckSVar$ Missing"),
        CAPTAIN.replace(
            "ConditionCheckSVar$ Lost",
            "ConditionCheckSVar$ Lost | ConditionSVarCompare$ LE3",
        ),
        CAPTAIN.replace(
            "ConditionCheckSVar$ Lost",
            "ConditionCheckSVar$ Lost | SubAbility$ Rally",
        ),
        CAPTAIN.replace("CounterNum$ 1", "CounterNum$ Lost"),
        CAPTAIN.replace("CounterNum$ 1", "CounterNum$ 0"),
        CAPTAIN
            .replace("ConditionCheckSVar$ Lost", "ConditionCheckSVar$ K")
            .replace(
                "Oracle:",
                "SVar:K:Count$wasCastFromYourHandByYou.1.0\nOracle:",
            ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
