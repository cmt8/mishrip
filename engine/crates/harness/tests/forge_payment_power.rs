//! D-600. See docs/rules-notes/d600-payment-power.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Clock Moth";
const MOTH: &str = "Name:Test Clock Moth\nManaCost:3\nTypes:Artifact Creature Insect\nPT:1/3\n\
 S:Mode$ CastWithFlash | ValidCard$ Artifact,Card.Colorless | ValidSA$ Spell | Caster$ You | Description$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidSA$ Spell.ManaSpent GTX | Execute$ Grow | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | TriggerDescription$ Whenever you cast a spell, if the amount of mana spent to cast that spell is greater than CARDNAME's power, put a +1/+1 counter on it.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\n\
 SVar:X:Count$CardPower\n\
 Oracle:You may cast colorless spells and artifact spells as though they had flash.\\nWhenever you cast a spell, if the amount of mana spent to cast that spell is greater than Test Clock Moth's power, put a +1/+1 counter on Test Clock Moth.";
const PLAY: &str = "Test Brief Road";
const SPELL: &str = "Name:Test Brief Road\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TOOL: &str = "Name:Test Emerald Tool\nManaCost:G\nTypes:Artifact\nOracle:";
const BEAST: &str = "Name:Test Emerald Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const FREE: &str = "Name:Test Small Road\nManaCost:0\nTypes:Artifact\nOracle:";
const PUMP: &str = "Name:Test Sudden Growth\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Roadblock\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const REDUCE: &str = "Name:Test Cheap Road\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Sorcery | Activator$ You | Amount$ 1\nOracle:Text.";
fn scene(moth: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[moth, SPELL, TOOL, BEAST, FREE, PUMP, STOP, REDUCE], &[]),
        600,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &[NAME, "Forest", "Forest", "Forest"]);
    sc.cards(
        A,
        Hand,
        &[
            PLAY,
            "Test Emerald Tool",
            "Test Emerald Bear",
            "Test Small Road",
        ],
    );
    sc.cards(B, Hand, &["Test Roadblock", "Test Sudden Growth"]);
    sc
}
#[test]
fn actual_payment_stays_fixed_but_current_power_is_checked_twice() {
    for (discount, pump, counter, expected) in [
        (true, false, false, 0),
        (false, true, false, 0),
        (false, false, true, 1),
        (false, false, false, 1),
    ] {
        let mut sc = scene(MOTH);
        if discount {
            sc.card(A, Battlefield, "Test Cheap Road");
        }
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("amount of mana spent")
                && text.contains("greater than")
                && text.contains("power"),
            "{text}"
        );
        s.cast(PLAY).pay();
        assert_eq!(s.st.stack.len(), if discount { 1 } else { 2 });
        if !discount {
            assert_eq!(s.st.stack[1].facts.spell_payment.total(), 2);
        }
        if pump {
            s.pass()
                .cast("Test Sudden Growth")
                .target_object(id)
                .pass_all();
        }
        if counter {
            s.pass().cast("Test Roadblock").target(PLAY).pass_all();
        }
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), expected);
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn zero_is_greater_than_negative_power() {
    let mut s = Script::new(scene(&MOTH.replace("PT:1/3", "PT:-1/3")).build());
    s.cast("Test Small Road").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn the_timing_rule_accepts_either_quality() {
    let mut sc = scene(MOTH);
    sc.turn(B, Step::End);
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(s.can_cast(PLAY));
    assert!(s.can_cast("Test Emerald Tool"));
    assert!(!s.can_cast("Test Emerald Bear"));
    s.cast(PLAY).pay();
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn reject_different_comparisons_and_nonspell_permissions() {
    for bad in [
        MOTH.replace("Count$CardPower", "Count$CardToughness"),
        MOTH.replace("Spell.ManaSpent GTX", "Spell.ManaSpent GEX"),
        MOTH.replace("ValidSA$ Spell |", "ValidSA$ Activated |"),
        MOTH.replace("Card.Colorless", "Card.Colorless+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
