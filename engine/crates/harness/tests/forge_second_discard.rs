//! D-1579. See docs/rules-notes/d1579-second-discard.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Frost Call\nManaCost:4 U\nTypes:Instant\n\
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ Discard<1/Island> Discard<1/Card.Other> | Description$ Text.\n\
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WISP: &str = "Name:Test Frost Wisp\nManaCost:2\nTypes:Creature Spirit\nPT:1/1\nA:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ R | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const COAST: &str =
    "Name:Test Silver Coast\nManaCost:no cost\nTypes:Land Island Mountain\nOracle:Text.";
fn scene(card: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, WISP, COAST], &[]),
        1579,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let spell = sc.card(A, Hand, "Test Frost Call");
    (sc, spell)
}
fn discard(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: id })
        .keep_graveyard_order();
}
#[test]
fn reserve_another_distinct_card_and_exclude_the_spell_itself() {
    for hand in [
        vec![],
        vec!["Island"],
        vec!["Forest", "Forest"],
        vec!["Test Silver Coast", "Forest"],
    ] {
        let (mut sc, _) = scene(CALL);
        sc.cards(A, Hand, &hand);
        let s = Script::new(sc.build());
        assert_eq!(
            s.can_cast_with("Test Frost Call"),
            hand.contains(&"Test Silver Coast")
        );
    }
}
#[test]
fn two_matching_cards_can_pay_and_the_first_pick_stays_private() {
    let (mut sc, spell) = scene(CALL);
    let typed = sc.card(A, Hand, "Test Silver Coast");
    let other = sc.card(A, Hand, "Island");
    let spare = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("an Island card and another card"), "{text}");
    s.cast_with("Test Frost Call");
    assert_eq!(
        s.options(),
        [typed, other].map(|card| OptionDesc::Card { card })
    );
    discard(&mut s, typed);
    assert_eq!(
        s.options(),
        [other, spare].map(|card| OptionDesc::Card { card })
    );
    assert!(player_view(&s.st, B).public_choices.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        discard(g, other);
        assert_eq!(
            g.count(|e| matches!(e, Event::Discarded { player: A, .. })),
            2
        );
        assert_eq!(g.st.zones.hands[A.index()], [spare]);
        assert!(g.find(A, Graveyard, "Test Silver Coast").is_some());
        assert!(g.find(A, Graveyard, "Island").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 22);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_mana_ability_must_leave_both_cards_in_hand() {
    let spell = CALL.replace("Cost$ Discard", "Cost$ R Discard");
    for spare in [false, true] {
        let (mut sc, _) = scene(&spell);
        let land = sc.card(A, Hand, "Island");
        let mana = sc.card(A, Hand, "Test Frost Wisp");
        let extra = spare.then(|| sc.card(A, Hand, "Forest"));
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Frost Call"), spare);
        if let Some(card) = extra {
            s.cast_with("Test Frost Call");
            s.pick(
                "mana",
                |_, o| matches!(o,OptionDesc::ExileForMana{source,..} if *source==mana),
            )
            .pay();
            discard(&mut s, land);
            discard(&mut s, card);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 22);
            assert!(s.find(A, Exile, "Test Frost Wisp").is_some());
        }
    }
}
#[test]
fn malformed_combinations_are_rejected() {
    for bad in [
        CALL.replace("1/Card.Other", "2/Card.Other"),
        CALL.replace("1/Card.Other", "1/Card.Other+Blue"),
        CALL.replace("1/Island", "1/Random"),
        CALL.replace("1/Island", "2/Island"),
        CALL.replace("1/Card.Other>", "1/Card.Other> Discard<1/Card.Other>"),
        CALL.replace("Discard<1/Island> ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
