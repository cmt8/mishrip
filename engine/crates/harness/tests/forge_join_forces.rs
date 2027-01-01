//! D-1268. CR 608.2g. Invented scripts for ordered mana contributions.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, step, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Many Raindrops";
const DRAW: &str = "Draw | Defined$ Player | NumCards$ Pot";
const SEARCH: &str = "ChangeZone | DefinedPlayer$ Player | ChangeType$ Land.Basic | ChangeNum$ Pot | Origin$ Library | Destination$ Battlefield | Tapped$ True";
const ROCK: &str = "Name:Test Variable Well\nManaCost:3\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ G | Amount$ 2 | RestrictValid$ CostContainsX | SpellDescription$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test Moss Isle\nManaCost:no cost\nTypes:Land Island\nOracle:";
const DROP: &str =
    "Name:Test Drop\nManaCost:no cost\nTypes:Creature Elemental\nPT:1/1\nColors:blue\nOracle:";

fn shared(last: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:0\nTypes:Instant\n\
     A:SP$ RepeatEach | RepeatPlayers$ Player | StartingWith$ You | RepeatSubAbility$ Bid | SubAbility$ Finish | SpellDescription$ Text.\n\
     SVar:Bid:DB$ ChooseNumber | Defined$ Player.IsRemembered | ChooseAnyNumber$ True | SubAbility$ Pool\n\
     SVar:Pool:DB$ StoreSVar | SVar$ Pot | Type$ CountSVar | Expression$ Pot/Plus.Pledge | UnlessCost$ Pledge | UnlessPayer$ Player.IsRemembered | UnlessSwitched$ True\n\
     SVar:Pledge:Count$ChosenNumber\nSVar:Pot:Number$0\nSVar:Finish:DB$ {last}\nOracle:Text."
    )
}

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[card, ROCK, LAND], &[("test_drop", DROP)]),
        1268,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Library, "Test Moss Isle");
        sc.cards(p, Battlefield, &["Island", "Island", "Test Variable Well"]);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn spell(last: &str) -> Script {
    let mut sc = scene(&shared(last));
    sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pay().pass_all();
    s
}
fn pay(s: &mut Script, who: PlayerId, paid: u32, amount: u32) {
    assert_eq!(s.who(), who);
    assert_eq!(s.kind(), ChoiceKind::JoinForces { paid });
    // Asking for mana is not a cost containing an X symbol.
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.respond(Response::Number(amount))
        .pay()
        .keep_graveyard_order();
}

#[test]
fn cr_608_2g_each_payment_precedes_the_next_decision() {
    let mut s = spell(DRAW);
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    pay(&mut s, B, 0, 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::NumbersRevealed{choices,..} if choices==&[(B,2)])),
        1
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, C, 2, 0);
        assert!(g.st.zones.hands.iter().all(Vec::is_empty));
        pay(g, A, 2, 1);
        assert!(g.st.zones.hands.iter().all(|h| h.len() == 3));
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).tapped)
                .count(),
            3
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_701_23_each_searches_after_paying_and_shuffles_even_at_zero() {
    for n in [0, 2] {
        let mut s = spell(SEARCH);
        pay(&mut s, B, 0, 0);
        pay(&mut s, C, 0, n);
        pay(&mut s, A, n, 0);
        // CR 101.4. Searches follow APNAP order, independent of the
        // contribution order. Nonbasic lands are never candidates.
        for p in [A, B, C] {
            assert_eq!(s.who(), p);
            assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
            assert_eq!(
                s.decision().prim,
                Primitive::PickN {
                    min: 0,
                    max: n as usize
                }
            );
            assert_eq!(s.options().len(), 8);
            assert_eq!(s.st.zones.battlefield.len(), 9);
            s.respond(Response::Pick(match (p, n) {
                (A, 2) => vec![1, 2],
                (C, 2) => vec![0],
                _ => vec![],
            }));
        }
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 3);
        assert!(
            s.st.zones
                .battlefield
                .iter()
                .skip(9)
                .all(|&id| s.name(id) == "Forest" && s.st.object(id).tapped)
        );
        assert_eq!(s.st.zones.battlefield.len(), if n == 0 { 9 } else { 12 });
    }
}

#[test]
fn the_sum_can_also_count_milled_cards_and_tokens() {
    for last in [
        "Mill | Defined$ Player | NumCards$ Pot",
        "Token | TokenOwner$ Player | TokenScript$ test_drop | TokenAmount$ Pot",
    ] {
        let mut s = spell(last);
        pay(&mut s, B, 0, 0);
        pay(&mut s, C, 0, 1);
        pay(&mut s, A, 1, 1);
        if last.starts_with("Mill") {
            assert!(s.st.zones.libraries.iter().all(|l| l.len() == 7));
            assert_eq!(s.st.zones.graveyards.iter().map(Vec::len).sum::<usize>(), 7);
        } else {
            for p in [A, B, C] {
                assert_eq!(
                    s.st.zones
                        .battlefield
                        .iter()
                        .filter(|&&id| s.name(id) == "Test Drop" && s.st.object(id).owner == p)
                        .count(),
                    2
                );
            }
        }
    }
}

#[test]
fn do_not_discard_semantic_differences_in_contributions() {
    let text = shared(DRAW);
    assert!(forge_test_blockers(&text).is_empty());
    for (old, new) in [
        ("StartingWith$ You", "StartingWith$ Opponent"),
        ("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        ("ChooseAnyNumber$ True", "ChooseAnyNumber$ False"),
        ("UnlessPayer$ Player.IsRemembered", "UnlessPayer$ You"),
        ("UnlessSwitched$ True", "UnlessSwitched$ False"),
        ("Count$ChosenNumber", "Count$ChosenNumber/Twice"),
        ("Number$0", "Number$1"),
        ("Pot/Plus.Pledge", "Pot/Plus.1"),
        ("NumCards$ Pot", "NumCards$ Pledge"),
        ("NumCards$ Pot", "NumCards$ Pot | Optional$ True"),
        ("NumCards$ Pot", "NumCards$ Pot | SubAbility$ Missing"),
    ] {
        assert!(
            !forge_test_blockers(&text.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
#[test]
fn triggered_contributions_reset_and_the_boost_expires() {
    let trigger=shared("Pump | Defined$ Self | NumAtt$ +Pot | SubAbility$ Reset\nSVar:Reset:DB$ StoreSVar | SVar$ Pot | Type$ Number | Expression$ 0")
        .replace("Types:Instant\nA:SP$ RepeatEach","Types:Creature Bird\nPT:2/3\nT:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Team | TriggerDescription$ Text.\nSVar:Team:DB$ RepeatEach");
    assert!(!forge_test_blockers(&trigger.replace("Expression$ 0", "Expression$ 1")).is_empty());
    let mut sc = scene(&trigger);
    let bird = sc.card(B, Battlefield, NAME);
    sc.turn(A, Step::End);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    pay(&mut s, B, 0, 1);
    pay(&mut s, C, 1, 1);
    pay(&mut s, A, 2, 2);
    let ch = engine_core::layers::chars(&s.st, bird);
    assert_eq!((ch.power, ch.toughness), (Some(6), Some(3)));
    // No other creatures can attack. Decline to attack as needed.
    for _ in 0..24 {
        if s.st.turn.active != B {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_ne!(s.st.turn.active, B);
    assert_eq!(engine_core::layers::chars(&s.st, bird).power, Some(2));
}
