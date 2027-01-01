//! D-572. See docs/rules-notes/d572-valid-groups.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const REGEN: &str = "Name:Test Fold\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | Defined$ Valid Creature.YouCtrl | SpellDescription$ Text.\nOracle:Regenerate each creature you control.";
const GOAD: &str = "Name:Test Clamor\nManaCost:0\nTypes:Instant\nA:SP$ Goad | ValidTgts$ Player | Defined$ Valid Creature.ControlledBy TargetedPlayer | SpellDescription$ Text.\nOracle:Goad each creature target player controls.";
const NAME: &str = "Test Bastion";
const CAPTAIN: &str = "Name:Test Bastion\nManaCost:0\nTypes:Creature Fox\nPT:1/4\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PumpAll | ValidCards$ Creature.StrictlyOther+YouCtrl | NumAtt$ +2 | NumDef$ +2 | SubAbility$ Guard\n\
SVar:Guard:DB$ PutCounter | Defined$ Valid Creature.Other+YouCtrl | CounterType$ Indestructible | CounterNum$ 1\nOracle:Text.";
const DROP: &str = "Name:Test Collapse\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Destroy all creatures.";
const FOX: &str = "Name:Test Kit\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Shroud";
const WOLF: &str = "Test Wolf";
const CUB: &str = "Name:Test Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:2/2\nK:Flash\nOracle:Flash";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[REGEN, GOAD, CAPTAIN, DROP, FOX, CUB], &[]),
        572,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_701_19_separate_shields_only_for_the_creatures_present_at_resolution() {
    let mut sc = scene();
    let shielded = sc.cards(A, Battlefield, &["Test Kit", WOLF]);
    let theirs = sc.card(B, Battlefield, WOLF);
    sc.cards(
        A,
        Hand,
        &["Test Fold", WOLF, "Test Collapse", "Test Collapse"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Fold")
        .pay()
        .pass_all()
        .cast(WOLF)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Collapse").pay().pass_all();
        for id in &shielded {
            assert!(g.st.object(*id).tapped);
        }
        assert!(!g.st.zones.battlefield.contains(&theirs));
        assert_eq!(g.st.zones.battlefield.len(), 2);
        g.cast("Test Collapse").pay().pass_all();
        assert!(g.st.zones.battlefield.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_701_15_only_the_player_is_targeted() {
    let mut sc = scene();
    let kit = sc.card(B, Battlefield, "Test Kit");
    let mine = sc.card(A, Battlefield, WOLF);
    sc.card(B, Hand, WOLF);
    let noise = sc.card(A, Hand, "Test Clamor");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(noise)).join(" ");
    assert!(words.contains("target player controls"), "{words}");
    s.cast("Test Clamor")
        .target_player(B)
        .pay()
        .pass()
        .cast(WOLF)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(kit).goaded, [A]);
    let late = s.find(B, Battlefield, WOLF).unwrap();
    assert_eq!(s.st.object(late).goaded, [A]);
    assert!(s.st.object(mine).goaded.is_empty());
}
#[test]
fn cr_122_1_keyword_counters_go_on_each_other_creature() {
    let mut sc = scene();
    let kit = sc.card(A, Battlefield, "Test Kit");
    let wolf = sc.card(B, Battlefield, WOLF);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    let kind = CounterKind::of_keyword(Keyword::Indestructible).unwrap();
    assert_eq!(s.st.object(kit).counters_of(kind), 1);
    assert_eq!(s.st.object(wolf).counters_of(kind), 0);
    assert_eq!(s.st.object(source).counters_of(kind), 0);
    assert_eq!(chars(&s.st, kit).power, Some(4));
    assert!(
        chars(&s.st, kit)
            .keywords
            .contains(&Keyword::Indestructible)
    );
}
#[test]
fn ambiguous_multiple_player_groups_or_mixed_targeting_are_blocked() {
    for bad in [
        GOAD.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        REGEN.replace("Defined$", "ValidTgts$ Creature | Defined$"),
        CAPTAIN.replace("Other+YouCtrl", "Other+YouCtrl+Missing"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
