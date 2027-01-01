//! D-1667. CR 608.2h and 707.10. The model is the permanent as it was sacrificed.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sky Printer";
const PRINTER:&str="Name:Test Sky Printer\nManaCost:1 U\nTypes:Creature Bird\nPT:1/3
A:AB$ CopyPermanent | Cost$ T Sac<1/Bird.Other/another bird> | Defined$ Sacrificed | NumCopies$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Wind Hen\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nOracle:";
const FOX: &str = "Name:Test Wind Fox\nManaCost:1\nTypes:Creature Fox\nPT:5/3\nOracle:";
const REPL:&str="Name:Test Last Cliffs\nManaCost:1\nTypes:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Away | Description$ Text.
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const KILL: &str = "Name:Test Spear\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Birdcall\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_lark | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Lark\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";
const TWIN: &str = "Name:Test Feather Mirror\nManaCost:0\nTypes:Creature Illusion\nPT:1/2
K:ETBReplacement:Copy:Take:Optional
SVar:Take:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const GLASS:&str="Name:Test Ring Bell\nManaCost:1\nTypes:Artifact
T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Triple | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Triple:AB$ CopySpellAbility | Cost$ 2 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True
Oracle:Whenever you activate an ability, if it isn't a mana ability, you may pay {2}. If you do, copy that ability. You may choose new targets for the copy.";
fn game() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[PRINTER, BIRD, FOX, REPL, KILL, MAKE, TWIN, GLASS],
            &[("test_lark", TOKEN)],
        ),
        1667,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Wind Fox");
    sc.card(B, Battlefield, "Test Wind Hen");
    (sc, source)
}
fn give_up(s: &mut Script, model: ObjectId) {
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options(), &[OptionDesc::Card { card: model }]);
    s.respond(engine_core::Response::Pick(vec![0])).pay();
}
fn check(s: &Script, count: usize, name: &str, power: i32) {
    let tokens =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.st.object(*id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(tokens.len(), count);
    for id in tokens {
        let c = chars(&s.st, id);
        assert_eq!(c.controller, A);
        assert_eq!(c.name, name);
        assert_eq!(c.power, Some(power));
        assert!(!s.st.object(id).tapped);
        assert!(s.st.object(id).counters.is_empty());
    }
}
#[test]
fn redirects_and_source_departure_leave_the_paid_model_unchanged() {
    let (mut sc, source) = game();
    let bird = sc.card(A, Battlefield, "Test Wind Hen");
    sc.counters(bird, CounterKind::PlusOne, 5);
    sc.tapped(bird);
    sc.card(B, Battlefield, "Test Last Cliffs");
    sc.card(A, Hand, "Test Spear");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    for phrase in ["another Bird", "3 tokens", "sacrificed permanent"] {
        assert!(text.contains(phrase), "{text}");
    }
    give_up(&mut s, bird);
    assert!(s.find(A, Exile, "Test Wind Hen").is_some());
    s.cast("Test Spear").target_object(source).pay().pass_all();
    assert!(!s.st.still_there(source));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        check(g, 3, "Test Wind Hen", 2);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn a_token_that_ceases_to_exist_still_supplies_the_model() {
    let (mut sc, _) = game();
    sc.card(A, Hand, "Test Birdcall");
    let mut s = Script::new(sc.build());
    s.cast("Test Birdcall").pay().pass_all();
    let bird = s.find(A, Battlefield, "Test Lark").unwrap();
    give_up(&mut s, bird);
    assert!(!s.st.still_there(bird));
    s.pass_all();
    check(&s, 3, "Test Lark", 1);
}
#[test]
fn copy_of_the_activation_reuses_the_same_copied_permanent() {
    let (mut sc, _) = game();
    sc.card(A, Hand, "Test Feather Mirror");
    sc.cards(A, Battlefield, &["Test Ring Bell", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    let enemy = s.find(B, Battlefield, "Test Wind Hen").unwrap();
    s.cast("Test Feather Mirror")
        .pay()
        .pass_all()
        .pick("model", |_, o| *o == OptionDesc::Card { card: enemy });
    let mirror = s.find(A, Battlefield, "Test Feather Mirror").unwrap();
    give_up(&mut s, mirror);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    s.pass_all();
    check(&s, 3, "Test Wind Hen", 2);
    s.pass_all();
    check(&s, 6, "Test Wind Hen", 2);
}
#[test]
fn ambiguous_or_missing_payment_remains_blocked() {
    for (from, to) in [
        ("Sac<1/", "Sac<2/"),
        ("T Sac<1/Bird.Other/another bird>", "T"),
        ("T Sac<1/Bird.Other/another bird>", "Sac<1/CARDNAME>"),
        ("NumCopies$ 3", "NumCopies$ 0"),
        ("NumCopies$ 3", "NumCopies$ 1 | TokenTapped$ True"),
    ] {
        assert!(
            !forge_test_blockers(&PRINTER.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
