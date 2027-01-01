//! D-2304. CR 702.100b. See docs/rules-notes/d2304-evolved.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MOTH: &str = "Test Fog Moth";
const WING: &str = "Name:Test Fog Moth
ManaCost:0
Types:Creature Insect
PT:1/1
K:Evolve
T:Mode$ Evolved | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.
SVar:Echo:DB$ CopyPermanent | Defined$ Self
Oracle:Evolve";
const LEAD: &str = "Name:Test Fog Elk\nManaCost:0\nTypes:Creature Elk\nPT:2/3\nOracle:";
const LOCK: &str = "Name:Test Fog Ice\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Fog Lens\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Each | Description$ Text.\n\
 SVar:Each:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const GIFT: &str = "Name:Test Fog Gift\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHECK: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | Condition$ Evolve | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\nSVar:Gift:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[source, LEAD, LOCK, DOUBLE, GIFT], &[]),
        2304,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Fog Elk", "Test Fog Gift"]);
    sc
}
#[test]
fn only_a_successful_evolution_copies_once_even_after_doubling() {
    for (modifier, amount) in [
        (None, 1),
        (Some("Test Fog Lens"), 2),
        (Some("Test Fog Ice"), 0),
    ] {
        let mut sc = scene(WING);
        let id = sc.card(A, Battlefield, MOTH);
        if let Some(modifier) = modifier {
            sc.card(A, Battlefield, modifier);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("this creature evolves"), "{text}");
        s.cast("Test Fog Elk").pay().pass_all().pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), amount);
        assert_eq!(s.st.stack.len(), usize::from(amount > 0));
        if amount == 0 {
            continue;
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.st.stack.is_empty());
            let tokens: Vec<_> =
                g.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&n| g.st.object(n).is_token)
                    .collect();
            assert_eq!(tokens.len(), 1);
            assert_eq!(g.st.object(tokens[0]).counters_of(CounterKind::PlusOne), 0);
            assert_eq!(chars(&g.st, tokens[0]).power, Some(1));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn unrelated_counters_and_the_same_size_comparison_are_not_evolution() {
    for keyword in [true, false] {
        let source = if keyword {
            WING.to_owned()
        } else {
            WING.replace("K:Evolve", CHECK)
                .replace("Oracle:Evolve", "Oracle:Text.")
        };
        let mut sc = scene(&source);
        let id = sc.card(A, Battlefield, MOTH);
        let mut s = Script::new(sc.build());
        if keyword {
            s.cast("Test Fog Gift").target_object(id).pay().pass_all();
        } else {
            s.cast("Test Fog Elk").pay().pass_all().pass_all();
        }
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn only_other_marked_creatures_receive_the_followup() {
    let source=WING.replace("CopyPermanent | Defined$ Self", "PutCounterAll | ValidCards$ Creature.YouCtrl+counters_GE1_P1P1+StrictlyOther | CounterType$ P1P1 | CounterNum$ 1");
    let mut sc = scene(&source);
    let id = sc.card(A, Battlefield, MOTH);
    let other = sc.card(A, Battlefield, "Test Fog Elk");
    let mut s = Script::new(sc.build());
    s.cast("Test Fog Gift")
        .target_object(other)
        .pay()
        .pass_all();
    s.cast("Test Fog Elk")
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(s.st.object(other).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&n| s.st.object(n).counters_of(CounterKind::PlusOne) == 0)
            .count(),
        1
    );
}
#[test]
fn unmodeled_observers_stay_blocked() {
    for bad in [
        WING.replace("Card.Self", "Creature.YouCtrl"),
        WING.replace("Battlefield", "Graveyard"),
        WING.replace("Card.Self", "Card.Self | ValidCounterType$ P1P1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
