//! D-2020. One alternative price uses a commander's current mana value.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Inherited Light";
const LIGHT: &str = "Name:Test Inherited Light
ManaCost:3 G
Types:Sorcery
A:SP$ GainLife | Defined$ You | LifeAmount$ 1 | SpellDescription$ Text.
K:Flashback:5 G:ReduceCost$ X:Pay less with a commander.
SVar:X:Count$ValidBattlefield,Command Card.IsCommander+YouOwn$GreatestCardManaCost
Oracle:Text.";
const SMALL: &str = "Name:Test Dust Guide\nManaCost:2\nTypes:Legendary Creature Cat\nPT:1/1\nK:Partner\nOracle:Partner";
const LARGE: &str = "Name:Test Ridge Guide\nManaCost:4\nTypes:Legendary Creature Cat\nPT:2/2\nK:Partner\nOracle:Partner";
const HUGE: &str =
    "Name:Test Storm Guide\nManaCost:8\nTypes:Legendary Creature Cat\nPT:5/5\nOracle:";
const TAX: &str = "Name:Test Extra Work\nManaCost:2\nTypes:Enchantment\nS:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Forget\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn setup(script: &str, lands: usize) -> Scenario {
    assert!(
        forge_test_blockers(script).is_empty(),
        "{:?}",
        forge_test_blockers(script)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, SMALL, LARGE, HUGE, TAX, COUNTER], &[]),
        2020,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Graveyard, NAME);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
#[test]
fn maximum_uses_ownership_and_excludes_commanders_elsewhere() {
    for land_count in [1, 2] {
        let mut sc = setup(LIGHT, land_count);
        sc.commander(A, Command, "Test Dust Guide");
        let mine = sc.commander(A, Battlefield, "Test Ridge Guide");
        let theirs = sc.commander(B, Battlefield, "Test Storm Guide");
        sc.st.objects.get_mut(&mine).unwrap().controller = B;
        sc.st.objects.get_mut(&theirs).unwrap().controller = A;
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        for part in [
            "Flashback",
            "{5}{G}",
            "greatest mana value",
            "commander you own",
            "command zone",
        ] {
            assert!(words.contains(part), "{words}");
        }
        assert!(!s.can_cast(NAME));
        assert_eq!(s.can_cast_with(NAME), land_count == 2);
        if land_count == 2 {
            s.cast_with(NAME).pay();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pass_all();
                assert_eq!(g.st.player(A).life, 41);
                assert!(g.find(A, Exile, NAME).is_some());
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
        }
    }
    let mut sc = setup(LIGHT, 3);
    sc.commander(A, Hand, "Test Storm Guide");
    sc.commander(A, Command, "Test Dust Guide");
    assert!(!Script::new(sc.build()).can_cast_with(NAME));
}
#[test]
fn apply_increases_first_but_never_reduce_colored_mana() {
    for can_pay_green in [true, false] {
        let mut sc = setup(LIGHT, 0);
        sc.card(
            A,
            Battlefield,
            if can_pay_green { "Forest" } else { "Island" },
        );
        sc.card(B, Battlefield, "Test Extra Work");
        sc.commander(A, Command, "Test Storm Guide");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), can_pay_green);
        if can_pay_green {
            s.cast_with(NAME).pay().pass_all();
            assert!(s.find(A, Exile, NAME).is_some());
        }
    }
}
#[test]
fn countering_exiles_the_spell_without_resolving_it() {
    let mut sc = setup(LIGHT, 1);
    sc.commander(A, Command, "Test Storm Guide");
    sc.card(A, Hand, "Test Forget");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME)
        .pay()
        .cast("Test Forget")
        .target(NAME)
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn other_prices_do_not_inherit_the_reduction() {
    let both = LIGHT.replace("K:Flashback:", "K:Flashback:6 G\nK:Flashback:");
    let mut sc = setup(&both, 1);
    sc.commander(A, Command, "Test Storm Guide");
    let s = Script::new(sc.build());
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, engine_core::OptionDesc::CastWith { .. }))
            .count(),
        1
    );
}
#[test]
fn reject_different_counts_and_malformed_modifiers() {
    for bad in [
        LIGHT.replace("Battlefield,Command", "All"),
        LIGHT.replace("YouOwn", "YouCtrl"),
        LIGHT.replace("5 G", "X G"),
        LIGHT.replace("ReduceCost$ X", "ReduceCost$ Y"),
        LIGHT.replace("ReduceCost$ X", "ReduceCost$ X | Extra$ True"),
        LIGHT.replace(":Pay less", ":Another$ X:Pay less"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
