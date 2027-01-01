//! D-1770. Generate and spend energy within one resolution.
use card_model::{CounterKind as K, Keyword, describe::rules_text_in};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Primitive, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bird Engine";
const ENGINE: &str = "Name:Test Bird Engine\nManaCost:3\nTypes:Artifact\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Boost | Description$ Text.\n\
SVar:Boost:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\n\
A:AB$ PutCounter | Cost$ T | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SubAbility$ Charge | SpellDescription$ Text.\n\
SVar:Charge:DB$ ChooseNumber | Max$ Count$YourCountersEnergy | ListTitle$ Payment | SubAbility$ Hatch\n\
SVar:Hatch:DB$ Token | ConditionCheckSVar$ X | UnlessCost$ Mandatory PayEnergy<X> | UnlessPayer$ You | UnlessSwitched$ True | TokenScript$ test_bird | TokenPower$ X | TokenToughness$ X\n\
SVar:X:Count$ChosenNumber\nOracle:Text.";
const BAN: &str = "Name:Test Fog\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const TWICE: &str = "Name:Test Brood\nManaCost:2\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl+powerGE5 | ReplaceWith$ Multiply | Description$ Text.\n\
SVar:Multiply:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BIRD: &str = "Name:Test Goldfinch\nManaCost:no cost\nTypes:Creature Bird\nColors:white\nPT:*/*\nK:Flying\nOracle:Flying";

fn activate(energy: u32, prohibited: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ENGINE, BAN, TWICE], &[("test_bird", BIRD)]),
        1770,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.st.players[B.index()].counters.insert(K::ENERGY, 10);
    if energy > 0 {
        sc.st.players[A.index()].counters.insert(K::ENERGY, energy);
    }
    if prohibited {
        sc.card(B, Battlefield, "Test Fog");
    }
    sc.card(A, Battlefield, "Test Brood");
    let id = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let catalog = &s.st.catalog;
    let text = rules_text_in(s.st.card_def(id), &|key| {
        catalog.find(key).map(|t| catalog.get(t))
    })
    .join(" ");
    assert!(
        text.contains("X/X") && text.contains("{E} paid this way"),
        "{text}"
    );
    s.activate(NAME).pass_all();
    s
}

fn sizes(s: &Script) -> Vec<(i32, i32)> {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token)
        .map(|&id| {
            let c = chars(&s.st, id);
            assert!(c.has(Keyword::Flying));
            (c.power.unwrap(), c.toughness.unwrap())
        })
        .collect()
}

#[test]
fn cr_107_14_pay_from_the_actual_balance_before_token_replacements() {
    let mut s = activate(2, false);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 6 });
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 6);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(7)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Number(5)).pay();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.player(A).counters_of(K::ENERGY), 1);
        assert_eq!(g.st.player(A).energy_removed_this_turn, 5);
        assert_eq!(g.st.player(B).counters_of(K::ENERGY), 10);
        assert_eq!(sizes(g), [(5, 5), (5, 5)]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn declining_payment_keeps_the_energy_without_creating_a_token() {
    let mut s = activate(0, false);
    s.respond(Response::Number(0));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 4);
    assert_eq!(s.st.player(A).energy_removed_this_turn, 0);
    assert!(sizes(&s).is_empty());
}

#[test]
fn a_prohibited_grant_does_not_stop_payment_from_existing_energy() {
    let empty = activate(0, true);
    assert_eq!(empty.kind(), ChoiceKind::Priority);
    assert!(sizes(&empty).is_empty());
    let mut s = activate(3, true);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.respond(Response::Number(3)).pay();
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 0);
    assert_eq!(sizes(&s), [(3, 3)]);
}

#[test]
fn require_one_consistent_positive_price_and_a_variable_template() {
    for invalid in [
        ENGINE.replace("TokenPower$ X", "TokenPower$ 1"),
        ENGINE.replace("Count$ChosenNumber", "Count$CardsInHand"),
        ENGINE.replace("ConditionCheckSVar$ X", "ConditionCheckSVar$ Y"),
        ENGINE.replace("PayEnergy<X>", "PayEnergy<1>"),
        ENGINE.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        ENGINE.replace("ListTitle$ Payment", "Min$ 1"),
        ENGINE.replace("test_bird", "test_crab"),
        ENGINE.replace("TokenToughness$ X", "TokenToughness$ X | TokenAmount$ 2"),
    ] {
        let tokens = [
            ("test_bird".to_owned(), BIRD.to_owned()),
            ("test_crab".to_owned(), BIRD.replace("*/*", "1/1")),
        ];
        let lib =
            card_db::forge::Library::build(&[("invalid".into(), invalid.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}
