//! D-893. Choose from a list of counter kinds on one permanent.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOOK: &str = "Name:Test Second Chance\nManaCost:0\nTypes:Enchantment Saga\n\
 K:Chapter:2:Find,Gift\n\
 SVar:Find:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn,Planeswalker.YouOwn | RememberChanged$ True | SubAbility$ Pick\n\
 SVar:Pick:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1,LOYALTY | CounterNum$ 1 | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const BEAR: &str = "Name:Test Sun Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const SAGE: &str = "Name:Test Purple Sage\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | LifeAmount$ 1 | Planeswalker$ True | SpellDescription$ Text.\nOracle:Text.";
const PATCH: &str = "Name:Test Cloud Patch\nManaCost:0\nTypes:Instant\n\
 A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ Flying,Lifelink,P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHIME: &str = "Name:Test Sky Chime\nManaCost:0\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ T | Defined$ Self | CounterType$ P1P1,CHARGE | SpellDescription$ Text.\nOracle:Text.";
const RUST: &str = "Name:Test Quiet Now\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOOK, BEAR, SAGE, PATCH, CHIME, RUST], &[]),
        893,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Second Chance", "Test Cloud Patch", "Test Quiet Now"],
    );
    sc
}

#[test]
fn choose_after_returning_the_permanent_even_when_it_has_other_counters() {
    for name in ["Test Sun Bear", "Test Purple Sage"] {
        let mut sc = scene();
        let old = sc.card(A, Graveyard, name);
        let mut s = Script::new(sc.build());
        let book = s.find(A, Hand, "Test Second Chance").unwrap();
        let text = rules_text(s.st.card_def(book)).join(" ").to_lowercase();
        assert!(
            text.contains("loyalty counter")
                && text.contains("+1/+1 counter")
                && text.contains(" or "),
            "{text}"
        );
        s.cast("Test Second Chance")
            .pass_all()
            .target_object(old)
            .pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        assert_ne!(id, old);
        assert_eq!(s.kind(), ChoiceKind::ChooseCounter);
        assert_eq!(s.options().len(), 2);
        let base = if name == "Test Purple Sage" { 3 } else { 0 };
        assert_eq!(s.st.object(id).counters_of(C::LOYALTY), base);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for (g, kind) in [(&mut s, C::LOYALTY), (&mut saved, C::PlusOne)] {
            g.pick("choose listed kind", |_, o| {
                *o == OptionDesc::ExistingCounter {
                    target: Target::Object(id),
                    kind,
                }
            });
            assert_eq!(
                g.st.object(id).counters_of(C::PlusOne),
                u32::from(kind == C::PlusOne)
            );
            assert_eq!(
                g.st.object(id).counters_of(C::LOYALTY),
                base + u32::from(kind == C::LOYALTY)
            );
        }
    }
}

#[test]
fn the_spell_controller_selects_one_keyword_on_an_opposing_permanent() {
    let mut sc = scene();
    let bear = sc.card(B, Battlefield, "Test Sun Bear");
    sc.counters(bear, C::CHARGE, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Patch").target_object(bear).pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCounter));
    assert_eq!(s.options().len(), 3);
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::ExistingCounter {
            kind: C::CHARGE,
            ..
        }
    )));
    s.pick("flying",|_,o|matches!(o,OptionDesc::ExistingCounter{kind,..} if kind.keyword()==Some(Keyword::Flying)));
    assert!(chars(&s.st, bear).has(Keyword::Flying));
    assert!(!chars(&s.st, bear).has(Keyword::Lifelink));
    assert_eq!(s.st.object(bear).counters_of(C::PlusOne), 0);
}

#[test]
fn a_missing_source_does_not_ask_for_a_counter() {
    let mut sc = scene();
    let chime = sc.card(A, Battlefield, "Test Sky Chime");
    let mut s = Script::new(sc.build());
    s.activate("Test Sky Chime")
        .pay()
        .cast("Test Quiet Now")
        .target_object(chime)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_multiple_targets_duplicate_kinds_and_wrong_counter_counts() {
    for bad in [
        PATCH.replace("CounterNum$ 1", "CounterNum$ 2"),
        PATCH.replace("Flying,Lifelink", "Flying,Flying"),
        PATCH.replace("Flying,Lifelink", "Any"),
        PATCH.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        PATCH.replace("CounterType$", "UniqueType$ True | CounterType$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
