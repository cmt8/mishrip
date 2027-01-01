//! D-1182. Variable rolls bind counts of retained dice to their continuation.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Name:Test Festival Bell\nManaCost:X\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Roll | TriggerDescription$ Text.\n\
SVar:Roll:DB$ RollDice | Amount$ X | Sides$ 6 | EvenOddResults$ True | SubAbility$ Make\n\
SVar:Make:DB$ Token | TokenAmount$ OddResults | TokenScript$ test_brass_fox | SubAbility$ Mark\n\
SVar:Mark:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ EvenResults\nSVar:X:Count$xPaid\nOracle:Text.";
const ALTAR: &str = "Name:Test Festival Dice\nManaCost:1\nTypes:Artifact Bobblehead\n\
A:AB$ RollDice | Cost$ T | Amount$ X | Sides$ 6 | MaxRollsResults$ True | EvenOddResults$ True | SubAbility$ Make | SpellDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_brass_fox | TokenTapped$ True | TokenAmount$ Y | SubAbility$ Finish\n\
SVar:Finish:DB$ WinsGame | Defined$ You | ConditionCheckSVar$ MaxRolls | ConditionSVarCompare$ EQ2\n\
SVar:Y:SVar$EvenResults\nSVar:X:Count$Valid Card.Bobblehead+YouCtrl\nOracle:Text.";
const GUIDE: &str = "Name:Test Festival Wind\nManaCost:1\nTypes:Artifact\n\
R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const FOX: &str =
    "Name:Test Brass Fox\nManaCost:no cost\nTypes:Artifact Creature Fox\nPT:1/1\nOracle:Text.";
const DESTROY: &str = "Name:Test Festival End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(altar: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, altar, GUIDE, DESTROY], &[("test_brass_fox", FOX)]),
        1182,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn rolled(s: &Script) -> Vec<u32> {
    s.events
        .iter()
        .find_map(|event| {
            if let Event::DiceRolled { natural, .. } = event {
                Some(natural.clone())
            } else {
                None
            }
        })
        .unwrap_or_default()
}
#[test]
fn an_entry_trigger_counts_each_retained_face_and_zero_dice_do_not_roll() {
    for x in [0, 6] {
        let mut sc = scene(ALTAR);
        sc.card(A, Hand, "Test Festival Bell");
        sc.card(A, Battlefield, "Test Festival Wind");
        sc.cards(A, Battlefield, &["Forest"; 6]);
        let mut s = Script::new(sc.build());
        s.cast("Test Festival Bell").x(x).pay().pass_all();
        let source = s.find(A, Battlefield, "Test Festival Bell").unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("roll X 6-sided dice")
                && text.contains("odd results")
                && text.contains("even results"),
            "{text}"
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut saved] {
            t.pass_all();
            while t.kind() == ChoiceKind::IgnoreLowest {
                t.respond(Response::Pick(vec![0]));
            }
            let faces = rolled(t);
            assert_eq!(faces.len(), x as usize);
            let odd = faces.iter().filter(|&&n| n % 2 == 1).count();
            assert_eq!(
                t.count(|e| matches!(e, Event::DieIgnored { .. })),
                usize::from(x > 0)
            );
            assert_eq!(
                t.count(|e| matches!(e, Event::DiceRolled { .. })),
                usize::from(x > 0)
            );
            assert_eq!(
                t.st.object(source).counters_of(CounterKind::PlusOne),
                x - odd as u32
            );
            assert_eq!(
                t.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| t.st.object(id).is_token)
                    .count(),
                odd
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn count_at_resolution_and_check_maximum_exactly() {
    for count in 1..=3 {
        let mut sc = scene(&ALTAR.replace("Sides$ 6", "Sides$ 1"));
        for _ in 0..count {
            sc.card(A, Battlefield, "Test Festival Dice");
        }
        let lost = sc.card(A, Battlefield, "Test Festival Dice");
        sc.card(B, Battlefield, "Test Festival Dice");
        sc.card(A, Hand, "Test Festival End");
        let mut s = Script::new(sc.build());
        s.activate("Test Festival Dice")
            .cast("Test Festival End")
            .target_object(lost)
            .pass_all()
            .pass_all();
        assert_eq!(rolled(&s), vec![1; count]);
        assert_eq!(
            s.st.result.as_ref().and_then(|r| r.winner),
            if count == 2 { Some(A) } else { None }
        );
        assert!(s.find(A, Battlefield, "Test Brass Fox").is_none());
    }
}
#[test]
fn the_even_alias_produces_tapped_tokens() {
    let mut sc = scene(&ALTAR.replace("EQ2", "EQ20"));
    sc.cards(A, Battlefield, &["Test Festival Dice"; 10]);
    let mut s = Script::new(sc.build());
    s.activate("Test Festival Dice").pass_all();
    let faces = rolled(&s);
    assert_eq!(faces.len(), 10);
    let evens = faces.iter().filter(|&&n| n % 2 == 0).count();
    assert!(evens > 0);
    let tokens =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(tokens.len(), evens);
    assert!(tokens.iter().all(|&&id| s.st.object(id).tapped));
    assert!(s.st.result.is_none());
}
#[test]
fn the_highest_face_rolled_is_not_necessarily_the_maximum_face() {
    let mut sc = scene(
        &ALTAR
            .replace("EQ2", "EQ1")
            .replace("Sides$ 6", "Sides$ 65535"),
    );
    sc.card(A, Battlefield, "Test Festival Dice");
    let mut s = Script::new(sc.build());
    s.activate("Test Festival Dice").pass_all();
    assert!(rolled(&s)[0] < 65535);
    assert!(s.st.result.is_none());
}
#[test]
fn reject_unbound_results_modifiers_and_ambiguous_counts() {
    for bad in [
        ALTAR.replace("MaxRollsResults$ True | ", ""),
        ALTAR.replace("EvenOddResults$ True", "EvenOddResults$ False"),
        HOST.replace("EvenOddResults$ True", "EvenOddResults$ True | Modifier$ 1"),
        HOST.replace("Oracle:", "SVar:OddResults:Number$1\nOracle:"),
        HOST.replace("EvenResults", "MaxRolls"),
        HOST.replace("Count$xPaid", "Number$4294967295"),
        HOST.replace("Card.Self", "Creature.Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
