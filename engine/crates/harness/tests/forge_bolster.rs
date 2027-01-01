//! D-2021. Bolster compares current toughness, then chooses once.
use card_model::{CounterKind::PlusOne, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST:&str="Name:Test Ash Shield
ManaCost:3
Types:Creature Bear
PT:3/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+!token+Other | TriggerZones$ Battlefield | Execute$ Help | TriggerDescription$ Text.
SVar:Help:DB$ PutCounter | Bolster$ 2
Oracle:Text.";
const SPELL: &str = "Name:Test Ash Wind
ManaCost:0
Types:Sorcery
A:SP$ PutCounter | Bolster$ 3 | SpellDescription$ Text.
Oracle:Text.";
const ACTIVATION: &str = "Name:Test Ash Count
ManaCost:1
Types:Artifact
A:AB$ PutCounter | Cost$ T | Bolster$ X | SpellDescription$ Text.
SVar:X:Count$Valid Creature.YouCtrl+tapped
Oracle:Text.";
const BIRD: &str =
    "Name:Test Ash Swift\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Shroud\nOracle:Shroud";
const GIANT: &str = "Name:Test Ash Giant\nManaCost:0\nTypes:Creature Giant\nPT:8/3\nOracle:";
const CUB: &str = "Name:Test Ash Cub\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Ash Groves\nManaCost:2\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const LINK: &str = "Name:Test Ash Charge\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | Bolster$ 1 | RememberCards$ True | SubAbility$ Quick | SpellDescription$ Text.\nSVar:Quick:DB$ Pump | Defined$ Remembered | KW$ Haste | SubAbility$ End\nSVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn game() -> Scenario {
    let cards = [HOST, SPELL, ACTIVATION, BIRD, GIANT, CUB, DOUBLE, LINK];
    for card in cards {
        let blocked = forge_test_blockers(card);
        assert!(blocked.is_empty(), "{card} {blocked:?}");
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        2021,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn attack_power_and_shroud_do_not_break_a_tie_and_opponents_are_excluded() {
    let mut sc = game();
    sc.card(A, Battlefield, "Test Ash Shield");
    sc.card(A, Battlefield, "Test Ash Groves");
    sc.card(B, Battlefield, "Test Ash Cub");
    let bird = sc.card(A, Battlefield, "Test Ash Swift");
    sc.counters(bird, PlusOne, 1);
    sc.card(A, Hand, "Test Ash Giant");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Giant").pass_all();
    let giant = s.find(A, Battlefield, "Test Ash Giant").unwrap();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    for card in [bird, giant] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("bird", |_, o| *o == OptionDesc::Card { card: bird });
        assert_eq!(g.st.object(bird).counters_of(PlusOne), 5);
        assert_eq!(g.st.object(giant).counters_of(PlusOne), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn only_the_chosen_creature_is_remembered_even_if_counters_are_forbidden() {
    let mut sc = game();
    let cub = sc.card(A, Battlefield, "Test Ash Cub");
    let bird = sc.card(A, Battlefield, "Test Ash Swift");
    sc.card(A, Hand, "Test Ash Charge");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Charge").pass_all();
    assert!(chars(&s.st, cub).has(Keyword::Haste));
    assert!(!chars(&s.st, bird).has(Keyword::Haste));
    assert_eq!(s.st.object(bird).counters_of(PlusOne), 0);
    assert_eq!(s.st.object(cub).counters_of(PlusOne), 0);
}
#[test]
fn compare_toughness_at_resolution_and_allow_no_creatures() {
    for any in [true, false] {
        let mut sc = game();
        sc.cards(A, Hand, &["Test Ash Wind", "Test Ash Wind"]);
        if any {
            sc.cards(A, Battlefield, &["Test Ash Swift", "Test Ash Giant"]);
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Ash Wind").unwrap())).join(" ");
        assert!(
            words.contains("Bolster 3") && words.contains("least toughness"),
            "{words}"
        );
        s.cast("Test Ash Wind")
            .pass_all()
            .cast("Test Ash Wind")
            .pass_all();
        assert!(s.st.stack.is_empty());
        if any {
            for name in ["Test Ash Swift", "Test Ash Giant"] {
                let id = s.find(A, Battlefield, name).unwrap();
                assert_eq!(s.st.object(id).counters_of(PlusOne), 3);
            }
        }
    }
}
#[test]
fn a_resolving_activation_counts_tapped_creatures() {
    let mut sc = game();
    sc.card(A, Battlefield, "Test Ash Count");
    let bird = sc.card(A, Battlefield, "Test Ash Swift");
    let giant = sc.card(A, Battlefield, "Test Ash Giant");
    sc.tapped(bird);
    sc.tapped(giant);
    let mut s = Script::new(sc.build());
    s.activate("Test Ash Count").pass_all();
    assert_eq!(s.st.object(bird).counters_of(PlusOne), 2);
}
#[test]
fn incompatible_counter_instructions_stay_blocked() {
    for bad in [
        SPELL.replace("Bolster$ 3", "Bolster$ 0"),
        SPELL.replace("Bolster$ 3", "Bolster$ Missing"),
        SPELL.replace("Bolster$ 3", "Bolster$ 3 | ValidTgts$ Creature"),
        SPELL.replace("Bolster$ 3", "Bolster$ 3 | Defined$ Self"),
        SPELL.replace("Bolster$ 3", "Bolster$ 3 | CounterType$ CHARGE"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
