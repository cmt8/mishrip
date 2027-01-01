//! D-1404. See docs/rules-notes/d1404-multiple-draw-replacement.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Shared Shelf";
const SHELF:&str="Name:Test Shared Shelf
ManaCost:3
Types:Artifact
R:Event$ DrawCards | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | Number$ GE2 | ReplaceWith$ Share | Description$ Text.
SVar:Share:DB$ Draw | Defined$ You & ReplacedPlayer
Oracle:Text.";
const DRAW: &str = "Name:Test Library Card\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ALL: &str = "Name:Test Joint Reading\nManaCost:0\nTypes:Instant\nA:SP$ Draw | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Separate Notes\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ Draw | NumCards$ 1\nOracle:Text.";
const ONE: &str = "Name:Test Short Note\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Annual Review\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const LIMIT: &str = "Name:Test Library Silence\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn scene(players: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SHELF, DRAW, ALL, TWO, ONE, DOUBLE, LIMIT], &[]),
        1404,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in 0..players {
        sc.library(PlayerId(p), "Island", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Joint Reading",
            "Test Short Note",
            "Test Separate Notes",
            "Test Library Card",
        ],
    );
    sc
}
fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn cr_121_2a_separate_instructions_do_not_combine_or_share_ones_own_draws() {
    let mut sc = scene(2);
    let shelf = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(shelf)).join(" ");
    assert!(
        text.contains("two or more cards") && text.contains("each draw a card"),
        "{text}"
    );
    s.cast("Test Separate Notes").pass_all();
    assert_eq!(draws(&s), [A, A]);
    s.cast("Test Library Card").target_player(B).pass_all();
    assert_eq!(draws(&s), [A, A, B, B, B]);
}
#[test]
fn cr_121_2c_each_player_has_an_independent_instruction_with_apnap_for_both_branches() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Joint Reading").pass_all();
    assert_eq!(draws(&s), [A, B, A, B]);
}
#[test]
fn cr_616_1g_choose_the_group_replacement_first_then_double_the_individual_draw() {
    let mut sc = scene(3);
    let b = sc.card(B, Battlefield, NAME);
    let c = sc.card(C, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Annual Review");
    let mut s = Script::new(sc.build());
    s.cast("Test Library Card").target_player(A).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, id, last, other) in [(&mut s, b, B, C), (&mut resumed, c, C, B)] {
        g.pick(
            "first shared draw",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
        );
        // The other shelf can replace the two resulting draws. The one
        // already applied cannot replace another event in its own branch.
        assert_eq!(draws(g), [A, other, last]);
    }
}
#[test]
fn cr_614_5_each_replacement_applies_once_per_branch() {
    for (original, expected) in [
        ("Test Short Note", vec![A, B]),
        ("Test Library Card", vec![A, A, B]),
    ] {
        let mut sc = scene(2);
        sc.card(B, Battlefield, NAME);
        sc.card(A, Battlefield, "Test Annual Review");
        let mut s = Script::new(sc.build());
        s.cast(original);
        if original == "Test Library Card" {
            s.target_player(A);
        }
        s.pass_all();
        assert_eq!(draws(&s), expected);
    }
}
#[test]
fn cr_121_2b_limit_applies_to_the_individual_draws_after_replacement() {
    let mut sc = scene(2);
    sc.card(B, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Library Silence");
    let mut s = Script::new(sc.build());
    s.cast("Test Short Note")
        .pass_all()
        .cast("Test Library Card")
        .target_player(A)
        .pass_all();
    assert_eq!(draws(&s), [A, B]);
}
#[test]
fn reject_single_draw_thresholds_unknown_recipients_and_followups() {
    for bad in [
        SHELF.replace("GE2", "GE1"),
        SHELF.replace("GE2", "GT2"),
        SHELF.replace("Player.Opponent", "You"),
        SHELF.replace("You & ReplacedPlayer", "You"),
        SHELF.replace("You & ReplacedPlayer", "You & ReplacedPlayer | NumCards$ 3"),
        SHELF.replace(
            "You & ReplacedPlayer",
            "You & ReplacedPlayer | SubAbility$ Other",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1489. See docs/rules-notes/d1489-draw-instruction-bonus.md.
const BONUS: &str = "Name:Test Pocket Notebook\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
R:Event$ DrawCards | ActiveZones$ Battlefield | ValidPlayer$ You | CheckSVar$ Size | SVarCompare$ LE1 | ReplaceWith$ Extra | Description$ Text.\n\
SVar:Extra:DB$ Draw | NumCards$ ReplaceCount$Number/Plus.1\nSVar:Size:Count$ValidHand Card.YouOwn\nOracle:Text.";
fn low_hand(spell: &str, extra: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BONUS, ONE, TWO, ALL, DRAW, DOUBLE, LIMIT, SHELF], &[]),
        1489,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 16);
    }
    sc.card(A, Hand, spell);
    for _ in 0..extra {
        sc.card(A, Hand, "Island");
    }
    sc.card(A, Battlefield, "Test Pocket Notebook");
    sc
}

