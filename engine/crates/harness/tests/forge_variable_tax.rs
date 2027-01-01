//! D-537. See docs/rules-notes/d537-variable-tax.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Sample\nManaCost:0\nTypes:Artifact\nOracle:";
const FLYER: &str =
    "Name:Test Pond Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\nOracle:Flash";
const COUNT: &str = "Name:Test Chirp\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ Y | SpellDescription$ Text.\n\
SVar:Y:Count$Valid Bird.YouCtrl/Plus.2\nOracle:Text.";
const CHECK: &str = "Name:Test Cheep\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ Y | SpellDescription$ Text.\n\
SVar:Y:Count$Compare Z GE1.4.2\nSVar:Z:Count$Valid Bird.YouCtrl\nOracle:Text.";
fn counter(cost: &str, lands: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, FLYER, COUNT, CHECK], &[]),
        537,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Sample");
    sc.card(B, Hand, cost);
    sc.card(B, Hand, "Test Pond Bird");
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Sample");
    let spell = s.st.stack[0].id;
    s.pass().cast(cost).target_object(spell).pay();
    s
}
#[test]
fn cr_608_2h_use_the_amount_when_the_instruction_is_reached() {
    for (cost, price) in [("Test Chirp", 3), ("Test Cheep", 4)] {
        let mut s = counter(cost, price - 1);
        s.cast("Test Pond Bird").pass_all().pass_all();
        assert!(s.find(A, Graveyard, "Test Sample").is_some());
        let mut s = counter(cost, price);
        s.cast("Test Pond Bird").pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        assert_eq!(s.who(), A);
        assert!(player_view(&s.st, B).decision.is_none());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("pay", |_, o| !matches!(o, OptionDesc::Decline))
                .pay()
                .pass_all();
            assert!(g.find(A, Battlefield, "Test Sample").is_some());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_118_12_declining_the_payment_counters_the_target() {
    let mut s = counter("Test Cheep", 2);
    s.pass_all()
        .pick("decline", |_, o| matches!(o, OptionDesc::Decline));
    assert!(s.find(A, Graveyard, "Test Sample").is_some());
}
#[test]
fn reject_unknown_or_missing_variables() {
    for text in [
        COUNT.replace("SVar:Y:", "SVar:Z:"),
        COUNT.replace("Count$Valid Bird.YouCtrl/Plus.2", "Unknown$Who"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
// D-1735. A comparison between fixed prices has no mana X symbol.
const HEIGHT: &str = "Name:Test Wind Tax\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ Z | SpellDescription$ Text.\n\
SVar:Z:Count$Compare Altitude GE1.3.1\nSVar:Altitude:Count$Valid Creature.YouCtrl+withFlying\nOracle:Text.";
const BANK: &str = "Name:Test Sliding Scale\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ C | Amount$ Total | RestrictValid$ CostContainsX | SpellDescription$ Text.\n\
SVar:Total:Count$CardCounters.CHARGE\nOracle:Text.";

#[test]
fn mana_for_x_cannot_cover_either_fixed_price() {
    use card_model::{CounterKind, describe::rules_text};
    let wings = FLYER.replace("K:Flash", "K:Flying");
    for (tax, name, prices) in [
        (HEIGHT, "Test Wind Tax", [1, 3]),
        (CHECK, "Test Cheep", [2, 4]),
    ] {
        for (flies, price) in prices.into_iter().enumerate() {
            for enough in [false, true] {
                let mut sc = Scenario::new(
                    GameConfig::constructed_1v1(),
                    forge_test_catalog(&[SPELL, tax, &wings, BANK], &[]),
                    1735,
                );
                for p in [A, B] {
                    sc.library(p, "Forest", 10);
                }
                sc.turn(A, Step::PrecombatMain);
                sc.card(A, Hand, "Test Sample");
                let tax_id = sc.card(B, Hand, name);
                let bank = sc.card(A, Battlefield, "Test Sliding Scale");
                sc.counters(bank, CounterKind::CHARGE, 4);
                sc.card(A, Battlefield, "Test Pond Bird"); // the *other* controller
                if flies == 1 {
                    sc.card(B, Battlefield, "Test Pond Bird");
                }
                for _ in 0..(if enough { price } else { price - 1 }) {
                    sc.card(A, Battlefield, "Forest");
                }
                let mut s = Script::new(sc.build());
                let words = rules_text(s.st.card_def(tax_id)).join(" ");
                assert!(!words.contains("{X}"), "{words}");
                assert!(
                    words.contains(&format!("pays {{{}}} instead", prices[1])),
                    "{words}"
                );
                s.cast("Test Sample");
                let id = s.st.stack[0].id;
                s.pass().cast(name).target_object(id).pay().pass_all();
                if enough {
                    assert_eq!(s.who(), A);
                    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
                    s.pick("pay", |_, o| !matches!(o, OptionDesc::Decline))
                        .pay()
                        .pass_all();
                    assert!(s.find(A, Battlefield, "Test Sample").is_some());
                } else {
                    assert!(s.find(A, Graveyard, "Test Sample").is_some());
                }
            }
        }
    }
}

#[test]
fn incomplete_price_branches_and_other_payers_remain_blocked() {
    for bad in [
        HEIGHT.replace("GE1.3.1", "GE1.3.0"),
        HEIGHT.replace("GE1.3.1", "GE1.3"),
        HEIGHT.replace("YouCtrl", "OppCtrl"),
        HEIGHT.replace("UnlessCost$ Z", "UnlessCost$ Z | UnlessPayer$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
