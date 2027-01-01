//! D-591. See docs/rules-notes/d591-drawers.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Guest Book";
const SHARE: &str = "Name:Test Guest Book\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Draw | Defined$ Opponent | RememberDrawn$ AllReplaced | SubAbility$ Others | SpellDescription$ Text.\n\
 SVar:Others:DB$ Draw | NumCards$ X | SubAbility$ Done | StackDescription$ Text.\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:X:PlayerCountOpponents$HasPropertyIsRememberedOrController\n\
 Oracle:Each opponent draws a card, then you draw a card for each opponent who drew a card this way.";
const EXTRA: &str = "Name:Test Guest Mirror\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const TAKE: &str = "Name:Test Guest Guide\nManaCost:2\nTypes:Creature Bird\nPT:2/2\n\
 R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
const MUD: &str =
    "Name:Test Guest Mask\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
const LIMIT: &str = "Name:Test Guest Limit\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SHARE, EXTRA, TAKE, MUD, LIMIT, GIFT], &[]),
        591,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.library(C, "Forest", n);
    sc.card(A, Hand, NAME);
    sc
}
fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect()
}
#[test]
fn each_drawing_opponent_counts_once_even_with_extra_draws() {
    let mut sc = scene(9);
    sc.card(B, Battlefield, "Test Guest Mirror");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("for each opponent who drew a card this way"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(draws(&s), [B, B, C, A, A]);
}
#[test]
fn count_actual_opponents_when_another_player_takes_the_draws() {
    // B takes C’s draw and then the controller’s one resulting draw.
    for (p, drawn) in [(A, vec![A, A]), (B, vec![B, B, B])] {
        let mut sc = scene(9);
        sc.card(p, Battlefield, "Test Guest Guide");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        assert_eq!(draws(&s), drawn);
    }
}
#[test]
fn an_empty_library_and_exhausted_limits_add_nothing() {
    let mut s = Script::new(scene(0).build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(draws(&s), [B, A]);
    assert!(s.st.player(C).has_lost);
    let mut sc = scene(9);
    sc.card(A, Battlefield, "Test Guest Limit");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast(NAME).pay().pass_all();
    }
    assert_eq!(draws(&s), [B, C, A, A]);
}
#[test]
fn save_during_replacement_without_exposing_a_card() {
    for replace in [true, false] {
        let mut sc = scene(9);
        sc.card(C, Graveyard, "Test Guest Mask");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        assert_eq!((s.who(), s.kind()), (C, ChoiceKind::ChooseReplacement));
        assert!(player_view(&s.st, A).decision.is_none());
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pick("replace", |_, o| {
                if replace {
                    matches!(o, OptionDesc::Dredge { .. })
                } else {
                    *o == OptionDesc::Decline
                }
            });
            assert_eq!(g.st.player(A).drawn_this_turn, if replace { 1 } else { 2 });
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        assert_eq!(&s.events[n..], loaded.events);
    }
}
#[test]
fn reject_different_subjects_or_unlinked_counts() {
    for bad in [
        SHARE.replace("Opponent |", "Player |"),
        SHARE.replace("AllReplaced", "True"),
        SHARE.replace("HasPropertyIsRememberedOrController", "Amount"),
        SHARE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SHARE.replace("NumCards$ X", "NumCards$ X | Defined$ Opponent"),
        SHARE.replace("Defined$ Opponent", "Defined$ Opponent | NumCards$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-672. Actual draws, not acceptances, determine the life gains.
const GIFT:&str="Name:Test Tea
ManaCost:2
Types:Artifact
A:AB$ Draw | Cost$ T | Defined$ Player | OptionalDecider$ True | RememberDrawn$ AllReplaced | SubAbility$ Reward | SpellDescription$ Text.
SVar:Reward:DB$ GainLife | Defined$ RememberedController | LifeAmount$ 3 | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn offer(s: &mut Script, p: PlayerId, accept: bool) {
    assert_eq!((s.who(), s.kind()), (p, ChoiceKind::MayAbility));
    s.pick("offer", |_, o| {
        *o == if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn cr_101_4_ask_everyone_before_drawing_and_reward_each_actual_drawer_once() {
    let mut sc = scene(9);
    sc.turn(C, Step::PrecombatMain);
    let tea = sc.card(C, Battlefield, "Test Tea");
    sc.card(A, Battlefield, "Test Guest Mirror");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(tea)).join(" ");
    assert!(
        text.contains("who drew a card this way gains 3 life"),
        "{text}"
    );
    s.activate("Test Tea").pay().pass_all();
    offer(&mut s, C, true);
    offer(&mut s, A, true);
    assert!(draws(&s).is_empty());
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        offer(g, B, false);
        assert_eq!(draws(g), [C, A, A]);
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.player(B).life, 40);
        assert_eq!(g.st.player(C).life, 43);
        let last_draw = g
            .events
            .iter()
            .rposition(|e| matches!(e, Event::Drew { .. }))
            .unwrap();
        let first_gain = g
            .events
            .iter()
            .position(|e| matches!(e, Event::LifeChanged { .. }))
            .unwrap();
        assert!(last_draw < first_gain);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_614_6_the_drawer_can_differ_from_the_player_who_said_yes() {
    let mut sc = scene(9);
    sc.card(A, Battlefield, "Test Tea");
    sc.card(B, Battlefield, "Test Guest Guide");
    let mut s = Script::new(sc.build());
    s.activate("Test Tea").pay().pass_all();
    offer(&mut s, A, true);
    offer(&mut s, B, false);
    offer(&mut s, C, true);
    assert_eq!(draws(&s), [B, B]);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 43);
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn cr_121_3_prohibition_is_checked_again_and_a_prior_draw_gives_no_reward() {
    let mut sc = scene(9);
    sc.cards(
        A,
        Battlefield,
        &["Test Tea", "Test Tea", "Test Guest Limit"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Tea").pay().pass_all();
    for p in [A, B, C] {
        offer(&mut s, p, true);
    }
    s.activate("Test Tea").pay().pass_all();
    offer(&mut s, A, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(draws(&s), [A, B, C]);
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).life, 43);
    }
}
#[test]
fn dredge_and_empty_draws_do_not_gain_life() {
    for dredge in [true, false] {
        let mut sc = scene(if dredge { 5 } else { 0 });
        sc.card(A, Battlefield, "Test Tea");
        if dredge {
            sc.card(C, Graveyard, "Test Guest Mask");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Tea").pay().pass_all();
        offer(&mut s, A, true);
        offer(&mut s, B, false);
        offer(&mut s, C, true);
        if dredge {
            assert_eq!(s.st.player(A).life, 40);
            s.pick("dredge", |_, o| matches!(o, OptionDesc::Dredge { .. }));
        }
        assert_eq!(s.st.player(C).has_lost, !dredge);
        assert_eq!(draws(&s), [A]);
        assert_eq!(s.st.player(A).life, 43);
        assert_eq!(s.st.player(C).life, 40);
    }
}
#[test]
fn reject_different_draw_recipients_and_reward_shapes() {
    for bad in [
        GIFT.replace("OptionalDecider$ True", "OptionalDecider$ False"),
        GIFT.replace("Defined$ Player", "Defined$ Opponent"),
        GIFT.replace("AllReplaced", "True"),
        GIFT.replace("LifeAmount$ 3", "LifeAmount$ X"),
        GIFT.replace("RememberedController", "You"),
        GIFT.replace("Defined$ Player", "NumCards$ 2 | Defined$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
