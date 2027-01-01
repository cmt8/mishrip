//! D-438. See docs/rules-notes/d438-draw-limits.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LIMIT: &str = "Test Reading Hour";
const NONE: &str = "Test Sealed Page";
const RESTRICT: &str = "Name:Test Reading Hour
ManaCost:1
Types:Artifact
S:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.
A:AB$ Dig | Cost$ T | DigNum$ 4 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Card.nonCreature+nonLand | ChangeValidDesc$ noncreature, nonland | RestRandomOrder$ True | SpellDescription$ Text.
Oracle:Look at the top four cards of your library. You may reveal a noncreature, nonland card from among them and put it into your hand. Put the rest on the bottom in a random order.";
const STOP: &str = "Name:Test Sealed Page\nManaCost:0\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const DREDGE: &str =
    "Name:Test Mud Reader\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
const EXTRA: &str = "Name:Test Third Lesson\nManaCost:1\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const TAKE: &str = "Name:Test Take Books\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BOOKS: &str = "Test Take Books";
const SHARE: &str = "Name:Test Share Books\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | Defined$ Player | SpellDescription$ Text.\nOracle:Text.";
const UPTO: &str = "Name:Test Select Books\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | Upto$ True | SpellDescription$ Text.\nOracle:Text.";
const MAY: &str = "Name:Test Borrow Books\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | OptionalDecider$ You | SpellDescription$ Text.\nOracle:Text.";
const END: &str = "Name:Test Burn Books\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[RESTRICT, STOP, DREDGE, EXTRA, TAKE, SHARE, UPTO, MAY, END],
            &[],
        ),
        438,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", n);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_121_2_only_opponents_are_limited_in_a_shared_draw() {
    let mut sc = setup(8);
    let id = sc.card(B, Battlefield, LIMIT);
    sc.card(A, Hand, "Test Share Books");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Each opponent can't draw more than one card each turn"),
        "{text}"
    );
    s.cast("Test Share Books").pay().pass_all();
    let drawn: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(drawn, [A, B, B, B, C]);
}
#[test]
fn cr_121_2b_and_3_no_choice_to_exceed_the_limit() {
    let mut sc = setup(8);
    sc.card(B, Battlefield, LIMIT);
    sc.cards(
        A,
        Hand,
        &[
            "Test Borrow Books",
            "Test Select Books",
            "Test Select Books",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Borrow Books").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    s.cast("Test Select Books").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DrawUpTo);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Number(1));
        g.cast("Test Select Books").pay().pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_614_17c_a_replaced_draw_does_not_consume_the_limit_but_a_prohibited_draw_cannot_be_replaced()
{
    for replace in [false, true] {
        let mut sc = setup(8);
        sc.card(B, Battlefield, LIMIT);
        sc.card(A, Graveyard, "Test Mud Reader");
        sc.card(A, Hand, BOOKS);
        let mut s = Script::new(sc.build());
        s.cast(BOOKS).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.pick("draw or dredge", |_, o| {
            if replace {
                matches!(o, OptionDesc::Dredge { .. })
            } else {
                *o == OptionDesc::Decline
            }
        });
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        assert_eq!(s.find(A, Hand, "Test Mud Reader").is_some(), replace);
    }
}

#[test]
fn cr_121_5_putting_a_card_in_hand_is_allowed_under_a_draw_ban() {
    let mut sc = setup(8);
    sc.card(A, Battlefield, LIMIT);
    sc.card(B, Battlefield, NONE);
    let card = sc.card(A, Library, BOOKS);
    sc.card(A, Library, "Test Mud Reader");
    let mut s = Script::new(sc.build());
    s.activate(LIMIT).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, BOOKS).is_some());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}
#[test]
fn cr_121_4_prohibition_prevents_an_empty_library_loss() {
    let mut sc = setup(0);
    sc.card(B, Battlefield, NONE);
    sc.card(A, Hand, BOOKS);
    let mut s = Script::new(sc.build());
    s.cast(BOOKS).pay().pass_all();
    assert!(!s.st.player(A).has_lost);
    assert_eq!(
        s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. })),
        0
    );
}
#[test]
fn cr_614_17_the_strictest_limit_applies_and_ends_with_its_source() {
    let mut sc = setup(12);
    sc.card(B, Battlefield, LIMIT);
    sc.card(C, Battlefield, LIMIT);
    let id = sc.card(A, Battlefield, NONE);
    sc.card(A, Battlefield, "Test Third Lesson");
    sc.cards(A, Hand, &[BOOKS, "Test Burn Books", BOOKS]);
    let mut s = Script::new(sc.build());
    s.cast(BOOKS).pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    s.cast("Test Burn Books").target_object(id).pay().pass_all();
    s.cast(BOOKS).pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn cr_121_2b_upkeep_draw_can_consume_the_turn_draw() {
    let mut sc = setup(9);
    sc.card(B, Battlefield, LIMIT);
    sc.card(A, Hand, BOOKS);
    sc.turn(A, Step::Upkeep);
    sc.st.turn.turn_number = 3;
    let mut s = Script::new(sc.build());
    s.cast(BOOKS).pay().pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn other_limits_unread_keys_and_malformed_filters_stay_blocked() {
    for bad in [
        RESTRICT.replace("DrawLimit$ 1", "DrawLimit$ X"),
        RESTRICT.replace("DrawLimit$ 1", "DrawLimit$ 1 | DuringDrawStep$ True"),
        RESTRICT.replace("ValidPlayer$ Opponent", "ValidPlayer$ ChosenPlayer"),
        RESTRICT.replace("Card.nonCreature+nonLand", "Card.Unsupported"),
        RESTRICT.replace("ChangeValid$ Card.nonCreature+nonLand | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
