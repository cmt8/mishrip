//! D-290. Invented games. See docs/rules-notes/d290-mana-spent.md.
use card_model::CounterKind::PlusOne;
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Beacon Pulse\nManaCost:3 G\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ Y | SpellDescription$ Text.\n\
    SVar:Y:Count$CastTotalManaSpent\nOracle:Text.";
const WATCH: &str = "Name:Test Beacon Lens\nManaCost:1\nTypes:Artifact\n\
    T:Mode$ SpellCast | ValidCard$ Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
    SVar:Reward:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggeredCard$CastTotalManaSpent\nOracle:Text.";
const REDUCE: &str = "Name:Test Beacon Ledger\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Sorcery | Activator$ You | Amount$ 1\nOracle:Text.";
const STOP: &str = "Name:Test Beacon Wall\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Beacon Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Name:Test Beacon Adept\nManaCost:X G\nTypes:Creature Human\nPT:1/1\n\
    K:etbCounter:P1P1:Y:no Condition:Text.\nSVar:Y:Count$CastTotalManaSpent\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![STOP, ECHO, BODY, REDUCE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        290,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Mountain"]);
    sc
}

#[test]
fn cr_601_2h_x_and_its_discounted_spell_payment_are_different() {
    let x = SPELL.replace("3 G", "X G");
    let reduction = REDUCE
        .replace("Test Beacon Ledger", "Test Beacon Discount")
        .replace("Amount$ 1", "Amount$ 2");
    let mut sc = setup(&[&x, &reduction]);
    sc.card(A, Battlefield, "Test Beacon Discount");
    sc.card(A, Hand, "Test Beacon Pulse");
    let mut s = Script::new(sc.build());
    s.cast("Test Beacon Pulse").x(4).pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn cr_400_7d_permanent_counts_repeated_colors_and_fixed_cost_alongside_x() {
    let mut sc = setup(&[]);
    sc.card(A, Hand, "Test Beacon Adept");
    let mut s = Script::new(sc.build());
    s.cast("Test Beacon Adept").x(2).pay().pass_all();
    let id = s.find(A, Battlefield, "Test Beacon Adept").unwrap();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 3);
}

#[test]
fn cr_608_2h_trigger_uses_actual_payment_after_the_spell_is_countered() {
    for (name, life) in [("CastTotalManaSpent", 43), ("Converge", 42)] {
        let watch = WATCH.replace("CastTotalManaSpent", name);
        let mut sc = setup(&[SPELL, &watch]);
        sc.cards(A, Battlefield, &["Test Beacon Ledger", "Test Beacon Lens"]);
        sc.card(A, Hand, "Test Beacon Pulse");
        sc.card(B, Hand, "Test Beacon Wall");
        let mut s = Script::new(sc.build());
        s.cast("Test Beacon Pulse").pay();
        let facts = s.st.stack.last().unwrap().facts;
        assert_eq!(facts.spell_mana_value, 4);
        assert_eq!(facts.spell_payment.total(), 3);
        assert_eq!(facts.spell_payment.colors(), 2);
        s.pass()
            .cast("Test Beacon Wall")
            .target("Test Beacon Pulse")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn cr_707_10_a_cast_or_copy_trigger_gets_two_different_totals() {
    let watch = WATCH.replace("Mode$ SpellCast |", "Mode$ SpellCastOrCopy |");
    let mut sc = setup(&[SPELL, &watch]);
    sc.cards(A, Battlefield, &["Test Beacon Ledger", "Test Beacon Lens"]);
    sc.cards(A, Hand, &["Test Beacon Pulse", "Test Beacon Echo"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Beacon Pulse")
        .pay()
        .cast("Test Beacon Echo")
        .target("Test Beacon Pulse")
        .pay()
        .pass_all();
    let copied = s.st.stack.last().unwrap().facts;
    assert_eq!(copied.spell_mana_value, 4);
    assert!(copied.spell_payment.is_empty());
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
}

#[test]
fn triggered_amounts_need_a_spell_and_filtered_payments_need_provenance() {
    for bad in [
        SPELL.replace(
            "Count$CastTotalManaSpent",
            "TriggeredCard$CastTotalManaSpent",
        ),
        SPELL.replace("Count$CastTotalManaSpent", "TriggeredCard$Converge"),
        SPELL.replace("CastTotalManaSpent", "CastTotalManaSpent Treasure"),
        WATCH.replace("CastTotalManaSpent", "CastTotalManaSpent Artifact"),
        WATCH.replace(
            "Mode$ SpellCast | ValidCard$ Sorcery | ValidActivatingPlayer$ You",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_608_2g_any_number_of_free_spells_each_have_an_empty_payment() {
    use engine_core::OptionDesc;
    let many = "Name:Test Beacon Feast\nManaCost:0\nTypes:Instant\n\
        A:SP$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell | ValidZone$ Hand | WithoutManaCost$ True | Amount$ All | Controller$ You | Optional$ True | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[SPELL, many]);
    let spell = sc.card(A, Hand, "Test Beacon Feast");
    let copies = sc.cards(A, Hand, &["Test Beacon Pulse", "Test Beacon Pulse"]);
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(spell)).join(" ");
    assert!(words.contains("any number of spells"), "{words}");
    s.cast("Test Beacon Feast").pay().pass_all();
    for card in copies {
        s.pick("cast free", |_, o| *o == OptionDesc::Card { card })
            .pay();
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
}
