//! D-2174. See docs/rules-notes/d2174-copy-tapped-model.md.
use card_model::{AbilityDef, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MASK: &str = "Name:Test Frost Mask\nManaCost:2\nTypes:Creature Shapeshifter\nPT:2/2\nK:Vigilance\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Rest\n\
SVar:Rest:DB$ Tap | ValidTgts$ Creature.OppCtrl | SubAbility$ Become\n\
SVar:Become:DB$ Clone | Defined$ Targeted | GainThisAbility$ True | AddSVars$ Grow,Rest,Become | NewName$ Test Frost Mask | AddKeywords$ Vigilance | Optional$ True\nOracle:Vigilance\\nTap target creature an opponent controls. Then you may have this creature copy it.";
const FOX: &str =
    "Name:Test Frost Wolf\nManaCost:3\nTypes:Creature Wolf\nPT:4/3\nK:Trample\nOracle:Trample";
const COPY: &str = "Name:Test Cold Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Winter Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn begin() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, FOX, COPY, REMOVE], &[]),
        2174,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    let mask = sc.card(A, Battlefield, "Test Frost Mask");
    let fox = sc.card(B, Battlefield, "Test Frost Wolf");
    sc.counters(fox, CounterKind::PlusOne, 3);
    sc.cards(A, Hand, &["Test Cold Mirror", "Test Winter Wind"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(mask)).join(" ");
    assert!(
        words.contains("its name is Test Frost Mask")
            && words.contains("it has this ability")
            && words.contains("vigilance"),
        "{words}"
    );
    s.pass_all().target_object(fox);
    (s, mask, fox)
}
#[test]
fn cr_707_9a_only_copying_is_optional_and_the_whole_trigger_is_copiable() {
    for accept in [true, false] {
        let (mut s, mask, fox) = begin();
        s.pass_all();
        assert!(s.st.object(fox).tapped);
        assert_eq!(s.st.object(mask).counters_of(CounterKind::PlusOne), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("copy", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            g.cast("Test Cold Mirror").target_object(mask).pass_all();
            let copy = *g.st.zones.battlefield.last().unwrap();
            assert!(g.st.object(copy).is_token);
            for (id, n) in [(mask, 1), (copy, 0)] {
                let c = chars(&g.st, id);
                assert_eq!(c.name, "Test Frost Mask");
                assert_eq!(c.has_subtype("Wolf"), accept);
                assert_eq!(c.has(Keyword::Trample), accept);
                assert!(c.has(Keyword::Vigilance));
                assert_eq!(c.power, Some(if accept { 4 + n } else { 2 + n }));
                assert!(!g.st.object(id).tapped);
                assert_eq!(
                    c.abilities
                        .iter()
                        .filter(|&&a| matches!(
                            g.st.catalog.ability(a),
                            AbilityDef::Triggered { .. }
                        ))
                        .count(),
                    1
                );
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2b_an_illegal_target_prevents_even_the_first_counter() {
    let (mut s, mask, fox) = begin();
    s.cast("Test Winter Wind")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(mask).counters_of(CounterKind::PlusOne), 0);
    assert!(!chars(&s.st, mask).has_subtype("Wolf"));
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_disconnected_or_extra_clone_instructions() {
    for bad in [
        MASK.replace("Grow,Rest,Become", "Grow,Rest,Other"),
        MASK.replace("Grow,Rest,Become", "Rest,Become,Grow"),
        MASK.replace("GainThisAbility$ True", "GainThisAbility$ False"),
        MASK.replace("Optional$ True", "Optional$ True | SubAbility$ Extra"),
        MASK.replace("NewName$ Test Frost Mask", "NewName$ Test Wrong Name"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
