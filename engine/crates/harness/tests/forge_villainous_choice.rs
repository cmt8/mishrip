//! D-1308. Finish every action for one opponent before the next chooses.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Forked Bargain";
const FORK:&str="Name:Test Forked Bargain
ManaCost:0
Types:Sorcery
A:SP$ VillainousChoice | Defined$ Opponent | Choices$ Reveal,Pay | SpellDescription$ Text.
SVar:Reveal:DB$ DigUntil | Defined$ Remembered | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | Controller$ You | Defined$ Remembered | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | Amount$ All | SubAbility$ Clear
SVar:Pay:DB$ Dig | RememberChanged$ True | DestinationZone$ Exile | Defined$ Remembered | DigNum$ 4 | ChangeNum$ All | SubAbility$ Hit
SVar:Hit:DB$ DealDamage | Defined$ Remembered | NumDmg$ Total | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Total:Remembered$CardManaCost
Oracle:Text.";
const GAIN: &str = "Name:Test Fair Wind\nManaCost:3 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 7\nOracle:Text.";
const BIRD: &str = "Name:Test Cliff Bird\nManaCost:5 U\nTypes:Creature Bird\nPT:3/4\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FORK, GAIN, BIRD], &[]),
        1308,
    );
    sc.turn(B, Step::PrecombatMain);
    sc.card(B, Hand, NAME);
    sc.library(B, "Forest", 6);
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let id = s.find(B, Hand, NAME).unwrap();
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("villainous choice")
    );
    s.cast(NAME).pass_all();
    s
}
fn choose(s: &mut Script, p: PlayerId, i: u8) {
    assert_eq!(s.who(), p);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.options().len(), 2);
    s.pick(
        "villainous",
        |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==i),
    );
}
#[test]
fn next_player_sees_the_new_spell_but_it_has_not_resolved() {
    let mut sc = scene();
    sc.cards(C, Library, &["Test Cliff Bird", "Test Fair Wind", "Forest"]);
    sc.cards(A, Library, &["Test Cliff Bird", "Forest", "Test Fair Wind"]);
    sc.card(A, Exile, "Test Fair Wind");
    let mut s = start(sc);
    choose(&mut s, C, 0);
    assert_eq!(s.who(), B);
    assert!(player_view(&s.st, A).decision.is_none());
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert!(s.find(C, Exile, "Forest").is_some());
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.pick(
            "free spell",
            |st, o| matches!(o,OptionDesc::Card{card} if st.name(*card)=="Test Fair Wind"),
        );
        assert!(g.find(C, Stack, "Test Fair Wind").is_some());
        assert_eq!(g.st.player(B).life, 40);
        choose(g, A, 1);
        assert_eq!(g.st.player(A).life, 30);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].controller, B);
        assert!(g.find(C, Library, "Test Cliff Bird").is_some());
        g.pass_all();
        assert_eq!(g.st.player(B).life, 47);
    }
    assert_eq!(save_json(&s.st), save_json(&again.st));
    assert_eq!(s.count(|e| matches!(e, Event::InstructionChosen { .. })), 2);
}
#[test]
fn damage_finishes_before_next_choice_and_casting_is_optional() {
    let mut sc = scene();
    sc.cards(
        C,
        Library,
        &[
            "Test Fair Wind",
            "Forest",
            "Test Cliff Bird",
            "Island",
            "Forest",
        ],
    );
    sc.card(A, Library, "Test Fair Wind");
    let mut s = start(sc);
    choose(&mut s, C, 1);
    assert_eq!(s.st.player(C).life, 34);
    assert!(s.find(C, Library, "Test Fair Wind").is_some());
    choose(&mut s, A, 0);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, "Test Fair Wind").is_some());
}
#[test]
fn impossible_actions_still_offer_both_choices() {
    let mut sc = scene();
    sc.library(C, "Forest", 2);
    let mut s = start(sc);
    choose(&mut s, C, 0);
    assert!(s.st.zones.libraries[C.index()].is_empty());
    choose(&mut s, A, 1);
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_leaking_or_different_effects() {
    for (a, b) in [
        ("Optional$ True", "Optional$ False"),
        ("ChangeNum$ All", "ChangeNum$ 1"),
        ("Remembered$CardManaCost", "Remembered$Amount"),
        ("DigNum$ 4", "DigNum$ 0"),
        ("Defined$ Opponent", "Defined$ Player"),
        ("Card.nonLand", "Creature"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("DB$ DealDamage", "DB$ LoseLife"),
        ("DestinationZone$ Exile", "DestinationZone$ Graveyard"),
        ("SubAbility$ Hit", "SubAbility$ Hit | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&FORK.replace(a, b)).is_empty(), "{a}");
    }
}
