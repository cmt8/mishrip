//! D-355. CR 702.118. See docs/rules-notes/d355-skulk.md.
use card_model::Keyword;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FISH: &str =
    "Name:Test Slow Fish\nManaCost:0\nTypes:Creature Fish\nPT:1/3\nK:Skulk\nOracle:Skulk";
const WALL: &str = "Name:Test Slow Wall\nManaCost:0\nTypes:Creature Wall\nPT:2/3\nOracle:";
const CLOAK: &str = "Name:Test Shadow Screen\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Skulk | Description$ Text.\nOracle:Text.";
const PUSH: &str = "Name:Test High Tide\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | NumAtt$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SILENCE: &str = "Name:Test Low Tide\nManaCost:0\nTypes:Instant\n\
 A:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

fn scene(fish: &str, wall: &str, grant: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[fish, wall, CLOAK, PUSH, SILENCE], &[]),
        355,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Slow Fish");
    sc.card(B, Battlefield, "Test Slow Wall");
    if grant {
        sc.card(A, Battlefield, "Test Shadow Screen");
    }
    sc.cards(A, Hand, &["Test High Tide", "Test Low Tide"]);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    s
}

#[test]
fn cr_702_118b_current_signed_power_and_strict_inequality() {
    for (a, b) in [(1, 2), (1, 1), (2, 1), (-1, 0), (-1, -1), (-1, -2)] {
        let mut s = scene(
            &FISH.replace("PT:1", &format!("PT:{a}")),
            &WALL.replace("PT:2", &format!("PT:{b}")),
            false,
        );
        s.pass_all();
        assert_eq!(
            s.kind() == ChoiceKind::DeclareBlockers,
            b <= a,
            "{a} against {b}"
        );
    }
}

#[test]
fn cr_509_1b_check_power_at_block_declaration_and_keep_a_legal_block() {
    let mut s = scene(FISH, WALL, false);
    s.cast("Test High Tide")
        .target("Test Slow Fish")
        .pay()
        .pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        assert_eq!(game.kind(), ChoiceKind::DeclareBlockers);
        game.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_613_1f_granted_and_printed_skulk_are_both_removed_by_later_loss() {
    for fish in [
        FISH.to_string(),
        FISH.replace("K:Skulk\n", "")
            .replace("Oracle:Skulk", "Oracle:"),
    ] {
        let mut s = scene(&fish, WALL, true);
        let id = s.find(A, Battlefield, "Test Slow Fish").unwrap();
        let view = player_view(&s.st, B);
        assert!(
            view.battlefield
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .keywords
                .contains(&Keyword::Skulk)
        );
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        copy.pass_all();
        assert_ne!(copy.kind(), ChoiceKind::DeclareBlockers);
        s.cast("Test Low Tide")
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    }
}

#[test]
fn reject_unrecognized_keyword_parameters() {
    assert!(!forge_test_blockers(&FISH.replace("K:Skulk", "K:Skulk:2")).is_empty());
}
