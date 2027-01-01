//! D-1819. A planeswalker's loyalty ability is a stack target.
use card_model::{CardType, ContinuousEffect, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Field Verdict
ManaCost:0
Types:Instant
A:SP$ Charm | Choices$ Stop,Gift,Pain | CharmNum$ 2
SVar:Stop:DB$ Counter | TargetType$ Activated | ValidTgts$ Planeswalker | SpellDescription$ Counter target loyalty ability of a planeswalker.
SVar:Gift:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
SVar:Pain:DB$ LoseLife | Defined$ You | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Choose two —\\n• Counter target loyalty ability of a planeswalker.\\n• You gain 2 life.\\n• You lose 1 life.";
const WALKER: &str = "Name:Test Pool Guide\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:[−1]: You gain 5 life.";
fn scene(walker: &str, loyalty: u32) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, walker], &[]),
        1819,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    let pw = sc.card(A, Battlefield, "Test Pool Guide");
    sc.counters(pw, CounterKind::LOYALTY, loyalty);
    sc.card(B, Hand, "Test Field Verdict");
    (Script::new(sc.build()), pw)
}
fn remove_type(s: &mut Script, pw: ObjectId) {
    let card = s.st.object(pw).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: pw,
            card,
            controller: A,
            affected: vec![pw],
            effects: vec![ContinuousEffect::RemoveTypes(vec![CardType::Planeswalker])],
            until_end_of_turn: true,
        },
    );
}
#[test]
fn cr_113_7a_counter_loyalty_even_after_the_last_counter_was_spent() {
    for loyalty in [1, 3] {
        let (mut s, pw) = scene(WALKER, loyalty);
        let text = rules_text(s.st.card_def(s.find(B, Hand, "Test Field Verdict").unwrap()))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("counter target loyalty ability of a planeswalker"),
            "{text}"
        );
        s.activate("Test Pool Guide").pay().pass();
        assert_eq!(s.st.objects.contains_key(&pw), loyalty > 1);
        let ability = s.st.stack.last().unwrap().id;
        s.cast("Test Field Verdict");
        assert!(s.options().contains(&OptionDesc::Mode { index: 0 }));
        s.respond(Response::Pick(vec![0, 1])).target_object(ability);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.player(A).life, 20);
            assert_eq!(g.st.player(B).life, 22);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_606_2_nonloyalty_activations_and_nonplaneswalkers_do_not_qualify() {
    for ordinary in [true, false] {
        let walker = if ordinary {
            WALKER
                .replace("SubCounter<1/LOYALTY> | Planeswalker$ True", "0")
                .replace("[−1]", "{0}")
        } else {
            WALKER.to_string()
        };
        let (mut s, pw) = scene(&walker, 3);
        s.activate("Test Pool Guide").pay();
        if !ordinary {
            remove_type(&mut s, pw);
        }
        s.pass().cast("Test Field Verdict");
        assert!(!s.options().contains(&OptionDesc::Mode { index: 0 }));
    }
}

#[test]
fn cr_608_2b_type_checked_again_and_a_lone_illegal_target_stops_both_modes() {
    let (mut s, pw) = scene(WALKER, 3);
    s.activate("Test Pool Guide").pay().pass();
    let ability = s.st.stack.last().unwrap().id;
    s.cast("Test Field Verdict")
        .respond(Response::Pick(vec![0, 1]))
        .target_object(ability);
    remove_type(&mut s, pw);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 25);
    assert_eq!(s.st.player(B).life, 20);
}

#[test]
fn require_printed_loyalty_qualifier_and_the_activated_ability_filter() {
    for (a, b) in [
        ("loyalty ability", "activated ability"),
        ("Activated", "Triggered"),
        ("ValidTgts$ Planeswalker", "ValidTgts$ Artifact"),
        ("Activated", "Activated | DestroyPermanent$ True"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}
