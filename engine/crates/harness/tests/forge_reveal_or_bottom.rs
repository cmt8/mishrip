//! After a miss, the revealed card stays public until the controller decides whether to move it.

use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Spring Watch\nManaCost:2 G\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | ValidCard$ Card | TriggerZones$ Battlefield | Execute$ Show\n\
 SVar:Show:DB$ Dig | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Creature | DestinationZone$ Battlefield | LibraryPosition2$ 0 | RememberChanged$ True | SubAbility$ Miss\n\
 SVar:Miss:DB$ Dig | DigNum$ 1 | DestinationZone$ Library | Optional$ True | LibraryPosition$ -1 | LibraryPosition2$ 0 | ConditionCheckSVar$ Moved | ConditionSVarCompare$ EQ0 | SubAbility$ Clear\n\
 SVar:Moved:Remembered$Amount\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Reveal the top card. If it qualifies, release it. Otherwise, you may put it away.";
const BAN: &str = "Name:Test Spring Fence\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen\nOracle:Text.";
const GULL: &str = "Name:Test Spring Gull\nManaCost:3\nTypes:Creature Bird\nPT:1/1\nOracle:";
const SONG: &str = "Name:Test Spring Song\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const WATCHER: &str = "Test Spring Watch";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, BAN, GULL, SONG], &[]),
        1209,
    );
    sc.turn(B, Step::End);
    sc.card(A, Battlefield, WATCHER);
    sc.library(B, "Forest", 7);
    for p in [A, B] {
        sc.card(p, Hand, "Test Spring Song");
    }
    sc
}
#[test]
fn cr_701_20a_a_miss_stays_visible_until_the_controller_decides() {
    for put in [false, true] {
        let mut sc = scene(WATCH);
        sc.library(A, "Forest", 6);
        let top = sc.card(A, Library, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, WATCHER).unwrap())).join(" ");
        assert!(
            text.contains("If it's a creature card") && text.contains("Otherwise, you may put"),
            "{text}"
        );
        s.cast("Test Spring Song").pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.who(), A);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[top])),
            1
        );
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            assert_eq!(seat_view(&s.st, seat).revealed.len(), 1);
        }
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.respond(Response::Pick(if put { vec![0] } else { vec![] }));
            assert!(seat_view(&g.st, Seat::Spectator).revealed.is_empty());
            assert_eq!(g.st.zones.list(Library, A)[if put { 0 } else { 6 }], top);
            assert_eq!(
                g.count(|e| matches!(
                    e,
                    Event::LibraryArranged {
                        player: A,
                        bottom: 1,
                        ..
                    }
                )),
                usize::from(put)
            );
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.player(B).life, 42);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn cr_101_2_a_prohibition_does_not_turn_a_match_into_a_miss() {
    for blocked in [false, true] {
        let mut sc = scene(WATCH);
        sc.library(A, "Forest", 6);
        let top = sc.card(A, Library, "Test Spring Gull");
        if blocked {
            sc.card(B, Battlefield, "Test Spring Fence");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Spring Song").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::LibraryArranged { .. })), 0);
        assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
        assert_eq!(
            s.find(A, Battlefield, "Test Spring Gull").is_some(),
            !blocked
        );
        if blocked {
            assert_eq!(s.st.zones.list(Library, A).last(), Some(&top));
            assert_eq!(
                s.count(|e| matches!(e,Event::NoLongerRevealed{cards} if cards==&[top])),
                1
            );
        }
    }
}
#[test]
fn cr_609_3_empty_library_and_own_spell_do_not_reveal() {
    let mut s = Script::new(scene(WATCH).build());
    s.cast("Test Spring Song").pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    s.pass().cast("Test Spring Song");
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn land_matches_the_same_instruction_without_casting_or_using_a_land_play() {
    let mut sc = scene(&WATCH.replace("ChangeValid$ Creature", "ChangeValid$ Land"));
    sc.library(A, "Forest", 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Song").pass_all();
    assert_eq!(s.st.zones.list(Library, A).len(), 2);
    assert!(s.find(A, Battlefield, "Forest").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
}
#[test]
fn reject_another_reveal_count_unrelated_condition_and_mandatory_bottom() {
    for bad in [
        WATCH.replace("DigNum$ 1", "DigNum$ 2"),
        WATCH.replace("ChangeValid$ Creature", "ChangeValid$ Sorcery"),
        WATCH.replace("Optional$ True", "Optional$ False"),
        WATCH.replace("LibraryPosition$ -1", "LibraryPosition$ 0"),
        WATCH.replace("Remembered$Amount", "Count$Valid Creature"),
        WATCH.replace("ConditionSVarCompare$ EQ0", "ConditionSVarCompare$ GE0"),
        WATCH.replace("Otherwise, you may put", "Then put"),
        WATCH.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
