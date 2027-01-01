//! D-764. See docs/rules-notes/d764-source-counters.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId, mana::ManaType::Blue, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BANK: &str = "Name:Test Jade Bank\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ Any | Amount$ X | SpellDescription$ Text.\n\
SVar:X:Count$CardCounters.CHARGE\nOracle:Text.";
const GOAL: &str = "Name:Test Jade Song\nManaCost:U U\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const NEST: &str = "Name:Test Jade Nest\nManaCost:1\nTypes:Artifact Creature Bird\nPT:1/2\n\
A:AB$ Token | Cost$ T Sac<1/CARDNAME> | TokenOwner$ You | TokenAmount$ X | TokenScript$ test_blue_bird | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:X:Count$CardCounters.ALL\nOracle:Text.";
const WING: &str = "Name:Test Jade Wing\nManaCost:1\nTypes:Creature Bird\nPT:1/2\n\
A:AB$ Mana | Cost$ T PayLife<1> | Produced$ U | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ PutCounter | CounterType$ CHARGE | CounterNum$ 1\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Spawn | TriggerDescription$ Text.\n\
SVar:Spawn:DB$ Token | TokenAmount$ X | TokenScript$ test_blue_bird | TokenOwner$ You\nSVar:X:Count$CardCounters.CHARGE\nOracle:Text.";
const KILL: &str = "Name:Test Jade Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const BIRD: &str =
    "Name:Test Jade Chick\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:1/1\nOracle:";
fn setup(bank: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[bank, GOAL, NEST, WING, KILL], &[("test_blue_bird", BIRD)]),
        764,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
#[test]
fn sacrifice_a_source_and_receive_the_chosen_color_for_each_matching_counter() {
    for extra in [false, true] {
        let text = if extra {
            BANK.replace(
                "Amount$ X",
                "Amount$ X | SubAbility$ Boost\nSVar:Boost:DB$ GainLife | LifeAmount$ 1",
            )
        } else {
            BANK.into()
        };
        let mut sc = setup(&text);
        let bank = sc.card(A, Battlefield, "Test Jade Bank");
        sc.counters(bank, CounterKind::CHARGE, 2);
        sc.counters(bank, CounterKind::TIME, 3);
        sc.card(A, Hand, "Test Jade Song");
        let mut s = Script::new(sc.build());
        assert!(s.can_cast("Test Jade Song"));
        s.cast("Test Jade Song").tap("Test Jade Bank", Blue);
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        assert_eq!(s.st.player(A).life, if extra { 41 } else { 40 });
        assert_eq!(
            s.count(|e| matches!(e, Event::ManaAdded { mana: Blue, .. })),
            2
        );
        assert!(s.find(A, Graveyard, "Test Jade Bank").is_some());
        s.pass_all();
        assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    }
}
#[test]
fn an_unrelated_counter_does_not_fund_the_spell() {
    let mut sc = setup(BANK);
    let bank = sc.card(A, Battlefield, "Test Jade Bank");
    sc.counters(bank, CounterKind::CHARGE, 1);
    sc.counters(bank, CounterKind::TIME, 3);
    sc.card(A, Hand, "Test Jade Song");
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Jade Song"));
}
#[test]
fn all_counter_kinds_count_even_after_the_source_was_sacrificed() {
    let mut sc = setup(BANK);
    let nest = sc.card(A, Battlefield, "Test Jade Nest");
    sc.counters(nest, CounterKind::CHARGE, 2);
    sc.counters(nest, CounterKind::PlusOne, 3);
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(nest))
            .join(" ")
            .contains("number of counters")
    );
    s.activate("Test Jade Nest");
    assert!(s.find(A, Graveyard, "Test Jade Nest").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.zones.battlefield.len(), 5);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
}
#[test]
fn death_trigger_reads_the_counter_added_by_a_mana_ability() {
    let mut sc = setup(BANK);
    let wing = sc.card(A, Battlefield, "Test Jade Wing");
    sc.counters(wing, CounterKind::PlusOne, 2);
    sc.counters(wing, CounterKind::CHARGE, 1);
    sc.card(A, Hand, "Test Jade Storm");
    let mut s = Script::new(sc.build());
    s.tap("Test Jade Wing", Blue);
    s.cast("Test Jade Storm")
        .target_object(wing)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
}
#[test]
fn refuse_a_payment_that_can_change_what_it_counts() {
    for text in [
        BANK.replace("CardCounters.CHARGE", "Valid Artifact.YouCtrl"),
        BANK.replace("Sac<1/CARDNAME>", "Sac<1/Artifact>"),
        BANK.replace("Produced$ Any", "Produced$ Combo Any"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
#[test]
fn when_a_counter_is_the_price_the_mana_counts_the_new_counter_too() {
    let source = "Name:Test Jade Chorus\nManaCost:1\nTypes:Creature Bird\nPT:1/2\n\
T:Mode$ Phase | Phase$ Main1 | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
SVar:Reward:DB$ Mana | UnlessCost$ AddCounter<1/P1P1/CARDNAME> | UnlessPayer$ TriggeredPlayer | UnlessSwitched$ True | Produced$ C | Amount$ X | Defined$ TriggeredPlayer\n\
SVar:X:Count$CardCounters.ALL\nOracle:Text.";
    let mut sc = setup(source);
    sc.turn(B, Step::Draw);
    let id = sc.card(A, Battlefield, "Test Jade Chorus");
    sc.counters(id, CounterKind::CHARGE, 2);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all().pick("place counter", |_, o| {
        matches!(o, engine_core::OptionDesc::Accept)
    });
    assert_eq!(s.st.player(B).mana_pool.total(), 3);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}
