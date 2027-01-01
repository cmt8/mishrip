//! D-1855. Reveal after the scry. The draw remains replaceable.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, client::Seat, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCAN: &str = "Name:Test Cloud Path\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Scry | ScryNum$ 2 | SubAbility$ Offer | SpellDescription$ Text.\n\
SVar:Offer:DB$ PeekAndReveal | RevealOptional$ True | NoPeek$ True | RememberRevealed$ True | SubAbility$ Prize\n\
SVar:Prize:DB$ Draw | ConditionDefined$ Remembered | ConditionPresent$ Card.Creature | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Scry 2. You may reveal the top card of your library. If it is a creature card, draw a card.";
const BIRD: &str = "Name:Test Snow Gull\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
const TAKE: &str = "Name:Test Cloud Net\nManaCost:2\nTypes:Artifact\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
SVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";

fn scene(scan: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[scan, BIRD, TAKE], &[]),
        1855,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Cloud Path");
    sc.library(B, "Forest", 6);
    sc
}

#[test]
fn cr_701_20_choose_to_reveal_only_after_scrying_then_draw_only_for_a_match() {
    for (name, accept, replace) in [
        ("Test Snow Gull", true, false),
        ("Test Snow Gull", true, true),
        ("Test Snow Gull", false, false),
        ("Forest", true, false),
    ] {
        let mut sc = scene(SCAN);
        if replace {
            sc.card(B, Battlefield, "Test Cloud Net");
        }
        sc.library(A, "Forest", 5);
        let desired = sc.card(A, Library, name);
        let other = sc.card(A, Library, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Cloud Path").unwrap())).join(" ");
        assert!(text.contains("Scry 2") && text.contains("you may reveal the top card of your library. If it's a creature card, draw a card"),"{text}");
        s.cast("Test Cloud Path").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ScryBottom);
        s.pick("move the Island", |_, o| {
            *o == OptionDesc::Card { card: other }
        });
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert_eq!(s.st.zones.list(Library, A).last(), Some(&desired));
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        for seat in [Seat::Spectator, Seat::Player(B)] {
            assert!(seat_view(&s.st, seat).revealed.is_empty());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("offer", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(
                g.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[desired])),
                usize::from(accept)
            );
            let draw = accept && name == "Test Snow Gull" && !replace;
            assert_eq!(
                g.count(|e| matches!(e, Event::Drew { player: A, .. })),
                usize::from(draw)
            );
            assert_eq!(
                g.count(|e| matches!(e, Event::Drew { player: B, .. })),
                usize::from(replace)
            );
            assert_eq!(g.find(A, Hand, name).is_some(), draw);
            assert_eq!(g.st.zones.list(Library, A).last() == Some(&desired), !draw);
            assert_eq!(g.st.zones.list(Library, A)[0], other);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn empty_library_never_prompts_or_draws() {
    let mut s = Script::new(scene(SCAN).build());
    s.cast("Test Cloud Path").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { .. } | Event::Drew { .. })),
        0
    );
}

#[test]
fn unsupported_conditions_and_additional_actions_stay_blocked() {
    for bad in [
        SCAN.replace("NoPeek$ True", "NoPeek$ False"),
        SCAN.replace("RevealOptional$ True", "RevealOptional$ False"),
        SCAN.replace("Card.Creature", "Card.Creature+Blue"),
        SCAN.replace("ConditionDefined$ Remembered", "ConditionDefined$ You"),
        SCAN.replace("DB$ Draw |", "DB$ Draw | NumCards$ 2 |"),
        SCAN.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
