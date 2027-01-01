//! D-1062. Compare the same creature's final power and toughness on entry.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHELL: &str = "Name:Test Stone Shell\nManaCost:0\nTypes:Creature Turtle\nPT:3/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self,Creature.Other+powerLTtoughness+YouCtrl | Execute$ Look | TriggerDescription$ Text.\n\
SVar:Look:DB$ Dig | DigNum$ 1 | ChangeNum$ 1 | ChangeValid$ Land | Optional$ True | Tapped$ True | DestinationZone$ Battlefield | DestinationZone2$ Hand\n\
Oracle:Whenever Test Stone Shell or another creature you control with toughness greater than its power enters, look at the top card of your library. If it's a land, you may put it onto the battlefield tapped. Otherwise put it into your hand.";
const FOX: &str =
    "Name:Test Stone Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Flash\nOracle:Flash";
const BEAR: &str =
    "Name:Test Stone Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/2\nK:Flash\nOracle:Flash";
const AID: &str = "Name:Test Stone Coat\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddToughness$ 1 | Description$ Text.\nOracle:Creatures you control get +0/+1.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHELL, FOX, BEAR, AID], &[]),
        1062,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Mountain", 7);
    }
    sc
}
#[test]
fn self_is_unconditional_and_other_entrants_use_final_pt_and_controller() {
    for (name, seat, aid, yes) in [
        ("Test Stone Shell", A, false, true),
        ("Test Stone Fox", A, false, false),
        ("Test Stone Fox", A, true, true),
        ("Test Stone Bear", A, false, true),
        ("Test Stone Bear", B, false, false),
    ] {
        let mut sc = board();
        if name != "Test Stone Shell" {
            sc.card(A, Battlefield, "Test Stone Shell");
        }
        if aid {
            sc.card(A, Battlefield, "Test Stone Coat");
        }
        sc.card(seat, Hand, name);
        let land = sc.card(A, Library, "Island");
        let mut s = Script::new(sc.build());
        if seat == B {
            s.pass();
        }
        s.cast(name).pass_all();
        let shell = s.find(A, Battlefield, "Test Stone Shell").unwrap();
        let text = rules_text(s.st.card_def(shell)).join(" ");
        assert!(text.contains("If it's a land card, you may put it onto the battlefield tapped. Otherwise, put it into your hand"),"{text}");
        assert!(text.contains("toughness greater than its power"), "{text}");
        assert_eq!(s.st.stack.len(), usize::from(yes), "{name} {aid} {seat:?}");
        if yes {
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pick("put the land in play", |_, o| {
                *o == OptionDesc::Card { card: land }
            });
            assert!(
                s.st.object(s.find(A, Battlefield, "Island").unwrap())
                    .tapped
            );
        }
    }
}
#[test]
fn leaving_the_card_for_hand_keeps_its_type_private() {
    let mut views = vec![];
    let mut streams = vec![];
    for top in ["Island", "Test Stone Fox"] {
        let mut sc = board();
        sc.card(A, Hand, "Test Stone Shell");
        sc.card(A, Library, top);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Stone Shell").pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), usize::from(top == "Island"));
        views.push(player_view(&s.st, B));
        s.respond(Response::Pick(vec![]));
        assert!(s.find(A, Hand, top).is_some());
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}
#[test]
fn do_not_test_final_stats_inside_a_layer_or_in_the_library() {
    for bad in [
        AID.replace("Creature.YouCtrl", "Creature.YouCtrl+powerLTtoughness"),
        SHELL.replace(
            "ChangeValid$ Land",
            "ChangeValid$ Creature.powerLTtoughness",
        ),
        SHELL.replace("Creature.Other", "Permanent.Other"),
        SHELL.replace("powerLTtoughness", "powerLTcardToughness"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
