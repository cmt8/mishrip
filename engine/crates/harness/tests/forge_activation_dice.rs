//! D-2203. See docs/rules-notes/d2203-activation-mana-dice.md.
use card_model::{ManaType::Green, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ENGINE: &str = "Name:Test Copper Cup
ManaCost:1
Types:Artifact
A:AB$ RollDice | Cost$ G G T | Amount$ Count$TotalManaSpent Treasure/Plus.1
Oracle:Text.";
const WATCH:&str="Name:Test Copper Dealer
ManaCost:1
Types:Creature Scout
PT:1/1
T:Mode$ RolledDie | ValidPlayer$ You | ValidResult$ GE4 | TriggerZones$ Battlefield | Execute$ Check
SVar:Check:DB$ Branch | BranchConditionSVar$ TriggerCount$Result | BranchConditionSVarCompare$ GE6 | TrueSubAbility$ Both | FalseSubAbility$ One
SVar:Both:DB$ Token | TokenScript$ c_3_3_a_test_car,c_a_test_chip
SVar:One:DB$ Token | TokenScript$ c_3_3_a_test_car
Oracle:Text.";
const CHIP: &str = "Name:Test Copper Cache\nManaCost:1\nTypes:Artifact Treasure\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | Amount$ 2\nOracle:Text.";
const ROLL: &str = "Name:Test Copper Spin\nManaCost:0\nTypes:Instant\nA:SP$ RollDice | Sides$ 3 | Amount$ 4 | Modifier$ 3\nOracle:Text.";
const COPY: &str = "Name:Test Copper Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem\nOracle:Copy target activated ability.";
const CAR: (&str, &str) = (
    "c_3_3_a_test_car",
    "Name:Test Copper Car\nManaCost:no cost\nTypes:Artifact Creature Robot\nPT:3/3\nOracle:",
);
const TOKEN: (&str, &str) = (
    "c_a_test_chip",
    "Name:Test Copper Chip\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:",
);

fn setup(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ENGINE, CHIP, ROLL, COPY, WATCH], &[CAR, TOKEN]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn batches(s: &Script) -> Vec<Vec<u32>> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::DiceRolled { natural, .. } = e {
                Some(natural.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn cr_602_2b_units_spent_are_distinct_from_units_produced() {
    for n in 0..=2 {
        let mut sc = setup(2203);
        let cup = sc.card(A, Battlefield, "Test Copper Cup");
        sc.cards(A, Battlefield, &["Forest", "Forest", "Test Copper Cache"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(cup)).join(" ");
        assert!(text.contains("from Treasures"), "{text}");
        s.tap("Forest", Green)
            .tap("Forest", Green)
            .tap("Test Copper Cache", Green);
        s.activate("Test Copper Cup");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        s.respond(Response::Allocate(vec![2 - n, n]));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            let rolls = batches(g);
            assert_eq!(rolls.len(), 1);
            assert_eq!(rolls[0].len(), 1 + n as usize);
            assert!(rolls[0].iter().all(|face| (1..=6).contains(face)));
        }
        assert_eq!(batches(&s), batches(&replay));
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn cr_707_10_an_activation_copy_has_no_mana_spent() {
    let mut sc = setup(802);
    sc.cards(A, Battlefield, &["Test Copper Cup", "Test Copper Cache"]);
    sc.card(A, Hand, "Test Copper Echo");
    let mut s = Script::new(sc.build());
    s.tap("Test Copper Cache", Green)
        .activate("Test Copper Cup")
        .pay();
    let ability = s.st.stack[0].id;
    s.cast("Test Copper Echo")
        .target_object(ability)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(batches(&s).iter().map(Vec::len).collect::<Vec<_>>(), [1, 3]);
}

#[test]
fn cr_706_2_branch_on_each_modified_result_in_the_same_batch() {
    let mut both = false;
    for seed in 0..12 {
        let mut sc = setup(seed);
        sc.card(A, Battlefield, "Test Copper Dealer");
        sc.card(A, Hand, "Test Copper Spin");
        let mut s = Script::new(sc.build());
        s.cast("Test Copper Spin").pay().pass_all();
        let faces = batches(&s);
        let hits = faces[0].iter().filter(|&&n| n == 3).count();
        both |= hits > 0 && hits < 4;
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 4);
        s.respond(Response::Order(vec![0, 1, 2, 3]));
        for _ in 0..4 {
            s.pass_all();
        }
        let count = |name: &str| {
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.name(id) == name)
                .count()
        };
        assert_eq!(count("Test Copper Car"), 4);
        assert_eq!(count("Test Copper Chip"), hits);
    }
    assert!(both);
}

#[test]
fn unbound_results_and_unknown_origins_are_rejected() {
    for bad in [
        ENGINE.replace("Treasure/", "Goblin/"),
        ENGINE.replace("Plus.1", "Minus.1"),
        ENGINE.replace("Plus.1", "Plus.0"),
        ENGINE.replace("Plus.1", "Plus.1 | ResultSVar$ X"),
        WATCH.replace("TriggerCount$Result", "TriggerCount$OtherResult"),
        WATCH
            .replace("RolledDie", "LifeGained")
            .replace(" | ValidResult$ GE4", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_106_3_count_only_units_from_matching_permanents() {
    for (kind, expected) in [("Creature", 1), ("Artifact", 3)] {
        let engine = ENGINE.replace("Treasure/", &format!("{kind}/"));
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&engine, CHIP], &[]),
            3200,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 9);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.cards(A, Battlefield, &["Test Copper Cup", "Test Copper Cache"]);
        let mut s = Script::new(sc.build());
        s.tap("Test Copper Cache", Green)
            .activate("Test Copper Cup")
            .pay()
            .pass_all();
        assert_eq!(batches(&s)[0].len(), expected);
    }
}
