//! D-522. See docs/rules-notes/d522-life-mana.md.
use engine_core::mana::ManaType::{Blue, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const POOL: &str = "Name:Test Split Well\nManaCost:1\nTypes:Creature Ogre\nPT:2/2\nA:AB$ Mana | Cost$ PayLife<3> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Scroll\nManaCost:R R\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Messenger\nManaCost:B\nTypes:Creature Wizard\nPT:1/1\nS:Mode$ Continuous | Affected$ You | AddKeyword$ PayLifeInsteadOf:B | Description$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Scarlet Ward\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const TWICE: &str = "Name:Test Tide\nManaCost:1\nTypes:Enchantment\n\
R:Event$ LifeReduced | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Twice | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";

fn scene(pool: &str, cost: &str, life: i32) -> Scenario {
    let spell = DRAW.replace("R R", cost);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[pool, &spell, GRANT, BAN, TWICE], &[]),
        522,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, life);
    sc.card(A, Hand, "Test Scroll");
    sc.card(A, Battlefield, "Test Split Well");
    sc
}
fn can(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::CastSpell { .. }))
}

#[test]
fn cr_119_4_many_activations_and_sources_share_one_life_total() {
    for life in [2, 5, 6, 7] {
        let mut sc = scene(POOL, "R R", life);
        sc.card(A, Battlefield, "Test Split Well");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s), life >= 6);
        if life == 7 {
            s.cast("Test Scroll").tap("Test Split Well", Red);
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.tap("Test Split Well", Red).pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

#[test]
fn cr_106_12_independent_choices_without_tapping() {
    let mut s = Script::new(scene(&POOL.replace("Produced$ R", "Produced$ Any"), "U R", 7).build());
    s.tap("Test Split Well", Blue)
        .cast("Test Scroll")
        .tap("Test Split Well", Red)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 1);
    let well = s.find(A, Battlefield, "Test Split Well").unwrap();
    assert!(!s.st.object(well).tapped);
}

#[test]
fn cr_119_8_prohibited_life_payments_produce_no_mana() {
    let mut sc = scene(POOL, "R", 20);
    sc.card(A, Battlefield, "Test Scarlet Ward");
    let s = Script::new(sc.build());
    assert!(!can(&s));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
}

#[test]
fn cr_601_2g_reserve_black_life_payment_until_activations_end() {
    for life in [4, 6] {
        let mut sc = scene(POOL, "R B", life);
        sc.card(A, Battlefield, "Test Messenger");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s), life >= 5);
        if life == 6 {
            s.cast("Test Scroll").tap("Test Split Well", Red);
            assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
            s.pick("black", |_, o| {
                *o == OptionDesc::PayBlackWithLife { symbols: 1 }
            })
            .pay()
            .pass_all();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

#[test]
fn cr_119_4_only_the_last_activation_can_lose_more_than_available() {
    for life in [8, 9, 13] {
        let mut sc = scene(POOL, "R R", life);
        sc.card(B, Battlefield, "Test Tide");
        sc.turn(B, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(can(&s), life >= 9);
        if life == 13 {
            s.cast("Test Scroll")
                .tap("Test Split Well", Red)
                .tap("Test Split Well", Red)
                .pay();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

#[test]
fn unknown_yields_and_riders_remain_blocked() {
    for text in [
        POOL.replace("Produced$ R", "Produced$ R | Amount$ 2"),
        POOL.replace("Produced$ R", "Produced$ R | RestrictValid$ Spell.Creature"),
        POOL.replace("PayLife<3>", "PayLife<X>"),
        POOL.replace("PayLife<3>", "PayLife<3> 1"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// D-1484. See docs/rules-notes/d1484-life-mana-filter.md.
fn conversion(cost: &str, life: i32, swamps: usize) -> Scenario {
    let pool = POOL
        .replace("PayLife<3>", "B PayLife<1>")
        .replace("Produced$ R", "Produced$ Any");
    let mut sc = scene(&pool, cost, life);
    for _ in 0..swamps {
        sc.card(A, Battlefield, "Swamp");
    }
    sc
}

#[test]
fn colored_mana_and_life_are_both_consumed_for_each_conversion() {
    use engine_core::mana::ManaType::Black;
    for (life, swamps, can_cast) in [(4, 1, false), (1, 2, false), (2, 2, true), (4, 2, true)] {
        let mut s = Script::new(conversion("R U", life, swamps).build());
        assert_eq!(can(&s), can_cast);
        if life != 4 || swamps != 2 {
            continue;
        }
        s.cast("Test Scroll")
            .tap("Swamp", Black)
            .tap("Test Split Well", Blue);
        assert_eq!(s.st.player(A).life, 3);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.tap("Swamp", Black)
                .tap("Test Split Well", Red)
                .pay()
                .pass_all();
            assert_eq!(g.st.player(A).life, 2);
            assert_eq!(g.st.player(A).mana_pool.total(), 0);
            let well = g.find(A, Battlefield, "Test Split Well").unwrap();
            assert!(!g.st.object(well).tapped);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn a_direct_payment_does_not_reserve_an_extra_life() {
    let mut sc = conversion("R U", 1, 1);
    sc.card(A, Battlefield, "Island");
    let s = Script::new(sc.build());
    assert!(can(&s));

    let mut sc = conversion("R", 10, 1);
    sc.card(A, Battlefield, "Test Scarlet Ward");
    assert!(!can(&Script::new(sc.build())));
}

#[test]
fn earlier_conversions_lose_the_replaced_amount_before_the_next_payment() {
    for (life, legal) in [(2, false), (3, true), (5, true)] {
        let mut sc = conversion("U R", life, 2);
        sc.card(B, Battlefield, "Test Tide");
        sc.turn(B, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(can(&s), legal);
        if life == 5 {
            s.cast("Test Scroll").pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

#[test]
fn a_life_conversion_still_requires_a_single_unit_without_extra_restrictions() {
    let filter = POOL.replace("PayLife<3>", "B PayLife<1>");
    for bad in [
        filter.replace("Produced$ R", "Produced$ R | Amount$ 2"),
        filter.replace("Produced$ R", "Produced$ R | RestrictValid$ Spell.Creature"),
        filter.replace("B PayLife", "X PayLife"),
        filter.replace("B PayLife", "B/P PayLife"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
