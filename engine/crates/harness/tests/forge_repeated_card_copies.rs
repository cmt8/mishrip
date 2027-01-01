//! D-1214. See docs/rules-notes/d1214-repeated-card-copies.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Crystal Choir";
const CHIME: &str = "Test Bright Chime";
const CHOIR: &str = "Name:Test Crystal Choir\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Instant,Sorcery | RememberChanged$ True | SubAbility$ Repeat | SpellDescription$ Text.\n\
 SVar:Repeat:DB$ Play | Defined$ Remembered | Controller$ You | Amount$ 3 | CopyCard$ True | ValidSA$ Spell | WithoutManaCost$ True | AllowRepeats$ True | Optional$ True | SubAbility$ Out\n\
 SVar:Out:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | Defined$ Self | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const GIFT: &str = "Name:Test Bright Chime\nManaCost:8 W\nTypes:Sorcery\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Target player gains 2 life.";
const REMOVE: &str = "Name:Test Break Note\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup(gift: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CHOIR, gift, REMOVE], &[]),
        1214,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, HOST);
    sc.card(A, Graveyard, "Forest");
    sc.card(A, Exile, CHIME);
    sc
}

#[test]
fn cr_707_12a_cast_zero_to_three_copies_with_independent_targets() {
    for n in 0..=3 {
        let mut sc = setup(GIFT);
        let target = sc.card(B, Graveyard, CHIME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, HOST).unwrap())).join(" ");
        assert!(
            text.contains("copy that card three times") && text.contains("without paying"),
            "{text}"
        );
        s.cast(HOST);
        assert_eq!(s.options().len(), 1);
        s.target_object(target).pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::CopiedInExile { player: A, .. })),
            3
        );
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
        for i in 0..n {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            assert_eq!(s.options().len(), 3 - i);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pick(
                "cast a copy",
                |s, o| matches!(o,OptionDesc::Card{card} if s.st.object(*card).spell_copy),
            )
            .target_player(if i == 1 { B } else { A });
        }
        if n < 3 {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), n);
        assert!(s.find(B, Exile, CHIME).is_some());
        assert!(s.find(A, Exile, HOST).is_some());
        assert_eq!(s.st.zones.exile.len(), 3);
        assert_eq!(
            s.count(|e| matches!(e, Event::SpellCast { player: A, .. })),
            n + 1
        );
        assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
        for _ in 0..n {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, [20, 22, 22, 24][n]);
        assert_eq!(s.st.player(B).life, [20, 20, 22, 22][n]);
        assert!(s.st.objects.values().all(|o| !o.spell_copy));
        s.st.check_invariants().unwrap();
    }
}

#[test]
fn cr_608_2b_a_missing_target_prevents_the_entire_sequence() {
    let mut sc = setup(GIFT);
    let target = sc.card(A, Graveyard, CHIME);
    sc.card(A, Hand, "Test Break Note");
    let mut s = Script::new(sc.build());
    s.cast(HOST)
        .target_object(target)
        .cast("Test Break Note")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, HOST).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 0);
}

#[test]
fn cr_118_9d_copies_still_require_additional_costs() {
    let mut sc = setup(&GIFT.replace("LifeAmount$ 2", "Cost$ 8 W Discard<1/Card> | LifeAmount$ 2"));
    let target = sc.card(A, Graveyard, CHIME);
    let mut s = Script::new(sc.build());
    s.cast(HOST).target_object(target).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 3);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
    assert!(s.st.stack.is_empty());
    assert!(s.st.objects.values().all(|o| !o.spell_copy));
    assert!(s.find(A, Exile, HOST).is_some());
}

#[test]
fn reject_incomplete_or_different_repeat_sequences() {
    for bad in [
        CHOIR.replace(" | AllowRepeats$ True", ""),
        CHOIR.replace("AllowRepeats$ True", "AllowRepeats$ False"),
        CHOIR.replace("Amount$ 3", "Amount$ X"),
        CHOIR.replace("Amount$ 3", "Amount$ 0"),
        CHOIR.replace("Controller$ You", "Controller$ Opponent"),
        CHOIR.replace("Origin$ Stack", "Origin$ Hand"),
        CHOIR.replace("Optional$ True", "Optional$ False"),
        CHOIR.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        CHOIR.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
