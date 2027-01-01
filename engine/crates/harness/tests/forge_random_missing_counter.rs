//! D-2151. See docs/rules-notes/d2151-random-missing-counter.md.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Coral Gull";
const GULL: &str = "Name:Test Coral Gull\nManaCost:2\nTypes:Creature Bird\nPT:1/3\nK:Flying\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Grow | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | UniqueType$ True | RandomType$ True | CounterType$ Vigilance,Flying,P1P1\nOracle:Flying\\nText.";
const BREAK: &str = "Name:Test Coral Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ADD: &str = "Name:Test Coral Feed\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Coral Shrink\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Coral Seal\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Coral Shoals\nManaCost:3\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Increase | Description$ Text.\n\
 SVar:Increase:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ More\nSVar:More:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn flying() -> C {
    C::of_keyword(Keyword::Flying).unwrap()
}
fn watch() -> C {
    C::of_keyword(Keyword::Vigilance).unwrap()
}
fn setup(seed: u64) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GULL, BREAK, ADD, TAKE, STOP, DOUBLE], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Coral Break", "Test Coral Feed", "Test Coral Shrink"],
    );
    (sc, id)
}
fn pending(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s
}
#[test]
fn choice_is_random_replayable_and_includes_an_inherent_keyword() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..=20 {
        let (mut sc, id) = setup(seed);
        sc.counters(id, C::CHARGE, 1);
        let mut s = pending(sc);
        assert!(chars(&s.st, id).has(Keyword::Flying));
        assert!(!chars(&s.st, id).has(Keyword::Vigilance));
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("at random") && text.contains("vigilance, flying and +1/+1"),
            "{text}"
        );
        let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut t] {
            game.pass_all();
            assert_eq!(game.kind(), ChoiceKind::Priority);
            assert!(game.st.stack.is_empty());
            let o = game.st.object(id);
            assert_eq!(o.counters_of(C::CHARGE), 1);
            let mut placed = 0;
            for kind in [flying(), watch(), C::PlusOne] {
                let n = o.counters_of(kind);
                placed += n;
                if n > 0 {
                    seen.insert(kind);
                }
            }
            assert_eq!(placed, 1);
            assert_eq!(
                chars(&game.st, id).has(Keyword::Vigilance),
                o.counters_of(watch()) > 0
            );
        }
        assert_eq!(s.st.state_hash(), t.st.state_hash());
    }
    assert_eq!(seen.len(), 3);
}
#[test]
fn cr_608_2h_use_counters_at_resolution_even_if_already_full_when_triggered() {
    for (response, before, after) in [
        (None, 2, 2),
        (Some("Test Coral Feed"), 0, 1),
        (Some("Test Coral Shrink"), 1, 1),
    ] {
        let (mut sc, id) = setup(2151);
        sc.counters(id, flying(), 2);
        sc.counters(id, watch(), 1);
        if before > 0 {
            sc.counters(id, C::PlusOne, before);
        }
        let mut s = pending(sc);
        if let Some(name) = response {
            s.cast(name).target_object(id).pass_all();
            assert_eq!(s.st.stack.len(), 1);
            assert_ne!(s.st.object(id).counters_of(C::PlusOne), before);
        }
        s.pass_all();
        let o = s.st.object(id);
        assert_eq!(o.counters_of(flying()), 2);
        assert_eq!(o.counters_of(watch()), 1);
        assert_eq!(o.counters_of(C::PlusOne), after);
    }
}
#[test]
fn cr_614_placement_can_be_modified_or_forbidden() {
    for (p, name, total) in [(A, "Test Coral Shoals", 2), (B, "Test Coral Seal", 0)] {
        let (mut sc, id) = setup(2151);
        sc.card(p, Battlefield, name);
        sc.counters(id, flying(), 1);
        sc.counters(id, watch(), 1);
        let mut s = pending(sc);
        s.pass_all();
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), total);
    }
}
#[test]
fn cr_400_7_no_counters_on_a_departed_source() {
    let (sc, id) = setup(2151);
    let mut s = pending(sc);
    s.cast("Test Coral Break")
        .target_object(id)
        .pass_all()
        .pass_all();
    let new = s.find(A, Graveyard, NAME).unwrap();
    assert_ne!(id, new);
    assert!(s.st.object(new).counters.is_empty());
}
#[test]
fn reject_unsupported_flags_repeated_kinds_and_different_recipients() {
    for bad in [
        GULL.replace("RandomType$ True | ", ""),
        GULL.replace("UniqueType$ True | ", ""),
        GULL.replace("UniqueType$ True", "UniqueType$ False"),
        GULL.replace("Vigilance,Flying", "Flying,Flying"),
        GULL.replace("PutCounter |", "PutCounter | CounterNum$ 2 |"),
        GULL.replace("PutCounter |", "PutCounter | ValidTgts$ Creature |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
