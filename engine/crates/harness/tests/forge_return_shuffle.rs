//! D-1310. Target an opponent, return one permanent, shuffle the remaining nonlands.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Keeper of Tides";
const WALKER:&str="Name:Test Keeper of Tides
ManaCost:4 U
Types:Planeswalker Jace
Loyalty:4
A:AB$ ChangeZone | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Opponent | Origin$ Battlefield | Destination$ Hand | Hidden$ True | Mandatory$ True | ChangeType$ Permanent.TargetedPlayerCtrl | Chooser$ Targeted | SubAbility$ Tuck | SpellDescription$ Text.
SVar:Tuck:DB$ ChangeZoneAll | ChangeType$ Permanent.nonLand+TargetedPlayerCtrl | Origin$ Battlefield | Destination$ Library | Shuffle$ True
Oracle:Text.";
const FOX: &str = "Name:Test Tide Fox\nManaCost:2\nTypes:Legendary Creature Fox\nPT:2/2\nOracle:";
const STONE: &str = "Name:Test Tide Stone\nManaCost:1\nTypes:Artifact\nOracle:";
const HIDE: &str =
    "Name:Test Tide Mist\nManaCost:1\nTypes:Creature Illusion\nPT:1/1\nK:Shroud\nOracle:Shroud";
const TAKE: &str = "Name:Test Tide Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WALKER, FOX, STONE, HIDE, TAKE], &[]),
        1310,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 4);
    sc
}
fn start(s: &mut Script) {
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(text.contains("nonland permanent"), "{text}");
    s.activate(NAME);
    assert!(!s.has(|_, o| *o == OptionDesc::Player { player: A }));
    s.target_player(B).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
}
fn choose(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.who(), B);
    s.pick(
        "return to hand",
        |st, o| matches!(o,OptionDesc::Card{card} if st.name(*card)==name),
    );
}
fn shuffles(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Shuffled{player} if *player==p))
}
#[test]
fn choose_even_shrouded_permanents_and_shuffle_only_remaining_nonlands() {
    for return_land in [true, false] {
        let mut sc = scene();
        sc.cards(
            B,
            Battlefield,
            &[
                "Island",
                "Test Tide Stone",
                "Test Tide Mist",
                "Test Tide Stone",
            ],
        );
        sc.card(A, Battlefield, "Test Tide Fox");
        let mut s = Script::new(sc.build());
        start(&mut s);
        assert_eq!(s.options().len(), 4);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            choose(
                g,
                if return_land {
                    "Island"
                } else {
                    "Test Tide Mist"
                },
            );
            assert!(g.find(A, Battlefield, "Test Tide Fox").is_some());
            assert!(
                g.find(B, if return_land { Hand } else { Battlefield }, "Island")
                    .is_some()
            );
            assert!(
                g.find(
                    B,
                    if return_land { Library } else { Hand },
                    "Test Tide Mist"
                )
                .is_some()
            );
            assert_eq!(shuffles(g, B), 1);
            assert_eq!(shuffles(g, A), 0);
            assert_eq!(
                g.st.zones.libraries[B.index()].len(),
                if return_land { 9 } else { 8 }
            );
        }
        assert_eq!(save_json(&s.st), save_json(&copy.st));
    }
}
#[test]
fn the_owner_of_a_stolen_card_gets_it_back_and_each_library_is_shuffled_once() {
    for chosen in ["Test Tide Fox", "Island"] {
        let mut sc = scene();
        let fox = sc.card(C, Battlefield, "Test Tide Fox");
        sc.cards(B, Battlefield, &["Island", "Test Tide Stone"]);
        sc.card(B, Hand, "Test Tide Loan");
        let mut s = Script::new(sc.build());
        s.pass()
            .cast("Test Tide Loan")
            .target_object(fox)
            .pay()
            .pass_all();
        start(&mut s);
        choose(&mut s, chosen);
        let returned = chosen == "Test Tide Fox";
        assert!(
            s.find(C, if returned { Hand } else { Library }, "Test Tide Fox")
                .is_some()
        );
        assert_eq!(shuffles(&s, C), usize::from(!returned));
        assert_eq!(shuffles(&s, B), 1);
    }
}
#[test]
fn commander_replacement_does_not_cancel_the_shuffle() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Island");
    sc.commander(B, Battlefield, "Test Tide Fox");
    let mut s = Script::new(sc.build());
    start(&mut s);
    choose(&mut s, "Island");
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Command, "Test Tide Fox").is_some());
    assert_eq!(shuffles(&s, B), 1);
}
#[test]
fn no_permanents_means_no_choice() {
    let mut s = Script::new(scene().build());
    start(&mut s);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn different_choosers_destinations_or_filters_are_rejected() {
    for (a, b) in [
        ("Chooser$ Targeted", "Chooser$ You"),
        ("Shuffle$ True", "Shuffle$ False"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("Permanent.nonLand", "Creature.nonLand"),
        ("ValidTgts$ Opponent", "ValidTgts$ Player"),
        ("Destination$ Library", "Destination$ Graveyard"),
        ("Shuffle$ True", "Shuffle$ True | Optional$ True"),
    ] {
        assert!(
            !forge_test_blockers(&WALKER.replace(a, b)).is_empty(),
            "{a}"
        );
    }
}