#[test]
fn a_card_is_added_once_to_the_whole_instruction_according_to_hand_size() {
    for (spell, extra, expected) in [
        ("Test Library Card", 0, 4),
        ("Test Library Card", 1, 4),
        ("Test Library Card", 2, 3),
        ("Test Short Note", 0, 2),
        ("Test Separate Notes", 0, 3),
    ] {
        let mut s = Script::new(low_hand(spell, extra).build());
        let creature = s.find(A, Battlefield, "Test Pocket Notebook").unwrap();
        let text = rules_text(s.st.card_def(creature)).join(" ");
        assert!(
            text.contains("one or fewer") && text.contains("plus one"),
            "{text}"
        );
        s.cast(spell);
        if spell == "Test Library Card" {
            s.target_player(A);
        }
        s.pay().pass_all();
        assert_eq!(draws(&s), vec![A; expected]);
        assert_eq!(s.st.player(A).drawn_this_turn as usize, expected);
    }
}

#[test]
fn group_bonus_precedes_individual_draw_doubling_and_still_obeys_limits() {
    for limit in [false, true] {
        let mut sc = low_hand("Test Joint Reading", 0);
        sc.card(A, Battlefield, "Test Annual Review");
        if limit {
            sc.card(B, Battlefield, "Test Library Silence");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Joint Reading").pay().pass_all();
        assert_eq!(
            draws(&s),
            if limit {
                vec![A, B, B]
            } else {
                vec![A, A, A, A, A, A, B, B]
            }
        );
    }
}

#[test]
fn a_single_draw_allows_both_replacement_orders_after_reload() {
    let mut sc = low_hand("Test Short Note", 0);
    let annual = sc.card(A, Battlefield, "Test Annual Review");
    let mut s = Script::new(sc.build());
    let bonus = s.find(A, Battlefield, "Test Pocket Notebook").unwrap();
    s.cast("Test Short Note").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, id, n) in [(&mut s, annual, 3), (&mut copy, bonus, 4)] {
        g.pick(
            "which first",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
        );
        assert_eq!(draws(g), vec![A; n]);
    }
}

#[test]
fn each_copy_modifies_the_group_once() {
    let mut sc = low_hand("Test Library Card", 1);
    let second = sc.card(A, Battlefield, "Test Pocket Notebook");
    let mut s = Script::new(sc.build());
    s.cast("Test Library Card")
        .target_player(A)
        .pay()
        .pass_all();
    s.pick(
        "second first",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==second),
    );
    assert_eq!(draws(&s), vec![A; 5]);
}

#[test]
fn partial_or_unrelated_instruction_replacements_are_rejected() {
    for bad in [
        BONUS.replace("Plus.1", "Plus.2"),
        BONUS.replace("ReplaceCount$Number", "ReplaceCount$Amount"),
        BONUS.replace("Card.YouOwn", "Creature.YouOwn"),
        BONUS.replace("LE1", "GE1"),
        BONUS.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        BONUS.replace("LE1", "LE1 | Number$ GE2"),
        BONUS.replace("Plus.1", "Plus.1 | SubAbility$ More"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
