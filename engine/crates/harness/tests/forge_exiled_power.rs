//! D-2001. CR 608.2h. Use creature cards after the graveyards move.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tide Swell";
const TIDE:&str="Name:Test Tide Swell
ManaCost:0
Types:Instant
A:SP$ Charm | Choices$ Flood,Foam | MinCharmNum$ 1 | CharmNum$ Count$Compare Leaders GE1.2.1
SVar:Flood:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Best | SubAbility$ Give
SVar:Best:DB$ ChooseCard | Choices$ Creature.greatestPowerControlledByRemembered | Defined$ Player.IsRemembered | Mandatory$ True | Reveal$ True | RememberChosen$ True
SVar:Give:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Clean
SVar:Foam:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card.OppCtrl | RememberChanged$ True | SubAbility$ Hatch
SVar:Hatch:DB$ Token | TokenAmount$ High | TokenScript$ test_gull | SubAbility$ Clean
SVar:Clean:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
SVar:High:Count$ValidExile Creature.IsRemembered$GreatestCardPower
SVar:Leaders:Count$Valid Card.IsCommander+YouCtrl
Oracle:Text.";
const TOKEN: (&str, &str) = (
    "test_gull",
    "Name:Test Swell Gull\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:",
);
const CRAB: &str = "Name:Test Swell Crab\nManaCost:2\nTypes:Creature Crab\nPT:2/4\nOracle:";
const RAY: &str = "Name:Test Swell Ray\nManaCost:2\nTypes:Creature Fish\nPT:4/2\nOracle:";
const PUP: &str = "Name:Test Swell Pup\nManaCost:1\nTypes:Creature Dog\nPT:-1/3\nOracle:";
const KING: &str =
    "Name:Test Swell Queen\nManaCost:7\nTypes:Legendary Creature Merfolk\nPT:8/8\nOracle:";
const DOUBLE: &str = "Name:Test Swell Nest\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TIDE, CRAB, RAY, PUP, KING, DOUBLE], &[TOKEN]),
        2001,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn count(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|id| s.name(**id) == "Test Swell Gull")
        .count()
}
#[test]
fn cr_101_4_sacrifice_simultaneously_then_read_power_in_exile() {
    let mut sc = setup();
    sc.commander(A, Battlefield, "Test Swell Queen");
    let b = sc.cards(B, Battlefield, &["Test Swell Crab"; 2]);
    let c = sc.cards(C, Battlefield, &["Test Swell Ray"; 2]);
    for id in &b {
        sc.counters(*id, CounterKind::PlusOne, 5);
    }
    sc.card(A, Graveyard, "Test Swell Queen");
    sc.card(C, Exile, "Test Swell Queen");
    sc.card(B, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("opponents' graveyards")
            && text.contains("greatest power among creature cards exiled this way"),
        "{text}"
    );
    s.cast(NAME).respond(Response::Pick(vec![0, 1])).pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
    s.pick("crab", |_, o| *o == OptionDesc::Card { card: b[0] });
    assert!(s.st.still_there(b[0]));
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Sacrifice));
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    g.pick("ray", |_, o| *o == OptionDesc::Card { card: c[1] });
    assert_eq!(count(&g), 4);
    assert!(g.find(A, Graveyard, "Test Swell Queen").is_some());
    assert!(g.find(B, Exile, "Test Swell Crab").is_some());
    assert!(g.find(B, Exile, "Island").is_some());
    assert!(g.find(C, Exile, "Test Swell Ray").is_some());
    assert!(g.st.still_there(b[1]) && g.st.still_there(c[0]));
}
#[test]
fn cr_107_1b_only_positive_creature_power_produces_tokens_and_multipliers_apply() {
    for (group, n) in [
        (vec![], 0),
        (vec!["Forest"], 0),
        (vec!["Test Swell Pup"], 0),
        (vec!["Test Swell Pup", "Test Swell Crab"], 4),
    ] {
        let mut sc = setup();
        sc.cards(C, Graveyard, &group);
        sc.card(A, Battlefield, "Test Swell Nest");
        let mut s = Script::new(sc.build());
        s.cast(NAME).mode(1).pass_all();
        assert_eq!(count(&s), n);
        assert!(s.st.zones.graveyards[C.index()].is_empty());
    }
}
#[test]
fn reject_different_zone_comparison_or_cleanup() {
    for bad in [
        TIDE.replace("Creature.IsRemembered", "Creature"),
        TIDE.replace("GreatestCardPower", "GreatestCardManaCost"),
        TIDE.replace("Card.OppCtrl", "Card.YouCtrl"),
        TIDE.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        TIDE.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Hatch",
        ),
        TIDE.replace("RememberChanged$ True", "RememberChanged$ False"),
    ] {
        let tokens = [(TOKEN.0.to_string(), TOKEN.1.to_string())];
        let lib = card_db::forge::Library::build(&[("tide".into(), bad.clone())], &tokens, None);
        assert!(lib.blocked.contains_key(NAME), "{bad}");
    }
}
