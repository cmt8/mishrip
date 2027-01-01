//! D-1854. CR 608.2c, 611.2c. A fixed set loses all abilities before destruction.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAVE: &str = "Name:Test Glass Wave\nManaCost:X G\nTypes:Sorcery\n\
A:SP$ PumpAll | ValidCards$ Creature.cmcLEX | RememberPumped$ True | StackDescription$ None | SubAbility$ Strip\n\
SVar:Strip:DB$ AnimateAll | ValidCards$ Card.IsRemembered | RemoveAllAbilities$ True | SubAbility$ Break | SpellDescription$ Text.\n\
SVar:Break:DB$ DestroyAll | ValidCards$ Card.IsRemembered | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nOracle:Text.";
const SMALL: &str = "Name:Test Glass Beetle\nManaCost:1\nTypes:Creature Insect\nPT:2/2\nK:Indestructible\nK:Hexproof\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const BIG: &str =
    "Name:Test Glass Spider\nManaCost:2\nTypes:Creature Spider\nPT:3/3\nK:Reach\nOracle:Reach";
const FREE: &str =
    "Name:Test Glass Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nK:Flying\nOracle:Flying";
const RELIC: &str =
    "Name:Test Glass Lens\nManaCost:0\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";

fn scene(wave: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[wave, SMALL, BIG, FREE, RELIC], &[]),
        1854,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc.card(A, Hand, "Test Glass Wave");
    sc
}

#[test]
fn x_is_inclusive_and_the_affected_group_is_nontargeted() {
    let mut sc = scene(WAVE);
    sc.card(A, Battlefield, "Test Glass Beetle");
    sc.card(B, Battlefield, "Test Glass Beetle");
    let spider = sc.card(B, Battlefield, "Test Glass Spider");
    let lens = sc.card(B, Battlefield, "Test Glass Lens");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Glass Wave").unwrap())).join(" ");
    assert!(text.contains("creature with mana value X or less loses all abilities until end of turn. Destroy those creatures"),"{text}");
    s.cast("Test Glass Wave").x(1).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        for p in [A, B] {
            assert!(g.find(p, Graveyard, "Test Glass Beetle").is_some());
        }
        assert!(
            g.st.stack.is_empty(),
            "no dies trigger survives the removal"
        );
        assert!(chars(&g.st, spider).has(Keyword::Reach));
        assert!(chars(&g.st, lens).has(Keyword::Indestructible));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn zero_keeps_costlier_creatures_intact_and_destroy_replacements_still_work() {
    let mut sc = scene(WAVE);
    let small = sc.card(A, Battlefield, "Test Glass Beetle");
    sc.card(A, Battlefield, "Test Glass Moth");
    let moth = sc.card(B, Battlefield, "Test Glass Moth");
    sc.counters(moth, CounterKind::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Wave").x(0).pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Glass Moth").is_some());
    assert!(chars(&s.st, small).has(Keyword::Indestructible));
    assert!(!chars(&s.st, moth).has(Keyword::Flying));
    assert_eq!(s.st.object(moth).counters_of(CounterKind::SHIELD), 0);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(chars(&s.st, moth).has(Keyword::Flying));
}

#[test]
fn fixed_mana_value_and_rejected_near_misses() {
    let fixed = WAVE
        .replace("X G", "G")
        .replace("cmcLEX", "cmcLE1")
        .replace("SVar:X:Count$xPaid\n", "");
    let mut sc = scene(&fixed);
    sc.card(A, Battlefield, "Test Glass Beetle");
    sc.card(B, Battlefield, "Test Glass Spider");
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Wave").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Glass Beetle").is_some());
    assert!(s.find(B, Battlefield, "Test Glass Spider").is_some());
    for bad in [
        WAVE.replace("X G", "G"),
        WAVE.replace("Count$xPaid", "Count$YourLifeTotal"),
        WAVE.replace("cmcLE", "cmcLT"),
        WAVE.replace("RememberPumped$ True", "RememberPumped$ False"),
        WAVE.replace("RemoveAllAbilities$ True", "RemoveAllAbilities$ False"),
        WAVE.replace(
            "DestroyAll | ValidCards$ Card.IsRemembered",
            "DestroyAll | ValidCards$ Creature",
        ),
        WAVE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
