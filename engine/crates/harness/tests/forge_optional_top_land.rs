//! D-1057. A single private look on attack. CR 401, 701.20e.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GLASS: &str = "Name:Test Trail Glass\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2\n\
T:Mode$ Attacks | ValidCard$ Card.AttachedBy | Execute$ Look | TriggerDescription$ Text.\n\
SVar:Look:DB$ Dig | DigNum$ 1 | ChangeNum$ All | ForceRevealToController$ True | Optional$ True | PromptToSkipOptionalAbility$ True | OptionalAbilityPrompt$ Put it onto the battlefield? | ChangeValid$ Land | DestinationZone$ Battlefield | Tapped$ True | LibraryPosition2$ 0\n\
Oracle:Whenever equipped creature attacks, look at the top card of your library. If that card is a land, you may put it onto the battlefield tapped.";
const RUNNER: &str =
    "Name:Test Cliff Runner\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
#[test]
fn the_attack_trigger_hides_a_miss_and_a_decline_and_preserves_the_top_card() {
    let mut views = vec![];
    let mut streams = vec![];
    for land in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[GLASS, RUNNER], &[]),
            1057,
        );
        sc.turn(A, Step::BeginningOfCombat);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let top = sc.card(
            A,
            Library,
            if land { "Island" } else { "Test Cliff Runner" },
        );
        let glass = sc.card(A, Battlefield, "Test Trail Glass");
        let attacker = sc.card(A, Battlefield, "Test Cliff Runner");
        sc.attach(glass, attacker);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let words = rules_text(s.st.card_def(glass)).join(" ").to_lowercase();
        assert!(
            words.contains("you may put")
                && words.contains("battlefield tapped")
                && !words.contains("reveal"),
            "{words}"
        );
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::LookedAt{player:A,cards} if cards==&[top]))
        );
        views.push(player_view(&s.st, B));
        if land {
            assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            saved.respond(Response::Pick(vec![0]));
            let id = saved.find(A, Battlefield, "Island").unwrap();
            assert!(saved.st.object(id).tapped);
            assert_eq!(saved.st.zones.list(Library, A).len(), 6);
        } else {
            assert!(s.options().is_empty());
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.zones.list(Library, A), start.zones.list(Library, A));
        assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}
#[test]
fn reject_public_looks_malformed_prompts_and_moving_the_rest() {
    for bad in [
        GLASS.replace("DigNum$ 1", "DigNum$ 2"),
        GLASS.replace("Optional$ True", "Optional$ False"),
        GLASS.replace(
            "PromptToSkipOptionalAbility$ True",
            "PromptToSkipOptionalAbility$ False",
        ),
        GLASS.replace("ForceRevealToController$ True", "Reveal$ True"),
        GLASS.replace("Position2$ 0", "Position2$ -1"),
        GLASS.replace("Tapped$ True", "Tapped$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_following_choice_to_put_it_on_the_bottom_only_happens_when_it_was_left() {
    let lens = format!(
        "Name:Test Library Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Dig | Cost$ T | {} | RememberChanged$ True | SubAbility$ Bottom\n\
        SVar:Bottom:DB$ Dig | DigNum$ 1 | NoReveal$ True | DestinationZone$ Library | Optional$ True | LibraryPosition$ -1 | LibraryPosition2$ 0 | ConditionPresent$ Card | ConditionDefined$ Remembered | ConditionCompare$ EQ0 | SubAbility$ Clear\n\
        SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Look at the top card of your library.",
        GLASS
            .split("DB$ Dig | ")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap()
    );
    for take in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&lens], &[]),
            1057,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let top = sc.card(A, Library, "Island");
        sc.card(A, Battlefield, "Test Library Lens");
        let mut s = Script::new(sc.build());
        s.activate("Test Library Lens")
            .pass_all()
            .respond(Response::Pick(if take { vec![0] } else { vec![] }));
        if take {
            assert!(s.find(A, Battlefield, "Island").is_some());
        } else {
            s.pick("bottom", |_, o| *o == OptionDesc::Card { card: top });
            assert_eq!(s.st.zones.list(Library, A)[0], top);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
