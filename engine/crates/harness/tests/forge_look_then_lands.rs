//! D-1875. Choose twice from one private look without replacing the first card.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Valley Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const ELK: &str = "Name:Test Valley Elk\nManaCost:3\nTypes:Creature Elk\nPT:3/4\nOracle:";
const WATCH:&str="Name:Test Valley Path
ManaCost:1
Types:Enchantment
T:Mode$ AttackersDeclared | ValidAttackers$ Fox.YouCtrl | Execute$ First | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:First:DB$ Dig | DigNum$ Count | ChangeNum$ 1 | Optional$ True | ChangeValid$ Card | DestinationZone$ Hand | DestinationZone2$ Library | LibraryPosition2$ 0 | SkipReorder$ True | RememberChanged$ True | SubAbility$ Second
SVar:Second:DB$ Dig | DigNum$ Remaining | ChangeNum$ Any | ChangeValid$ Land | Tapped$ True | DestinationZone$ Battlefield | DestinationZone2$ Graveyard | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
SVar:Count:TriggerObjectsAttackers$Amount
SVar:Remaining:SVar$Count/Minus.Taken
SVar:Taken:Remembered$Amount
Oracle:Text.";
fn scene(top: &[&str], attackers: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, ELK, WATCH], &[]),
        1875,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, "Test Valley Path");
    sc.cards(A, Library, top);
    let ids = (0..=attackers)
        .map(|i| {
            sc.card(
                A,
                Battlefield,
                if i == 0 {
                    "Test Valley Elk"
                } else {
                    "Test Valley Fox"
                },
            )
        })
        .collect::<Vec<_>>();
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("that many cards")
            && words.contains("any number of land cards")
            && words.contains("tapped")
            && words.contains("your graveyard"),
        "{words}"
    );
    s.pass_all().pass_all();
    for (i, &attacker) in ids.iter().enumerate() {
        let defender = if i % 2 == 1 { B } else { C };
        s.pick("attacker", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), usize::from(attackers > 0));
    if attackers > 0 {
        s.pass_all();
    }
    s
}
fn private(s: &Script, n: usize, choices: usize) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
    assert_eq!(s.options().len(), choices);
    assert_eq!(player_view(&s.st, A).revealed.len(), n);
    for p in [B, C] {
        let view = player_view(&s.st, p);
        assert!(view.decision.is_none() && view.revealed.is_empty());
    }
}
#[test]
fn cr_608_2c_one_look_then_the_same_pile_minus_the_card_taken() {
    for take_land in [false, true] {
        let mut s = scene(&["Plains", "Island", "Test Valley Fox", "Forest"], 3);
        private(&s, 3, 3);
        s.respond(Response::Pick(if take_land { vec![0] } else { vec![] }));
        private(
            &s,
            if take_land { 2 } else { 3 },
            if take_land { 1 } else { 2 },
        );
        assert_eq!(s.count(|e| matches!(e, Event::LookedAtLibrary { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.find(A, Hand, "Forest").is_some(), take_land);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(if take_land { vec![0] } else { vec![0, 1] }));
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.zones.libraries[0].len(), 1);
            assert!(g.find(A, Library, "Plains").is_some());
            assert!(g.find(A, Graveyard, "Test Valley Fox").is_some());
            assert_eq!(g.find(A, Battlefield, "Forest").is_some(), !take_land);
            let island = g.find(A, Battlefield, "Island").unwrap();
            assert!(g.st.object(island).tapped);
            assert!(player_view(&g.st, A).revealed.is_empty());
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_hand_can_take_a_nonland_and_the_land_selection_can_be_empty() {
    let mut s = scene(&["Forest", "Test Valley Fox"], 2);
    s.respond(Response::Pick(vec![0]));
    private(&s, 1, 1);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Hand, "Test Valley Fox").is_some());
    assert!(s.find(A, Graveyard, "Forest").is_some());
}
#[test]
fn short_library_zero_land_matches_and_nonqualifying_attacks() {
    let mut s = scene(&["Test Valley Fox"], 3);
    private(&s, 1, 1);
    s.respond(Response::Pick(vec![]));
    private(&s, 1, 0);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Graveyard, "Test Valley Fox").is_some());
    let mut s = scene(&["Forest"], 3);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Forest").is_some());
    let s = scene(&["Forest"], 0);
    assert_eq!(s.count(|e| matches!(e, Event::LookedAtLibrary { .. })), 0);
}
#[test]
fn reject_count_drift_hidden_reveals_and_changed_destinations() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("Minus.", "Plus."),
        WATCH.replace("Remembered$Amount", "Count$Valid Creature"),
        WATCH.replace(
            "DestinationZone$ Hand",
            "DestinationZone$ Hand | Reveal$ True",
        ),
        WATCH.replace("Tapped$ True", "Tapped$ False"),
        WATCH.replace("ChangeNum$ Any", "ChangeNum$ 1"),
        WATCH.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
