//! D-892. Spell-cost increases from a resolved instruction.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STORY: &str = "Name:Test Narrow Pass\nManaCost:0\nTypes:Enchantment Saga\n\
 K:Chapter:2:Toll,Gift\n\
 SVar:Toll:DB$ Effect | StaticAbilities$ Price | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
 SVar:Price:Mode$ RaiseCost | Amount$ 2 | Activator$ Opponent | Type$ Spell | ValidCard$ Card.nonCreature\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Hike\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Effect | StaticAbilities$ Price | SpellDescription$ Text.\n\
 SVar:Price:Mode$ RaiseCost | Amount$ 1 | Activator$ Opponent | Type$ Spell | ValidCard$ Card.nonCreature | EffectZone$ Command\nOracle:Text.";
const DUST: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const MOUSE: &str =
    "Name:Test Swift Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nK:Flash\nOracle:Flash";
const TEA: &str = "Name:Test Steep\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STORY, LAW, DUST, MOUSE, TEA], &[]),
        892,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Narrow Pass", "Test Hike", "Test Erase", "Test Steep"],
    );
    sc.cards(B, Hand, &["Test Swift Mouse", "Test Steep"]);
    sc.card(B, Graveyard, "Test Steep");
    sc.cards(B, Battlefield, &vec!["Island"; lands]);
    sc
}

fn upkeep(s: &mut Script, active: PlayerId) {
    for _ in 0..90 {
        if s.st.turn.active == active
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("never reached upkeep");
}

#[test]
fn the_resolved_chapter_tax_survives_source_loss_and_expires_at_the_next_turn() {
    let mut s = Script::new(scene(1).build());
    let id = s.find(A, Hand, "Test Narrow Pass").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("until your next turn")
            && text.contains("noncreature")
            && text.contains("{2} more"),
        "{text}"
    );
    s.cast("Test Narrow Pass").pass_all().pass();
    assert!(s.can_cast("Test Steep"), "before the chapter resolves");
    s.pass();
    assert!(s.can_cast("Test Steep"));
    s.cast("Test Erase")
        .target("Test Narrow Pass")
        .pass_all()
        .pass();
    assert!(s.can_cast("Test Swift Mouse"));
    assert!(!s.can_cast("Test Steep"));
    assert!(!s.can_cast_with("Test Steep"));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        upkeep(g, B);
        assert!(!g.can_cast("Test Steep"));
        upkeep(g, A);
        g.pass();
        assert!(g.can_cast("Test Steep"));
        assert!(g.can_cast_with("Test Steep"));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn two_resolved_taxes_stack_on_the_graveyard_price() {
    for lands in [2, 3] {
        let mut s = Script::new(scene(lands).build());
        s.cast("Test Narrow Pass").pass_all().pass_all();
        s.cast("Test Hike").pass_all().pass();
        assert_eq!(s.can_cast_with("Test Steep"), lands == 3);
        if lands == 3 {
            s.cast_with("Test Steep").pay().pass_all();
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 3, .. })),
                1
            );
        }
    }
}

#[test]
fn reject_target_dependent_prices_other_zones_and_unsupported_durations() {
    for bad in [
        STORY.replace("Amount$ 2", "Amount$ X"),
        STORY.replace("Amount$ 2", "Amount$ 2 | ValidTarget$ Card.Self"),
        STORY.replace("Type$ Spell", "Type$ Ability"),
        STORY.replace("UntilYourNextTurn", "UntilEndOfCombat"),
        LAW.replace("Zone$ Command", "Zone$ Battlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
