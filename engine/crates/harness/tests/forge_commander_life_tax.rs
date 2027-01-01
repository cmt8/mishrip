//! D-2107. See docs/rules-notes/d2107-commander-life-tax.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CAPTAIN: &str = "Test Ash Captain";
const SCRIPT: &str = "Name:Test Ash Captain\nManaCost:1\nTypes:Legendary Artifact Creature Golem\nPT:1/1\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self+wasCastFromCommand | Type$ Spell | Amount$ X | EffectZone$ Stack | Description$ Text.\n\
S:Mode$ RaiseCost | ValidCard$ Card.Self+wasCastFromCommand | Type$ Spell | Cost$ PayLife<X> | EffectZone$ Stack | Secondary$ True\n\
SVar:X:Count$CommanderCastFromCommandZone/Times.2\n\
Oracle:For previous casts of this spell from the command zone, replace the extra mana payment and pay 2 life that many times.";
const TRUCE: &str = "Name:Test Calm\nManaCost:2\nTypes:Artifact\n\
S:Mode$ CantPayLife | ValidPlayer$ Player | ValidCause$ Spell,Activated.!ManaAbility | ForCost$ True | Description$ Text.\nOracle:Text.";
const TOLL: &str = "Name:Test Toll\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Rebate\nManaCost:1\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Artifact | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Second\nManaCost:0\nTypes:Legendary Creature Elf\nPT:1/2\nOracle:";

fn start(zone: Zone, casts: u32, life: i32, lands: usize, extras: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCRIPT, TRUCE, TOLL, DISCOUNT, OTHER], &[]),
        2107,
    );
    let first = sc.commander(A, zone, CAPTAIN);
    let second = sc.commander(A, Command, "Test Second");
    sc.life(A, life);
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    for name in extras {
        sc.card(if *name == "Test Toll" { B } else { A }, Battlefield, name);
    }
    sc.turn(A, Step::PrecombatMain);
    let mut st = sc.build();
    let a = st.object(first).card_instance;
    let b = st.object(second).card_instance;
    st.players[0].commander_casts.insert(a, casts);
    st.players[0].commander_casts.insert(b, 6);
    Script::new(st)
}
#[test]
fn repeat_life_payments_survive_save_during_announcement() {
    let mut s = start(Command, 2, 10, 1, &[]);
    assert!(!s.can_cast("Test Second"));
    let card =
        s.st.object(s.find(A, Command, CAPTAIN).unwrap())
            .card_instance;
    s.cast(CAPTAIN);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(s.st.player(A).life, 10);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(g.st.player(A).life, 6);
        assert_eq!(g.st.player(A).commander_casts[&card], 3);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::LifeChanged {
                    player: A,
                    delta: -2,
                    ..
                }
            )),
            2
        );
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::SpellCast {
                    player: A,
                    tax: 0,
                    ..
                }
            )),
            1
        );
        assert_eq!(g.st.object(g.st.stack[0].id).spent_to_cast.total(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cant_pay_life_and_insufficient_life_are_hard_limits() {
    assert!(!start(Command, 2, 3, 10, &[]).can_cast(CAPTAIN));
    assert!(start(Command, 2, 4, 1, &[]).can_cast(CAPTAIN));
    assert!(!start(Command, 1, 10, 10, &["Test Calm"]).can_cast(CAPTAIN));
    for (zone, n) in [(Command, 0), (Hand, 2)] {
        let mut s = start(zone, n, 10, 1, &["Test Calm"]);
        s.cast(CAPTAIN).pay();
        assert_eq!(s.st.player(A).life, 10);
    }
}
#[test]
fn ordinary_taxes_and_reductions_still_affect_mana_only() {
    assert!(!start(Command, 1, 8, 1, &["Test Toll"]).can_cast(CAPTAIN));
    let mut s = start(Command, 1, 8, 1, &["Test Toll", "Test Rebate"]);
    s.cast(CAPTAIN).pay();
    assert_eq!(s.st.player(A).life, 6);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
    let mut s = start(Command, 1, 8, 0, &["Test Rebate", "Test Rebate"]);
    s.cast(CAPTAIN);
    assert_eq!(s.st.player(A).life, 6);
}
#[test]
fn both_halves_must_agree_with_the_repeated_payment() {
    for bad in [
        SCRIPT.replace("Times.2", "Times.3"),
        SCRIPT.replace("PayLife<X>", "PayLife<2>"),
        SCRIPT.replace("Secondary$ True", "Secondary$ True | Condition$ PlayerTurn"),
        SCRIPT.replace("pay 2 life that many times", "lose life"),
        SCRIPT
            .lines()
            .filter(|l| !l.contains("RaiseCost"))
            .collect::<Vec<_>>()
            .join("\n"),
        SCRIPT
            .lines()
            .filter(|l| !l.contains("ReduceCost"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
