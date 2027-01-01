//! D-181. Invented dice. Rules in docs/rules-notes/d181-roll-dice.md.
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, GameState, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TABLE: &str = "Name:Test Table\nManaCost:U\nTypes:Instant\n\
    A:SP$ RollDice | ResultSubAbilities$ Else:Other,1-3:Low,5:High | SubAbility$ After | SpellDescription$ Text.\n\
    SVar:Low:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
    SVar:High:DB$ GainLife | Defined$ You | LifeAmount$ 2\n\
    SVar:Other:DB$ LoseLife | Defined$ You | LifeAmount$ 3\n\
    SVar:After:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Text.";
const COUNT: &str = "Name:Test Cube\nManaCost:U\nTypes:Instant\n\
    A:SP$ RollDice | Defined$ You | Sides$ 3 | Amount$ 2 | ResultSVar$ Result | SubAbility$ Earn | SpellDescription$ Text.\n\
    SVar:Earn:DB$ GainLife | Defined$ You | LifeAmount$ Result\nOracle:Text.";
fn scenario(cards: &[&str], seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        seed,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 12);
    }
    sc.card(A, Zone::Battlefield, "Island");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn dice(events: &[Event], expected_sides: u16, expected_modifier: u32) -> Vec<u32> {
    let rolls = events
        .iter()
        .filter_map(|e| match e {
            Event::DiceRolled {
                player,
                sides,
                natural,
                modifier,
            } => {
                assert_eq!(
                    (*player, *sides, *modifier),
                    (A, expected_sides, i64::from(expected_modifier))
                );
                assert!(natural.iter().all(|n| (1..=u32::from(*sides)).contains(n)));
                Some(natural.clone())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(rolls.len(), 1);
    rolls[0].clone()
}

#[test]
fn cr_706_1_and_3_default_d6_public_rows_gaps_and_continuation() {
    let mut seen = [false; 6];
    for seed in 0..96 {
        let mut sc = scenario(&[TABLE], seed);
        sc.card(A, Zone::Hand, "Test Table");
        let st = sc.build();
        let mut view = EventView::new(&st, Seat::Spectator);
        let mut s = Script::new(st);
        s.cast("Test Table").pay().pass_all();
        let faces = dice(&view.redact(&s.events), 6, 0);
        assert_eq!(faces.len(), 1);
        let face = faces[0];
        seen[(face - 1) as usize] = true;
        assert_eq!(
            s.st.player(A).life,
            match face {
                1..=3 => 41,
                5 => 42,
                _ => 37,
            }
        );
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if seen.iter().all(|x| *x) {
            break;
        }
    }
    assert_eq!(seen, [true; 6]);
}

#[test]
fn cr_706_2_natural_and_modified_results_are_distinct() {
    let spell = "Name:Test Offset\nManaCost:U\nTypes:Instant\n\
        A:SP$ RollDice | Sides$ 1 | Modifier$ 2 | ResultSVar$ X | ResultSubAbilities$ 1-2:Small,3:Large | SpellDescription$ Text.\n\
        SVar:Small:DB$ LoseLife | Defined$ You | LifeAmount$ 4\n\
        SVar:Large:DB$ GainLife | Defined$ You | LifeAmount$ X\nOracle:Text.";
    let watcher = "Name:Test Reader\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ RolledDie | ValidPlayer$ Opponent | ValidSides$ 1 | Natural$ True | ValidResult$ Highest | TriggerZones$ Battlefield | Execute$ Match | TriggerDescription$ Text.\n\
        SVar:Match:DB$ GainLife | Defined$ TriggeredPlayer | LifeAmount$ N\n\
        SVar:N:TriggerCount$Result\n\
        T:Mode$ RolledDie | ValidPlayer$ Opponent | ValidResult$ 1 | TriggerZones$ Battlefield | Execute$ Miss | TriggerDescription$ Text.\n\
        SVar:Miss:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 5\nOracle:Text.";
    let mut sc = scenario(&[spell, watcher], 181);
    sc.card(A, Zone::Hand, "Test Offset");
    sc.card(B, Zone::Battlefield, "Test Reader");
    let mut s = Script::new(sc.build());
    s.cast("Test Offset").pay().pass_all();
    assert_eq!(dice(&s.events, 1, 2), [1]);
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr_603_2c_each_matching_die_and_the_whole_batch_trigger_separately() {
    let watcher = "Name:Test Comptroller\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ RolledDieOnce | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Best | TriggerDescription$ Text.\n\
        SVar:Best:DB$ GainLife | Defined$ You | LifeAmount$ N\n\
        SVar:N:TriggerCountMax$Result\n\
        T:Mode$ RolledDie | ValidPlayer$ You | ValidResult$ GE1 | TriggerZones$ Battlefield | Execute$ Each | TriggerDescription$ Text.\n\
        SVar:Each:DB$ GainLife | Defined$ You | LifeAmount$ 1\nOracle:Text.";
    let mut sc = scenario(&[COUNT, watcher], 182);
    sc.card(A, Zone::Hand, "Test Cube");
    sc.card(A, Zone::Battlefield, "Test Comptroller");
    let mut s = Script::new(sc.build());
    s.cast("Test Cube").pay().pass_all();
    let faces = dice(&s.events, 3, 0);
    assert_eq!(faces.len(), 2);
    let after = 40 + faces.iter().sum::<u32>() as i32;
    assert_eq!(s.st.player(A).life, after);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Order(vec![0, 1, 2]))
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(
        s.st.player(A).life,
        after + 2 + *faces.iter().max().unwrap() as i32
    );
}

#[test]
fn cr_706_4_difference_can_be_zero() {
    let diff = COUNT.replace("Amount$ 2", "Amount$ 2 | UseDifferenceBetweenRolls$ True");
    let mut seen = [false; 3];
    for seed in 0..48 {
        let mut sc = scenario(&[&diff], seed);
        sc.card(A, Zone::Hand, "Test Cube");
        let mut s = Script::new(sc.build());
        s.cast("Test Cube").pay().pass_all();
        let faces = dice(&s.events, 3, 0);
        let delta = faces[0].abs_diff(faces[1]);
        assert_eq!(s.st.player(A).life, 40 + delta as i32);
        seen[delta as usize] = true;
        if seen.iter().all(|x| *x) {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn cr_706_3b_result_survives_a_table_choice_and_then_expires() {
    let spell = "Name:Test Trace\nManaCost:U\nTypes:Instant\n\
        A:SP$ RollDice | Sides$ 20 | ResultSVar$ Result | ResultSubAbilities$ 1-20:Look | SubAbility$ Earn | SpellDescription$ Text.\n\
        SVar:Look:DB$ Scry | ScryNum$ 1\n\
        SVar:Earn:DB$ GainLife | LifeAmount$ Result\nOracle:Text.";
    let mut sc = scenario(&[spell], 183);
    sc.card(A, Zone::Hand, "Test Trace");
    let mut s = Script::new(sc.build());
    s.cast("Test Trace").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    let n = dice(&s.events, 20, 0)[0];
    assert_eq!(s.st.player(A).life, 40);
    let mut loaded: GameState =
        serde_json::from_slice(&serde_json::to_vec(&s.st).unwrap()).unwrap();
    let pos = s.events.len();
    s.respond(Response::Pick(Vec::new()));
    let out = step(&mut loaded, Response::Pick(Vec::new())).unwrap();
    assert_eq!(&s.events[pos..], out.truth);
    assert_eq!(loaded.state_hash(), s.st.state_hash());
    assert_eq!(s.st.player(A).life, 40 + n as i32);
    assert_eq!(dice(&s.events, 20, 0), [n]);
}

#[test]
fn cr_608_2h_increment_by_the_hand_size_when_the_die_is_rolled() {
    let spell = "Name:Test Count\nManaCost:U\nTypes:Instant\n\
        A:SP$ RollDice | Sides$ 1 | Modifier$ Y | ResultSubAbilities$ 1:Low,Else:High | SpellDescription$ Text.\n\
        SVar:Y:Count$ValidHand Card.YouOwn\n\
        SVar:Low:DB$ GainLife | LifeAmount$ 1\n\
        SVar:High:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    for n in 0..=2 {
        let mut sc = scenario(&[spell], 184);
        sc.card(A, Zone::Hand, "Test Count");
        for _ in 0..n {
            sc.card(A, Zone::Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Count").pay().pass_all();
        assert_eq!(dice(&s.events, 1, n), [1]);
        assert_eq!(s.st.player(A).life, if n == 0 { 41 } else { 42 });
    }
}

#[test]
fn unsupported_rolls_tables_and_replacements_do_not_compile() {
    for params in [
        "Sides$ 0",
        "Sides$ X",
        "Amount$ 0",
        "IgnoreLower$ 1",
        "UseHighestRoll$ True",
        "UseDifferenceBetweenRolls$ True",
        "ResultSubAbilities$ 1-3:Low,3-6:Low",
        "ResultSubAbilities$ 3-1:Low",
        "ResultSubAbilities$ 3-:Low",
        "ResultSubAbilities$ Else:Low,Else:Low",
        "ResultSubAbilities$ 1-3:Unknown",
        "ResultSubAbilities$ 1:Target",
        "Modifier$ -1",
        "Defined$ Player",
        "ValidTgts$ Opponent",
        "ResultSVar$ X | SubAbility$ Unbound",
        "ResultSVar$ 4",
        "RerollResults$ True",
        "ToVisitYourAttractions$ True",
    ] {
        let blockers = forge_test_blockers(&format!(
            "Name:Test Refusal\nManaCost:1\nTypes:Instant\n\
            A:SP$ RollDice | {params} | SpellDescription$ Text.\n\
            SVar:Low:DB$ GainLife | LifeAmount$ 1\n\
            SVar:Target:DB$ Draw | ValidTgts$ Player\n\
            SVar:Unbound:DB$ Draw | NumCards$ Result\nOracle:Text."
        ));
        assert!(!blockers.is_empty(), "{params}");
    }
    for params in [
        "RolledDieOnce | ValidResult$ 5",
        "RolledDie | Natural$ False",
        "RolledDie | ValidSides$ 0",
        "RolledDie | ValidResult$ Unknown",
    ] {
        let blockers = forge_test_blockers(&format!(
            "Name:Test Refusal\nManaCost:1\nTypes:Artifact\n\
            T:Mode$ {params} | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
            SVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text."
        ));
        assert!(!blockers.is_empty(), "{params}");
    }
}

// CR 601.2c, 608.2b, 706.4. Choose the target before seeing
// the result. A failed resolution does not use the random stream.
#[test]
fn a_target_of_the_continuation_is_a_target_of_the_spell() {
    let spell = "Name:Test Aim\nManaCost:U\nTypes:Instant\n\
        A:SP$ RollDice | ResultSVar$ X | SubAbility$ Hit | SpellDescription$ Text.\n\
        SVar:X:Number$0\n\
        SVar:Hit:DB$ LoseLife | ValidTgts$ Opponent | LifeAmount$ X\nOracle:Text.";
    let ward = "Name:Test Barrier\nManaCost:U\nTypes:Enchantment\nK:Flash\n\
        S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
    for blocked in [false, true] {
        let mut sc = scenario(&[spell, ward], 185);
        sc.card(A, Zone::Hand, "Test Aim");
        sc.card(B, Zone::Hand, "Test Barrier");
        sc.card(B, Zone::Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Aim").target_player(B).pay();
        assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
        if blocked {
            s.pass().cast("Test Barrier").pay().pass_all().pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
            assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
        } else {
            s.pass_all();
            let face = dice(&s.events, 6, 0)[0];
            assert_eq!(s.st.player(B).life, 40 - face as i32);
        }
    }
    assert!(!forge_test_blockers(&spell.replace("Number$0", "Number$5")).is_empty());
}
