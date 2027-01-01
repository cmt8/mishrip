//! D-403. Invented scripts. See docs/rules-notes/d403-mana-activation-limits.md.
use engine_core::mana::ManaType::{Blue, Green, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGE: &str = "Name:Test Spark Sage\nManaCost:U R\nTypes:Creature Wizard\nPT:2/3\n\
    A:AB$ Mana | Cost$ 0 | PlayerTurn$ True | ActivationLimit$ 1 | Produced$ Combo U R | Amount$ N | SpellDescription$ Text.\n\
    SVar:N:Count$CardPower\nOracle:Text.";
const FILTER: &str = "Name:Test Ampoule\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 | Produced$ Any | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Sudden Flame\nManaCost:U R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Little Flame\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BIG: &str = "Name:Test Large Flame\nManaCost:U U R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";

fn setup(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[source, FILTER, SPELL, ONE, BIG], &[]),
        403,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn available(s: &Script, name: &str) -> bool {
    s.has(|g,o|matches!(o,OptionDesc::TapForMana{source,..}|OptionDesc::ActivateAbility{source,..} if g.name(*source)==name))
}
fn go(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed {step:?}");
}

#[test]
fn cr_605_3_power_mana_is_immediate_and_independent_of_tapping() {
    let mut sc = setup(SAGE);
    let id = sc.card(A, Battlefield, "Test Spark Sage");
    sc.sick(id);
    sc.tapped(id);
    sc.cards(A, Hand, &["Test Sudden Flame", "Test Large Flame"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Sudden Flame"));
    assert!(!s.can_cast("Test Large Flame"));
    s.tap("Test Spark Sage", Blue);
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
        assert!(g.st.stack.is_empty());
        assert!(!available(g, "Test Spark Sage"));
        assert!(g.st.object(id).tapped);
        assert_eq!(g.st.player(A).mana_pool.total(), 2);
        g.cast("Test Sudden Flame").pass_all();
        assert_eq!(g.st.player(A).life, 22);
        go(g, A, Step::End);
        assert!(!available(g, "Test Spark Sage"));
        go(g, B, Step::Upkeep);
        g.pass();
        assert_eq!(g.who(), A);
        assert!(!available(g, "Test Spark Sage"));
        go(g, A, Step::Upkeep);
        assert_eq!(g.who(), A);
        assert!(available(g, "Test Spark Sage"));
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}

#[test]
fn cr_605_3a_activation_inside_payment_cannot_be_counted_twice() {
    let mut sc = setup(SAGE);
    sc.card(A, Battlefield, "Test Spark Sage");
    sc.cards(
        A,
        Hand,
        &["Test Sudden Flame", "Test Little Flame", "Test Large Flame"],
    );
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Large Flame"));
    s.cast("Test Sudden Flame").tap("Test Spark Sage", Red);
    // The other unit must be blue. A simulation that counted
    // the ability twice could offer a second red unit.
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!available(&s, "Test Spark Sage"));
    assert!(!s.can_cast("Test Little Flame"));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}

#[test]
fn cr_605_2_no_output_at_zero_power_still_consumes_a_use() {
    let mut sc = setup(&SAGE.replace("PT:2/3", "PT:0/3"));
    let id = sc.card(A, Battlefield, "Test Spark Sage");
    sc.card(A, Hand, "Test Little Flame");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Little Flame"));
    s.activate("Test Spark Sage");
    assert!(!s.st.object(id).tapped);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(!available(&s, "Test Spark Sage"));
}

#[test]
fn cr_602_5_all_turns_filter_has_one_use_on_each_turn() {
    let mut sc = setup(SAGE);
    sc.cards(
        A,
        Battlefield,
        &["Test Ampoule", "Forest", "Forest", "Forest"],
    );
    sc.cards(A, Hand, &["Test Sudden Flame", "Test Little Flame"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Sudden Flame"));
    s.cast("Test Little Flame")
        .tap("Forest", Green)
        .tap("Test Ampoule", Blue)
        .pass_all();
    s.tap("Forest", Green);
    assert!(!available(&s, "Test Ampoule"));
    go(&mut s, B, Step::Upkeep);
    s.pass().tap("Forest", Green).tap("Test Ampoule", Blue);
    assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 1);
}

#[test]
fn unbounded_free_mana_and_unsupported_timings_are_blocked() {
    for bad in [
        SAGE.replace("ActivationLimit$ 1 | ", "")
            .replace("PlayerTurn$ True | ", ""),
        SAGE.replace("PlayerTurn$ True", "PlayerTurn$ False"),
        SAGE.replace("ActivationLimit$ 1", "ActivationLimit$ 2"),
        SAGE.replace("Cost$ 0", "Cost$ T"),
        SAGE.replace("Cost$ 0", "Cost$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1126. See docs/rules-notes/d1126-spell-color-cost.md.
const LENS: &str = "Name:Test Flame Lens\nManaCost:1 U\nTypes:Creature Wizard\nPT:1/2\n\
    T:Mode$ SpellCast | ValidActivatingPlayer$ You | Execute$ Fuel | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Fuel:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ X\n\
    SVar:X:TriggeredCard$CardNumColors\n\
    A:AB$ Mana | Cost$ SubCounter<2/P1P1/NICKNAME> | Produced$ U R | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn cr_602_5a_replacing_spent_counters_does_not_restore_the_activation() {
    use card_model::CounterKind::PlusOne;
    let mut sc = setup(LENS);
    let id = sc.card(A, Battlefield, "Test Flame Lens");
    sc.sick(id);
    sc.tapped(id);
    sc.counters(id, PlusOne, 6);
    sc.cards(A, Hand, &["Test Sudden Flame", "Test Large Flame"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Sudden Flame"));
    assert!(!s.can_cast("Test Large Flame"));
    s.cast("Test Sudden Flame").pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.object(id).counters_of(PlusOne), 4);
    assert!(!available(&s, "Test Flame Lens"));
    s.pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 6);
    assert!(!available(&s, "Test Flame Lens"));
    go(&mut s, B, Step::Upkeep);
    s.pass();
    assert!(available(&s, "Test Flame Lens"));
    assert!(s.st.object(id).tapped);
}

#[test]
fn cr_118_3_removal_for_one_mana_needs_counters_and_an_available_use() {
    use card_model::CounterKind;
    let source = "Name:Test Water Lens\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ Any | Amount$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for n in [0, 3] {
        let mut sc = setup(source);
        let id = sc.card(A, Battlefield, "Test Water Lens");
        sc.counters(id, CounterKind::CHARGE, n);
        sc.cards(A, Hand, &["Test Sudden Flame", "Test Little Flame"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Little Flame"), n > 0);
        assert!(!s.can_cast("Test Sudden Flame"));
        if n > 0 {
            s.tap("Test Water Lens", Blue);
            assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), n - 1);
            assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 1);
        }
        assert!(!available(&s, "Test Water Lens"));
    }
}

#[test]
fn cr_608_2h_count_colors_of_a_countered_hybrid_spell_even_when_paid_with_only_blue() {
    use card_model::CounterKind::PlusOne;
    let stop = "Name:Test Null Flame\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let hybrid = BIG.replace("ManaCost:U U R", "ManaCost:WU U");
    let blank = ONE.replace("ManaCost:U", "ManaCost:0");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LENS, stop, &hybrid, &blank], &[]),
        1126,
    );
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, "Test Flame Lens");
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.cards(A, Hand, &["Test Little Flame", "Test Large Flame"]);
    sc.card(B, Hand, "Test Null Flame");
    let mut s = Script::new(sc.build());
    s.cast("Test Little Flame").pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
    s.cast("Test Large Flame")
        .pay()
        .pass()
        .cast("Test Null Flame")
        .target("Test Large Flame")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.pass_all();
        assert_eq!(g.st.object(id).counters_of(PlusOne), 2);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn reject_color_counts_without_a_spell_and_mixed_counter_costs() {
    for bad in [
        LENS.replace(
            "SpellCast | ValidActivatingPlayer$ You",
            "Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
        LENS.replace("Cost$ SubCounter", "Cost$ T SubCounter"),
        LENS.replace("Cost$ SubCounter", "Cost$ 1 SubCounter"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_118_12_optional_hand_exchange_counts_only_distinct_spell_colors() {
    let source = "Name:Test Ink Lens\nManaCost:3\nTypes:Artifact\n\
        T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Trade | TriggerZones$ Battlefield | OptionalDecider$ You | TriggerDescription$ Text.\n\
        SVar:Trade:AB$ Draw | Cost$ Discard<0/Hand> | NumCards$ X\nSVar:X:TriggeredCard$CardNumColors\nOracle:Text.";
    for pay in [false, true] {
        let mut sc = setup(source);
        sc.card(A, Battlefield, "Test Ink Lens");
        sc.cards(A, Battlefield, &["Island", "Island", "Mountain"]);
        sc.cards(A, Hand, &["Test Large Flame", "Test Little Flame"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Large Flame").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("exchange", |_, o| {
            if pay {
                matches!(o,OptionDesc::PayCost{cost} if cost.discard_hand)
            } else {
                *o == OptionDesc::Decline
            }
        });
        assert_eq!(s.st.player(A).drawn_this_turn, if pay { 2 } else { 0 });
        assert_eq!(s.find(A, Hand, "Test Little Flame").is_none(), pay);
    }
}

#[test]
fn cr_603_2h_a_declined_spell_does_not_spend_a_once_per_turn_action() {
    let source = "Name:Test Life Lens\nManaCost:2\nTypes:Enchantment\n\
        T:Mode$ SpellCast | ValidCard$ Card.nonColorless | ValidActivatingPlayer$ You | Execute$ Heal | TriggerZones$ Battlefield | OptionalDecider$ You | ResolvedLimit$ 1 | TriggerDescription$ Text.\n\
        SVar:Heal:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggeredCard$CardNumColors\nOracle:You may gain life. Do this only once each turn.";
    let mut sc = setup(source);
    sc.card(A, Battlefield, "Test Life Lens");
    sc.cards(A, Battlefield, &["Island", "Island", "Mountain", "Island"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Little Flame",
            "Test Sudden Flame",
            "Test Little Flame",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Little Flame").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("later", |_, o| *o == OptionDesc::Decline);
    s.cast("Test Sudden Flame").pay().pass_all();
    s.pick("gain", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(A).life, 22);
    s.cast("Test Little Flame").pay();
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(s.st.actions_taken_this_turn.len(), 1);
}
