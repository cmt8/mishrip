//! D-1326. One shared limit for a player-controlled series of exiles.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RISK: &str = "Name:Test Treasure Hunt\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Shuffle | SubAbility$ Start | SpellDescription$ Text.\n\
SVar:Start:DB$ GenericChoice | Choices$ More,Spend | Defined$ You\n\
SVar:More:DB$ Repeat | RepeatSubAbility$ Take | RepeatOptional$ True | SubAbility$ Spend\n\
SVar:Take:DB$ Dig | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Exile | RememberChanged$ True\n\
SVar:Spend:DB$ Play | Defined$ Remembered | ValidSA$ Spell | Amount$ All | WithoutManaCost$ True | Optional$ True | ConditionCheckSVar$ Sum | ConditionSVarCompare$ LE4 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Sum:Remembered$CardManaCost\nOracle:Text.";
const SMALL: &str = "Name:Test Mite\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const BIG: &str = "Name:Test Cat\nManaCost:3\nTypes:Creature Cat\nPT:2/3\nOracle:";
const TWIN: &str = "Name:Test Day Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Night Bird\nManaCost:6\nTypes:Creature Bird\nPT:5/5\nOracle:";

fn scene(cards: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RISK, SMALL, BIG, TWIN], &[]),
        1326,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 3);
    sc.cards(A, Library, cards);
    let id = sc.card(A, Hand, "Test Treasure Hunt");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("4 or less") && text.contains("any number of spells"),
        "{text}"
    );
    s.cast("Test Treasure Hunt").pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
        1
    );
    s
}

fn another(s: &mut Script, take: bool) {
    let total =
        s.st.zones
            .exile
            .iter()
            .map(|&x| engine_core::layers::chars(&s.st, x).mana_value())
            .sum();
    assert_eq!(s.kind(), ChoiceKind::ExileAgain { total, limit: 4 });
    assert_eq!(s.who(), A);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("take or stop", |_, o| {
        matches!(o, OptionDesc::Accept) == take
    });
}
#[test]
fn decline_immediately_or_stop_and_cast_nothing() {
    for n in 0..=2 {
        let mut s = scene(&["Test Mite"; 3]);
        for _ in 0..n {
            another(&mut s, true);
        }
        another(&mut s, false);
        if n > 0 {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            s.respond(Response::Pick(Vec::new()));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.exile.len(), n);
        assert_eq!(s.st.zones.list(Library, A).len(), 3 - n);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn exact_limit_casts_two_spells_in_either_order_but_never_a_land() {
    for order in [["Test Cat", "Test Mite"], ["Test Mite", "Test Cat"]] {
        let mut s = scene(&["Forest", "Test Mite", "Test Cat"]);
        for _ in 0..3 {
            another(&mut s, true);
        }
        for (i, name) in order.into_iter().enumerate() {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            assert_eq!(s.options().len(), 2 - i);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pick(
                name,
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
            )
            .pay();
        }
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.zones.exile.len(), 1);
        assert!(s.find(A, Exile, "Forest").is_some());
        s.pass_all();
        assert!(s.find(A, Battlefield, order[1]).is_some());
        s.pass_all();
        assert!(s.find(A, Battlefield, order[0]).is_some());
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn total_is_checked_in_exile_before_choosing_a_different_spell_face() {
    let mut s = scene(&["Test Day Bird", "Test Cat"]);
    another(&mut s, true);
    another(&mut s, true);
    s.cast_face("Test Night Bird").pay();
    s.respond(Response::Pick(Vec::new()));
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Night Bird").is_some());
    assert!(s.find(A, Exile, "Test Cat").is_some());
}
#[test]
fn may_continue_after_exceeding_limit_but_cannot_cast_any_spell() {
    let mut s = scene(&["Test Cat"; 3]);
    for _ in 0..3 {
        another(&mut s, true);
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.st.stack.is_empty());
    let s = scene(&[]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_incompatible_branch_conditions_and_exile_instructions() {
    for (from, to) in [
        ("More,Spend", "More,More"),
        ("DigNum$ 1", "DigNum$ 2"),
        ("Remembered$CardManaCost", "Remembered$Amount"),
        ("LE4", "LT4"),
        ("ValidSA$ Spell", "ValidSA$ Sorcery"),
        ("Optional$ True", "Optional$ False"),
        ("Reveal$ True", "Reveal$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Amount$ All", "Amount$ 1"),
    ] {
        let changed = RISK.replace(from, to);
        assert!(!forge_test_blockers(&changed).is_empty(), "{from}");
    }
}
