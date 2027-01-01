//! D-1003. See docs/rules-notes/d1003-optional-counter-target.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Brook Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const WATER: &str = "Name:Test Brook Water\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Brook Scissors\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Brook Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TOLL: &str = "Name:Test Brook Toll\nManaCost:X\nTypes:Instant\n\
 A:SP$ PutCounter | CounterType$ P1P1 | CounterNum$ X | ValidTgts$ Creature.YouCtrl | SubAbility$ Check | SpellDescription$ Text.\n\
 SVar:Check:DB$ Counter | TargetType$ Spell | ValidTgts$ Card | TargetMin$ 0 | TargetMax$ 1 | UnlessCost$ Y | UnlessPayer$ ThisTargetedController\n\
 SVar:X:Count$xPaid\nSVar:Y:Count$Valid Creature.YouCtrl$GreatestCardPower\nOracle:Put counters on target creature you control. You may also target a spell.";
fn game(mana: usize) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[FOX, WATER, CUT, STOP, TOLL], &[]),
        1003,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let fox = sc.card(A, Battlefield, "Test Brook Fox");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.cards(B, Battlefield, &vec!["Forest"; mana]);
    sc.cards(
        B,
        Hand,
        &["Test Brook Water", "Test Brook Scissors", "Test Brook Stop"],
    );
    let toll = sc.card(A, Hand, "Test Brook Toll");
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(toll)).join(" ");
    assert!(
        text.contains("up to one target spell")
            && text.contains("greatest power")
            && !text.contains("pays {X}"),
        "{text}"
    );
    (s, fox)
}
fn announce(s: &mut Script, fox: ObjectId) {
    s.cast("Test Brook Water")
        .pass()
        .cast("Test Brook Toll")
        .x(1)
        .target_object(fox)
        .target("Test Brook Water")
        .pay();
}
#[test]
fn payment_uses_the_creatures_updated_power_instead_of_the_announced_value() {
    for accept in [false, true] {
        let (mut s, fox) = game(3);
        announce(&mut s, fox);
        s.pass_all();
        assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, B));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("pay or decline", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            })
            .pay();
            assert_eq!(g.st.stack.len(), usize::from(accept));
            if accept {
                g.pass_all();
            }
            assert_eq!(g.st.player(B).life, if accept { 22 } else { 20 });
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.st.object(id).owner == B && g.st.object(id).tapped)
                    .count(),
                if accept { 3 } else { 0 }
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn insufficient_mana_for_the_updated_cost_does_not_offer_payment() {
    let (mut s, fox) = game(2);
    announce(&mut s, fox);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 1);
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_spell_target_is_required_and_no_spell_is_countered() {
    let (mut s, fox) = game(3);
    s.cast("Test Brook Water")
        .pass()
        .cast("Test Brook Toll")
        .x(2)
        .target_object(fox);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 1 });
    s.respond(Response::Pick(vec![])).pay().pass_all();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 22);
}
#[test]
fn an_illegal_spell_target_leaves_the_counter_placement_intact() {
    let (mut s, fox) = game(3);
    announce(&mut s, fox);
    s.pass()
        .cast("Test Brook Stop")
        .target("Test Brook Water")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn an_illegal_creature_target_leaves_a_legal_spell_with_a_zero_cost() {
    let (mut s, fox) = game(0);
    announce(&mut s, fox);
    s.pass()
        .cast("Test Brook Scissors")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
    s.pick("pay zero", |_, o| *o == OptionDesc::Accept)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 22);
}
#[test]
fn reject_unsupported_spell_groups_and_invalid_counts() {
    for bad in [
        TOLL.replace("TargetMax$ 1", "TargetMax$ 2"),
        TOLL.replace("TargetMin$ 0", "TargetMin$ 4"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
