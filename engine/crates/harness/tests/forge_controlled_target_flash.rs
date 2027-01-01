//! D-1654. Conditional flash for a spell normally targeting any permanent.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::controller_of, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glimmer Ink";
const SPELL: &str = "Name:Test Glimmer Ink\nManaCost:0\nTypes:Sorcery\nK:Flashback:0\n\
 S:Mode$ CastWithFlash | Caster$ You | ValidCard$ Card.Self | EffectZone$ All | ValidSA$ Spell.IsTargeting Valid Permanent.YouCtrl | Description$ Text.\n\
 A:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Create a copy of target permanent.\\nFlashback {0}";
const SCOUT: &str = "Name:Test Ink Scout\nManaCost:G\nTypes:Creature Scout\nPT:2/2\nOracle:";
const HIDE: &str =
    "Name:Test Ink Shade\nManaCost:U\nTypes:Creature Shade\nPT:2/2\nK:Shroud\nOracle:Shroud";
const STEAL: &str = "Name:Test Ink Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PERMIT: &str = "Name:Test Ink Pen\nManaCost:2\nTypes:Artifact\nS:Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.\nOracle:Text.";
const BLOCK: &str = "Name:Test Ink Bottle\nManaCost:2\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.\nOracle:Text.";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, SCOUT, HIDE, STEAL, PERMIT, BLOCK], &[]),
        1654,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(active, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(A, Graveyard, NAME);
    sc.card(B, Battlefield, "Test Ink Scout");
    sc
}

#[test]
fn cr_601_3b_flashback_and_the_hand_need_a_legal_controlled_target() {
    for grave in [false, true] {
        let mut sc = scene(B);
        let mine = sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(words.contains("targets a permanent you control"), "{words}");
        s.pass();
        if grave {
            s.cast_with(NAME);
        } else {
            s.cast(NAME);
        }
        assert_eq!(s.options().len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_object(mine).pay().pass_all();
            assert_eq!(g.st.zones.battlefield.len(), 3);
            assert!(
                g.st.object(*g.st.zones.battlefield.last().unwrap())
                    .is_token
            );
            assert_eq!(g.find(A, Exile, NAME).is_some(), grave);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_untargetable_permanent_or_a_prohibition_keeps_both_routes_closed() {
    for blocked in [false, true] {
        let mut sc = scene(B);
        if blocked {
            sc.card(A, Battlefield, "Forest");
            sc.card(B, Battlefield, "Test Ink Bottle");
        } else {
            sc.card(A, Battlefield, "Test Ink Shade");
        }
        let mut s = Script::new(sc.build());
        s.pass();
        assert!(!s.can_cast(NAME) && !s.can_cast_with(NAME));
    }
}

#[test]
fn independent_timing_allows_any_permanent() {
    for active in [A, B] {
        let mut sc = scene(active);
        if active == B {
            sc.card(A, Battlefield, "Test Ink Pen");
        }
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        s.cast(NAME).target("Test Ink Scout").pay().pass_all();
        assert!(s.find(A, Battlefield, "Test Ink Scout").is_some());
    }
}

#[test]
fn only_control_at_announcement_matters() {
    let mut sc = scene(B);
    for p in [A, B] {
        sc.card(p, Hand, "Test Ink Theft");
    }
    let mut s = Script::new(sc.build());
    let original = s.find(B, Battlefield, "Test Ink Scout").unwrap();
    s.pass()
        .cast("Test Ink Theft")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(controller_of(&s.st, original), A);
    s.pass().cast(NAME).target_object(original).pay();
    s.pass()
        .cast("Test Ink Theft")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(controller_of(&s.st, original), B);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Ink Scout").is_some());
}

#[test]
fn other_conditions_and_target_lists_stay_blocked() {
    assert!(
        forge_test_blockers(SPELL).is_empty(),
        "{:?}",
        forge_test_blockers(SPELL)
    );
    for (old, new) in [
        ("Caster$ You", "Caster$ Opponent"),
        ("Permanent.YouCtrl", "Permanent.OppCtrl"),
        ("ValidTgts$ Permanent", "ValidTgts$ Creature"),
        (
            "ValidTgts$ Permanent",
            "ValidTgts$ Permanent | TargetMin$ 0 | TargetMax$ 1",
        ),
        ("EffectZone$ All", "EffectZone$ Graveyard"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
