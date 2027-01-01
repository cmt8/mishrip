//! D-1312. CR 702.133. Discard independently of mana and exile on leaving the stack.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType::Black,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Late Recall";
const CALL: &str = "Name:Test Late Recall\nManaCost:0\nTypes:Sorcery\nK:Jump-start\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Jump-start";
const MOTH: &str = "Name:Test Wax Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const DENY: &str = "Name:Test Counter Gust\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const MANA: &str = "Name:Test Ink Jar\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ Discard<1/Card> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
fn scene(call: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[call, MOTH, DENY, MANA], &[]),
        1312,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn offered(s: &Script, id: ObjectId, priced: bool) -> bool {
    s.has(|_,o|matches!(o,OptionDesc::CastJumpStart{card,alt,..}if *card==id && alt.is_some()==priced))
}
fn start(s: &mut Script, id: ObjectId, priced: bool) {
    s.pick("jump-start",|_,o|matches!(o,OptionDesc::CastJumpStart{card,alt,..}if *card==id && alt.is_some()==priced));
}
fn discard(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: id })
        .keep_graveyard_order();
}
#[test]
fn ordinary_cast_is_separate_from_the_graveyard_permission() {
    let mut sc = scene(CALL);
    let old = sc.card(A, Hand, NAME);
    let moth = sc.card(A, Hand, "Test Wax Moth");
    let other = sc.card(B, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    assert!(!offered(&s, old, false));
    assert!(!offered(&s, other, false));
    assert!(
        rules_text(s.st.card_def(old))
            .join(" ")
            .contains("Jump-start")
    );
    s.cast(NAME).pass_all();
    let id = s.find(A, Graveyard, NAME).unwrap();
    start(&mut s, id, false);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        discard(g, moth);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 44);
        assert!(g.find(A, Exile, NAME).is_some());
        assert!(g.find(A, Graveyard, "Test Wax Moth").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn replacement_applies_to_a_counter_that_would_return_the_spell() {
    let mut sc = scene(CALL);
    let id = sc.card(A, Graveyard, NAME);
    let card = sc.card(A, Hand, "Island");
    sc.card(B, Hand, "Test Counter Gust");
    let mut s = Script::new(sc.build());
    start(&mut s, id, false);
    discard(&mut s, card);
    let spell = s.find(A, Stack, NAME).unwrap();
    s.pass()
        .cast("Test Counter Gust")
        .target_object(spell)
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn independent_retrace_and_flashback_do_not_add_a_second_discard() {
    let text = CALL.replace("K:Jump-start", "K:Jump-start\nK:Retrace\nK:Flashback:0");
    for land in [true, false] {
        let mut sc = scene(&text);
        let id = sc.card(A, Graveyard, NAME);
        if land {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id, false), land);
        if land {
            s.pick("retrace", |_, o| {
                matches!(o, OptionDesc::CastRetrace { .. })
            });
            s.pick("land", |_, o| matches!(o, OptionDesc::Card { .. }))
                .pass_all();
            assert!(s.find(A, Graveyard, NAME).is_some());
        } else {
            s.cast_with(NAME).pass_all();
            assert!(s.find(A, Exile, NAME).is_some());
        }
    }
}
#[test]
fn compatible_alternative_cost_does_not_waive_the_discard() {
    let text=CALL.replace("ManaCost:0","ManaCost:2 B").replace("K:Jump-start","K:Jump-start\nS:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.");
    for spare in [true, false] {
        let mut sc = scene(&text);
        let id = sc.card(A, Graveyard, NAME);
        let card = spare.then(|| sc.card(A, Hand, "Test Wax Moth"));
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id, true), spare);
        assert!(!offered(&s, id, false));
        if let Some(card) = card {
            start(&mut s, id, true);
            discard(&mut s, card);
            s.pass_all();
            assert!(s.find(A, Exile, NAME).is_some());
        }
    }
}
#[test]
fn three_distinct_cards_for_activating_mana_and_paying_both_discards() {
    let text = CALL
        .replace("ManaCost:0", "ManaCost:B")
        .replace("LifeAmount$ 2", "Cost$ B Discard<1/Card> | LifeAmount$ 2");
    for n in 0..=3 {
        let mut sc = scene(&text);
        let id = sc.card(A, Graveyard, NAME);
        sc.card(A, Battlefield, "Test Ink Jar");
        let ids = sc.cards(A, Hand, &vec!["Test Wax Moth"; n]);
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id, false), n == 3);
        if n == 3 {
            start(&mut s, id, false);
            s.tap("Test Ink Jar", Black);
            discard(&mut s, ids[0]);
            s.pay();
            discard(&mut s, ids[1]);
            assert_eq!(s.options().len(), 1);
            discard(&mut s, ids[2]);
            s.pass_all();
            assert!(s.find(A, Exile, NAME).is_some());
            assert!(s.st.zones.hands[A.index()].is_empty());
        }
    }
}
#[test]
fn malformed_and_nonspell_forms_stay_blocked() {
    for bad in [
        CALL.replace("K:Jump-start", "K:Jump-start:0"),
        MOTH.replace("Oracle:", "K:Jump-start\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
