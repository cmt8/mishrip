//! D-1125. State triggers lock in the threshold without an intervening check.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Night Keeper";
const KEEPER: &str = "Name:Test Night Keeper\nManaCost:1 B\nTypes:Creature Elf Wizard\nPT:1/3\n\
 T:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | Execute$ Flock | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 T:Mode$ Always | IsPresent$ Card.Bat+YouCtrl | PresentCompare$ GE3 | Execute$ Leave | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Flock:DB$ Token | TokenOwner$ You | TokenAmount$ X | TokenScript$ test_bat\n\
 SVar:X:TriggeredSpellAbility$CardManaCostLKI\nSVar:Leave:DB$ Sacrifice\nOracle:Text.";
const BAT: &str = "Name:Test White Bat\nManaCost:1\nTypes:Creature Bat\nPT:2/1\nOracle:";
const CAT: &str = "Name:Test Quiet Cat\nManaCost:2\nTypes:Creature Cat\nPT:1/2\nOracle:";
const STOP: &str = "Name:Test Night Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const DROP: &str = "Name:Test Night End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Night Take\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MARK: &str = "Name:Test Bat Bell\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Always | IsPresent$ Card.Bat+YouCtrl | PresentCompare$ GE2 | Execute$ Leave | TriggerZones$ Battlefield | TriggerDescription$ Text.\nSVar:Leave:DB$ Sacrifice\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "test_bat",
    "Name:Test Small Bat\nManaCost:no cost\nTypes:Creature Bat\nPT:1/1\nOracle:",
)];
fn setup(n: usize) -> (Scenario, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, BAT, CAT, STOP, DROP, TAKE], &TOKENS),
        1125,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let keeper = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.card(B, Battlefield, "Test White Bat");
    let bats = (0..n)
        .map(|_| sc.card(A, Battlefield, "Test White Bat"))
        .collect();
    sc.cards(
        A,
        Hand,
        &["Test Quiet Cat", "Test Night Halt", "Test Night End"],
    );
    sc.card(B, Hand, "Test Night Take");
    (sc, keeper, bats)
}
#[test]
fn one_trigger_from_the_group_resolves_before_the_creature_spell() {
    let (sc, id, bats) = setup(1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("When you control three or more Bats"),
        "{text}"
    );
    s.cast("Test Quiet Cat").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&i| s.st.object(i).is_token)
            .count(),
        2
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Night End").target_object(bats[0]).pass_all();
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        assert!(
            g.find(A, Graveyard, NAME).is_some(),
            "the threshold isn't rechecked"
        );
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Quiet Cat").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn entering_above_the_threshold_or_countering_a_pending_trigger_causes_one_trigger() {
    let (sc, id, _) = setup(4);
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.stack.len(), 1);
    let first = s.st.stack[0].id;
    s.cast("Test Night Halt").target_object(first).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_ne!(s.st.stack[0].id, first);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id)),
        2
    );
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn opponents_permanents_do_not_count_and_the_old_controller_cannot_sacrifice_the_source() {
    let (sc, _, _) = setup(2);
    let s = Script::new(sc.build());
    assert!(s.st.stack.is_empty());
    let (sc, id, _) = setup(3);
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Night Take")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(engine_core::layers::chars(&s.st, id).controller, B);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_other_thresholds_persistent_filters_and_additional_resolution_checks() {
    let valid = MARK.replace("Card.Bat+YouCtrl", "Creature.YouCtrl");
    assert!(forge_test_blockers(&valid).is_empty());
    for bad in [
        valid.replace("GE2", "EQ2"),
        valid.replace("GE2", "GE0"),
        valid.replace("GE2", "GEX"),
        valid.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        valid.replace("GE2", "GE2 | ResolvingCheck$ IsPresent"),
        valid.replace("Battlefield", "Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
