//! D-2575. One mandatory target for a die tally and its unconditional continuation.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers_in, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Crooked Dice
ManaCost:X
Types:Sorcery
A:SP$ RollDice | Amount$ X | Sides$ 6 | EvenOddResults$ True | SubAbility$ Mark | SpellDescription$ Text.
SVar:Mark:DB$ PutCounter | ValidTgts$ Creature | IsCurse$ True | CounterType$ M1M1 | CounterNum$ Marks | SubAbility$ Make
SVar:Make:DB$ Token | TokenAmount$ OddResults | TokenScript$ test_lucky_crab
SVar:X:Count$xPaid
SVar:Marks:SVar$EvenResults/Twice
Oracle:Text.";
const EXTRA: &str = "Name:Test Favorable Odds\nManaCost:1\nTypes:Artifact\n\
R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const BODY: &str = "Name:Test Pillar\nManaCost:1\nTypes:Creature Wall\nPT:1/20\nOracle:Text.";
const REMOVE: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CRAB: &str =
    "Name:Test Lucky Crab\nManaCost:no cost\nTypes:Creature Crab\nPT:1/2\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[("test_lucky_crab", CRAB)];
fn scene() -> Scenario {
    let mut s = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, EXTRA, BODY, REMOVE], TOKENS),
        2575,
    );
    for p in [A, B] {
        s.library(p, "Forest", 8);
    }
    s.turn(A, Step::PrecombatMain);
    s.cards(A, Hand, &["Test Crooked Dice", "Test Fall"]);
    s.cards(A, Battlefield, &["Forest"; 6]);
    s
}
fn tokens(g: &Script) -> usize {
    g.st.zones
        .battlefield
        .iter()
        .filter(|&&id| g.st.object(id).is_token)
        .count()
}
#[test]
fn announce_before_rolling_and_tally_only_the_retained_dice() {
    for (x, extra) in [(0, false), (6, false), (6, true)] {
        let mut s = scene();
        let target = s.card(B, Battlefield, "Test Pillar");
        if extra {
            s.card(A, Battlefield, "Test Favorable Odds");
        }
        let mut g = Script::new(s.build());
        let card = g.find(A, Hand, "Test Crooked Dice").unwrap();
        let text = rules_text(g.st.card_def(card)).join(" ");
        assert!(
            text.contains("target creature")
                && text.contains("odd results")
                && text.contains("even results"),
            "{text}"
        );
        g.cast("Test Crooked Dice").x(x).target_object(target).pay();
        assert!(
            !g.events
                .iter()
                .any(|event| matches!(event, Event::DiceRolled { .. }))
        );
        let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
        let mut seen = vec![];
        for game in [&mut g, &mut saved] {
            game.pass_all();
            while game.kind() == ChoiceKind::IgnoreLowest {
                game.respond(Response::Pick(vec![0]));
            }
            let faces = game
                .events
                .iter()
                .find_map(|e| {
                    if let Event::DiceRolled { natural, .. } = e {
                        Some(natural.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            assert_eq!(faces.len(), x as usize);
            let odd = faces.iter().filter(|&&n| n % 2 == 1).count();
            assert_eq!(
                game.count(|e| matches!(e, Event::DieIgnored { .. })),
                usize::from(extra)
            );
            assert_eq!(
                game.st.object(target).counters_of(CounterKind::MinusOne),
                2 * (x - odd as u32)
            );
            assert_eq!(tokens(game), odd);
            assert!(game.st.stack.is_empty());
            seen.push(faces);
        }
        assert_eq!(seen[0], seen[1]);
    }
}
#[test]
fn no_target_means_no_spell_and_a_lost_target_prevents_every_result() {
    let g = Script::new(scene().build());
    assert!(!g.can_cast("Test Crooked Dice"));
    let mut s = scene();
    let target = s.card(B, Battlefield, "Test Pillar");
    let mut g = Script::new(s.build());
    g.cast("Test Crooked Dice").x(4).target_object(target).pay();
    g.cast("Test Fall")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert!(g.find(A, Graveyard, "Test Crooked Dice").is_some());
    assert!(g.find(B, Graveyard, "Test Pillar").is_some());
    assert_eq!(tokens(&g), 0);
    assert_eq!(g.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
}
#[test]
fn reject_ambiguous_counts_and_additional_targets() {
    for (from, to) in [
        ("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMin$ 0"),
        ("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        ("Oracle:", "SVar:EvenResults:Number$1\nOracle:"),
        ("EvenResults/Twice", "MaxRolls/Twice"),
        ("EvenResults/Twice", "EvenResults/Unknown"),
        ("EvenOddResults$ True", "EvenOddResults$ False"),
    ] {
        assert!(
            !forge_test_blockers_in(&[&SPELL.replace(from, to)], TOKENS).is_empty(),
            "{to}"
        );
    }
}
