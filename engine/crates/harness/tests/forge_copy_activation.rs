//! D-599. See docs/rules-notes/d599-copy-activation.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, mana::ManaType, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Echo Glass";
const GLASS: &str = "Name:Test Echo Glass\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Mirror | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Mirror:AB$ CopySpellAbility | Cost$ 2 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
 Oracle:Whenever you activate an ability, if it isn't a mana ability, you may pay {2}. If you do, copy that ability. You may choose new targets for the copy.";
const BELL: &str = "Name:Test Brass Bell\nManaCost:2\nTypes:Artifact\nA:AB$ LoseLife | Cost$ T | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Test Brass Bell";
const COUNTER: &str = "Name:Test Quiet Mist\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target activated ability.";
const GIFT: &str = "Name:Test Copper Gift\nManaCost:0\nTypes:Artifact\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn scene(bell: &str, glass: &str, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[bell, glass, COUNTER, GIFT], &[]),
        599,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    let ours = sc.card(A, Battlefield, BODY);
    if bell.contains("SubCounter") {
        sc.counters(ours, CounterKind::CHARGE, 1);
    }
    sc.card(B, Battlefield, BODY);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(A, Hand, &["Test Quiet Mist", "Test Copper Gift"]);
    sc
}
fn pay(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.who(), A);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
}
#[test]
fn the_copy_can_change_targets_and_does_not_trigger_another_offer() {
    for cost in ["T", "Sac<1/CARDNAME>", "T SubCounter<1/CHARGE>"] {
        let mut s = Script::new(
            scene(&BELL.replace("Cost$ T", &format!("Cost$ {cost}")), GLASS, 2).build(),
        );
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("activate an ability")
                && text.contains("you may pay {2}")
                && text.contains("copy that ability"),
            "{text}"
        );
        s.activate(BODY).target_player(B).pay();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack[1].subject, Some(s.st.stack[0].id));
        s.pass_all();
        assert!(player_view(&s.st, C).decision.is_none());
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            pay(g);
            g.target_player(C);
            assert_eq!(g.st.stack.len(), 2);
            g.pass_all();
            assert_eq!((g.st.player(B).life, g.st.player(C).life), (40, 38));
            g.pass_all();
            assert_eq!(g.st.player(B).life, 38);
            assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_countered_activation_is_copied_with_its_last_known_targets() {
    let mut s = Script::new(scene(BELL, GLASS, 2).build());
    s.activate(BODY).target_player(B).pay();
    let ability = s.st.stack[0].id;
    s.cast("Test Quiet Mist")
        .target_object(ability)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack_object(ability).is_none());
    pay(&mut s);
    // CR 608.2h. The copy instruction does not target the ability.
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_player(C).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (40, 38));
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
}
#[test]
fn a_declined_or_unaffordable_payment_leaves_the_original_alone() {
    for mana in [1, 2] {
        let mut s = Script::new(scene(BELL, GLASS, mana).build());
        s.activate(BODY).target_player(B).pay().pass_all();
        if mana == 2 {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(B).life, 38);
    }
}
#[test]
fn no_trigger_for_mana_spells_triggers_an_opponent_or_a_source_lost_during_activation() {
    let glass=GLASS.replace("Types:Artifact","Types:Artifact\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.");
    let mut s = Script::new(scene(BELL, &glass, 4).build());
    s.tap("Forest", ManaType::Green);
    assert!(s.st.stack.is_empty());
    s.cast("Test Copper Gift").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().activate(BODY).target_player(A).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().activate(NAME).pay();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unknown_ability_types_payers_and_copy_choices() {
    for bad in [
        GLASS.replace("SpellAbility.!ManaAbility", "SpellAbility.ManaAbility"),
        GLASS.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        GLASS.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        GLASS.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        GLASS.replace("Cost$ 2", "Cost$ X"),
        GLASS.replace("Cost$ 2", "Cost$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
