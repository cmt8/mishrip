//! D-668. See docs/rules-notes/d668-attached-planeswalkers.md.
use card_model::{CounterKind, CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Pilgrim Rod";
const ROD: &str = "Name:Test Pilgrim Rod\nManaCost:2\nTypes:Legendary Artifact Planeswalker Equipment\nLoyalty:6\n\
 S:Mode$ CantAttack | ValidCard$ Creature | Target$ Card.Self+AttachedTo Creature | Description$ Text.\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.AttachedTo Creature | Secondary$ True | AddTrigger$ Echo | Description$ Text.\n\
 SVar:Echo:Mode$ DamageDealtOnce | CombatDamage$ True | ValidSource$ Creature.EquippedBy | Execute$ Add | TriggerZones$ Battlefield | PlayerTurn$ True | TriggerDescription$ Text.\n\
 SVar:Add:DB$ PutCounter | CounterType$ LOYALTY | CounterNum$ X\n\
 SVar:X:TriggerCount$DamageAmount\n\
 A:AB$ Attach | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Buff | SpellDescription$ Text.\n\
 SVar:Buff:DB$ PutCounter | Defined$ Targeted | CounterType$ P1P1 | CounterNum$ 1\nOracle:[+1]: Attach this artifact to up to one target creature you control. Put a +1/+1 counter on it.";
const CAT: &str =
    "Name:Test Long Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/3\nK:Trample\nOracle:Trample";
const ANCHOR: &str = "Name:Test Anchor\nManaCost:2\nTypes:Creature Human\nPT:1/1\n\
 A:AB$ Pump | Cost$ T | ValidTgts$ Equipment.YouCtrl | SubAbility$ Link | StackDescription$ None | SpellDescription$ Text.\n\
 SVar:Link:DB$ Attach | Object$ ParentTarget | ValidTgts$ Creature.YouCtrl\nOracle:{T}: Attach target Equipment you control to target creature you control.";
const KILL: &str = "Name:Test Banish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId, step: Step) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ROD, CAT, ANCHOR, KILL], &[]),
        668,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(active, step);
    let rod = sc.card(A, Battlefield, NAME);
    sc.counters(rod, CounterKind::LOYALTY, 6);
    let cat = sc.card(A, Battlefield, "Test Long Cat");
    (sc, rod, cat)
}
fn attack_walker(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==id))
}
#[test]
fn attack_restriction_follows_the_current_host_at_declaration() {
    for attached in [true, false] {
        let (mut sc, rod, cat) = scene(B, Step::BeginningOfCombat);
        if attached {
            sc.attach(rod, cat);
        }
        sc.card(B, Battlefield, "Test Long Cat");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(rod)).join(" ");
        assert!(
            text.contains("attached to a creature")
                && text.contains("can't be attacked")
                && text.contains("combat damage")
                && text.contains("during your turn"),
            "{text}"
        );
        s.pass_all();
        assert_eq!(attack_walker(&s, rod), !attached);
        assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
    }
}
#[test]
fn attaching_after_declaration_does_not_remove_the_walker_from_combat() {
    let (mut sc, rod, cat) = scene(B, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Anchor");
    sc.card(B, Battlefield, "Test Long Cat");
    let mut s = Script::new(sc.build());
    s.pass_all().pick(
        "walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==rod),
    );
    s.pass()
        .activate("Test Anchor")
        .target_object(rod)
        .target_object(cat)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(rod).attached_to, Some(cat));
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.object(rod).counters_of(CounterKind::LOYALTY), 3);
}
#[test]
fn a_host_dealing_damage_on_the_other_players_turn_does_not_add_loyalty() {
    let (mut sc, rod, cat) = scene(B, Step::BeginningOfCombat);
    sc.attach(rod, cat);
    sc.card(B, Battlefield, "Test Long Cat");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: A, .. })
        })
        .pass_all();
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{blocker,..}if *blocker==cat),
    )
    .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(rod).counters_of(CounterKind::LOYALTY), 6);
}
#[test]
fn split_combat_damage_goes_on_the_stack_once_and_survives_detachment() {
    let (mut sc, rod, cat) = scene(A, Step::BeginningOfCombat);
    sc.attach(rod, cat);
    sc.card(A, Hand, "Test Banish");
    sc.card(B, Battlefield, "Test Anchor");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
        .pass_all();
    s.respond(Response::Number(2));
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Banish").target_object(cat).pass_all();
    assert_eq!(s.st.object(rod).attached_to, None);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert_eq!(game.st.object(rod).counters_of(CounterKind::LOYALTY), 9);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn loyalty_is_paid_with_zero_targets_and_the_chosen_host_gets_the_counter() {
    for pick in [true, false] {
        let (mut sc, rod, cat) = scene(A, Step::PrecombatMain);
        sc.card(B, Battlefield, "Test Long Cat");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        if pick {
            s.target_object(cat);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        assert_eq!(s.st.object(rod).counters_of(CounterKind::LOYALTY), 7);
        assert_eq!(s.st.object(rod).attached_to, pick.then_some(cat));
        assert_eq!(s.st.object(cat).counters_of(PlusOne), u32::from(pick));
    }
}
#[test]
fn reject_unknown_attachment_or_trigger_conditions() {
    for bad in [
        ROD.replace("Self+AttachedTo Creature", "Self+AttachedTo Land"),
        ROD.replace("Secondary$ True", "Secondary$ Maybe"),
        ROD.replace(
            "AttachedTo Creature | Secondary",
            "AttachedTo Creature.OppCtrl | Secondary",
        ),
        ROD.replace("Creature.EquippedBy", "Creature.EquippedBy+attacking"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
