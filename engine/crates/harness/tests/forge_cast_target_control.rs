//! D-2424. Gain control of the permanents targeted by a spell as it became cast.
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId,
    layers::controller_of,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const EMBLEM: &str = "Name:Test Claim\nManaCost:0\nTypes:Sorcery\n\
  A:SP$ Effect | Name$ Emblem — Test Claim | Triggers$ Observe | Duration$ Permanent | SpellDescription$ Text.\n\
  SVar:Observe:Mode$ SpellCast | ValidActivatingPlayer$ You | TargetsValid$ Permanent.inZoneBattlefield | Execute$ Take | TriggerDescription$ Text.\n\
  SVar:Take:DB$ GainControl | Defined$ TriggeredSpellAbilityTargets\nOracle:Text.";
const PAIR: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\n\
  A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
  SVar:More:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\nOracle:Text.";
const SINGLE: &str = "Name:Test One Ember\nManaCost:0\nTypes:Instant\n\
  A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SWAP: &str = "Name:Test Shift Ember\nManaCost:0\nTypes:Instant\n\
  A:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\nOracle:You may choose new targets for target spell.";
const COUNTER: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\n\
  A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell\nOracle:Text.";
const BOUNCE: &str = "Name:Test Return Ember\nManaCost:0\nTypes:Instant\n\
  A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[EMBLEM, PAIR, SINGLE, SWAP, COUNTER, BOUNCE, HIDE], &[]),
        2424,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(A, Step::PrecombatMain);
    let x = sc.card(B, Battlefield, "Test Golem");
    let y = sc.card(B, Battlefield, "Test Golem");
    sc.cards(A, Hand, &["Test Claim", "Test Pair", "Test One Ember"]);
    sc.cards(
        B,
        Hand,
        &[
            "Test Return Ember",
            "Test Hide Ember",
            "Test Shift Ember",
            "Test Stop",
            "Test One Ember",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Claim").pass_all();
    (s, x, y)
}

// CR 601.2i, 603.2c, 611.2c. Only one trigger and one control
// change per distinct object, including across target groups.
#[test]
fn every_group_is_captured_once_and_survives_save_load() {
    for same in [false, true] {
        let (mut s, x, y) = game();
        s.cast("Test Pair")
            .target_object(x)
            .target_object(if same { x } else { y });
        assert_eq!(s.st.stack.len(), 2);
        let trigger = &s.st.stack[1];
        assert_eq!(trigger.remembered, if same { vec![x] } else { vec![x, y] });
        assert_eq!(trigger.all_targets().count(), 0);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(controller_of(&s.st, x), A);
        assert_eq!(controller_of(&s.st, y), if same { B } else { A });
        assert_eq!(
            s.count(|e| matches!(e,Event::ControlChanged{object,controller:A} if *object==x)),
            1
        );
        assert_eq!(s.st.object(x).damage_marked, 0);
        s.pass_all();
        assert_eq!(controller_of(&s.st, x), A);
    }
}

// CR 115.9b. Ignore players but keep a permanent in another group,
// even if the spell subsequently leaves the stack.
#[test]
fn countering_the_spell_does_not_erase_its_permanent_targets() {
    let (mut s, x, y) = game();
    s.cast("Test Pair").target_player(A).target_object(y);
    assert_eq!(s.st.stack[1].remembered, [y]);
    s.pass().cast("Test Stop").target("Test Pair").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(controller_of(&s.st, x), B);
    assert_eq!(controller_of(&s.st, y), A);
    assert_eq!(s.st.player(A).life, 40);
}

// CR 601.2i. A later change of target affects the spell alone.
#[test]
fn retargeting_keeps_the_original_trigger() {
    let (mut s, x, y) = game();
    s.cast("Test One Ember").target_object(x).pass();
    s.cast("Test Shift Ember")
        .target("Test One Ember")
        .pass_all()
        .target_object(y);
    s.pass_all().pass_all();
    assert_eq!(controller_of(&s.st, x), A);
    assert_eq!(controller_of(&s.st, y), B);
    assert_eq!(s.st.object(x).damage_marked, 0);
    assert_eq!(s.st.object(y).damage_marked, 1);
}

// CR 400.7. A target leaving play doesn't remove the other.
#[test]
fn one_departed_permanent_leaves_the_other() {
    let (mut s, x, y) = game();
    s.cast("Test Pair").target_object(x).target_object(y).pass();
    s.cast("Test Return Ember")
        .target_object(x)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Hand, "Test Golem").is_some());
    assert_eq!(controller_of(&s.st, y), A);
    s.pass_all();
    assert_eq!(s.st.object(y).damage_marked, 1);
}

#[test]
fn a_player_only_spell_or_an_opponents_spell_does_not_trigger() {
    let (mut s, x, _) = game();
    s.cast("Test One Ember").target_player(B);
    assert_eq!(s.st.stack.len(), 1);
    s.pass().cast("Test One Ember").target_object(x);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(controller_of(&s.st, x), B);
    assert_eq!(s.st.player(B).life, 39);
}

#[test]
fn a_cast_target_control_body_checks_the_whole_field_set() {
    let reordered = EMBLEM.replace(
        "DB$ GainControl | Defined$ TriggeredSpellAbilityTargets",
        "Defined$ TriggeredSpellAbilityTargets | DB$ GainControl",
    );
    assert_ne!(reordered, EMBLEM);
    let blocked = forge_test_blockers(&reordered);
    assert!(blocked.is_empty(), "{blocked:?}");
    assert!(
        !forge_test_blockers(
            &reordered.replace("DB$ GainControl", "DB$ GainControl | UntilEndOfTurn$ True")
        )
        .is_empty()
    );
}

#[test]
fn narrower_or_differently_controlled_gains_stay_blocked() {
    for bad in [
        EMBLEM.replace("Permanent.inZoneBattlefield", "Creature.inZoneBattlefield"),
        EMBLEM.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        EMBLEM.replace(
            "TriggeredSpellAbilityTargets",
            "TriggeredSpellAbilityTargets | UntilEndOfTurn$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const HIDE: &str = "Name:Test Hide Ember\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Shroud | SpellDescription$ Text.\nOracle:Text.";

// CR 115.9b, 608.2b. Only the spell has a target to recheck.
#[test]
fn shroud_prevents_the_spell_but_the_emblem_still_takes_control() {
    let (mut s, x, _) = game();
    s.cast("Test One Ember").target_object(x).pass();
    s.cast("Test Hide Ember").target_object(x).pass_all();
    s.pass_all().pass_all();
    assert_eq!(controller_of(&s.st, x), A);
    assert_eq!(s.st.object(x).damage_marked, 0);
}
