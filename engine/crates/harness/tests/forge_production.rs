//! D-407. Invented scripts, see docs/rules-notes/d407-mana-production-replacements.md.
use engine_core::mana::ManaType::{Black, Blue, Colorless, Green, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TWICE: &str = "Name:Test Mirrors\nManaCost:4\nTypes:Artifact\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Repeat | Description$ Text.\n\
SVar:Repeat:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const BASIC: &str = "Name:Test Hills\nManaCost:3\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Land.Basic | ReplaceWith$ Repeat | Description$ Text.\n\
SVar:Repeat:DB$ ReplaceMana | ReplaceAmount$ 3\nOracle:Text.";
const ARCH: &str = "Name:Test Arch\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ Combo R G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Opaline\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ CantCastNonArtifactSpells | SpellDescription$ Text.\nOracle:Text.";
const BONUS: &str = "Name:Test Flint\nManaCost:3\nTypes:Artifact\nT:Mode$ TapsForMana | ValidCard$ Permanent | Activator$ You | Produced$ C | Execute$ Add | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\nSVar:Add:DB$ Mana | Produced$ C\nOracle:Text.";
const GEM: &str = "Name:Test Sliver\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Cub\nManaCost:3\nTypes:Creature Bear\nPT:2/2\nOracle:";
const RING: &str = "Name:Test Filter\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 T | Produced$ U B | SpellDescription$ Text.\nOracle:Text.";
const TOWER: &str = "Name:Test Fangs\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
fn spell(name: &str, price: &str) -> String {
    format!("Name:{name}\nManaCost:{price}\nTypes:Artifact\nOracle:")
}
fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(cards, &[]),
        407,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_616_1_choose_the_order_mid_payment_apply_each_multiplier_once() {
    let n = spell("Test Six", "G G G G G G");
    for first in [0, 1] {
        let mut sc = scenario(&[TWICE, BASIC, &n]);
        sc.cards(A, Battlefield, &["Test Mirrors", "Test Hills"]);
        sc.card(B, Battlefield, "Test Hills");
        let land = sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Six");
        let mut s = Script::new(sc.build());
        s.cast("Test Six").tap("Forest", Green);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(s.st.player(A).mana_pool.is_empty());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![first])).pass_all();
            assert!(g.st.player(A).mana_pool.is_empty());
            assert!(g.find(A, Battlefield, "Test Six").is_some());
            assert_eq!(g.count(|e|matches!(e,Event::ManaBundleAdded{source:Some(src),amount:6,mana:Green,..} if *src==land)),1);
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_106_12b_each_color_choice_is_made_once() {
    let possible = spell("Test Pair", "R R G G");
    let impossible = spell("Test Uneven", "R R R G");
    let mut sc = scenario(&[TWICE, ARCH, &possible, &impossible]);
    sc.cards(A, Battlefield, &["Test Mirrors", "Test Arch"]);
    sc.cards(A, Hand, &["Test Pair", "Test Uneven"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Pair"));
    assert!(!s.can_cast("Test Uneven"));
    let mut separate = Script::new(s.st.clone());
    separate
        .tap("Test Arch", Red)
        .pick("green", |_, o| *o == OptionDesc::Mana { mana: Green });
    assert_eq!(separate.st.player(A).mana_pool.amounts[Green.index()], 2);
    assert_eq!(separate.st.player(A).mana_pool.amounts[Red.index()], 2);
    s.cast("Test Pair").tap("Test Arch", Red).pass_all();
    assert!(s.find(A, Battlefield, "Test Pair").is_some());
}
#[test]
fn cr_106_6_restrictions_survive_and_the_bonus_is_separate() {
    let price = spell("Test Triple", "C C C");
    let mut sc = scenario(&[TWICE, STONE, BONUS, &price, BEAR]);
    sc.cards(
        A,
        Battlefield,
        &["Test Mirrors", "Test Opaline", "Test Flint"],
    );
    sc.cards(A, Hand, &["Test Triple", "Test Cub"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Triple"));
    assert!(!s.can_cast("Test Cub"));
    s.tap("Test Opaline", Colorless);
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 2);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ManaBundleAdded {
                amount: 2,
                ability: Some(_),
                restricted: true,
                ..
            }
        )),
        1
    );
    s.cast("Test Triple").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Triple").is_some());
}
#[test]
fn cr_106_12_no_multiplier_without_a_tap_symbol_or_basic_land() {
    let ritual = "Name:Test Glass\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[BASIC, TWICE, ritual, ARCH]);
    sc.cards(
        A,
        Battlefield,
        &["Test Hills", "Test Mirrors", "Test Glass", "Test Arch"],
    );
    let mut s = Script::new(sc.build());
    s.tap("Test Glass", Colorless);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
    s.tap("Test Arch", Red)
        .pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    assert_eq!(s.st.player(A).mana_pool.total(), 5);
}
#[test]
fn cr_605_3b_the_tapped_permanent_can_leave_but_its_multiplier_must_remain() {
    let active = TWICE.replace("Types:Artifact", "Types:Creature Wolf\nPT:2/2");
    let black = spell("Test Night", "B B");
    for cub in [true, false] {
        let mut sc = scenario(&[&active, TOWER, BEAR, &black]);
        sc.cards(A, Battlefield, &["Test Mirrors", "Test Fangs"]);
        sc.card(A, Hand, "Test Night");
        if cub {
            sc.card(A, Battlefield, "Test Cub");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Night"), cub);
        if cub {
            s.cast("Test Night");
        }
        s.tap("Test Fangs", Black);
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        if cub {
            s.pass_all();
            assert!(s.find(A, Battlefield, "Test Night").is_some());
            assert!(s.find(A, Battlefield, "Test Mirrors").is_some());
        } else {
            assert_eq!(s.st.player(A).mana_pool.total(), 1);
        }
    }
    let mut sc = scenario(&[TWICE, GEM]);
    sc.cards(A, Battlefield, &["Test Mirrors", "Test Sliver"]);
    let mut s = Script::new(sc.build());
    s.tap("Test Sliver", Green);
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    assert!(s.find(A, Battlefield, "Test Sliver").is_none());
}
#[test]
fn cr_605_3b_filter_costs_and_each_fixed_output() {
    let price = spell("Test Opal Gate", "G U U B B");
    let mut sc = scenario(&[TWICE, RING, &price]);
    sc.cards(A, Battlefield, &["Test Mirrors", "Forest", "Test Filter"]);
    sc.card(A, Hand, "Test Opal Gate");
    let mut s = Script::new(sc.build());
    s.cast("Test Opal Gate")
        .tap("Forest", Green)
        .tap("Test Filter", Blue)
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Opal Gate").is_some());
    assert!(s.st.player(A).mana_pool.is_empty());
}
#[test]
fn cr_614_5_large_numbers_share_one_choice_and_one_production_event() {
    let triple = TWICE.replace("ReplaceAmount$ 2", "ReplaceAmount$ 3");
    let mut sc = scenario(&[&triple, BEAR]);
    for _ in 0..12 {
        sc.card(A, Battlefield, "Test Mirrors");
    }
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Cub");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Cub"));
    s.tap("Forest", Green);
    while s.kind() == ChoiceKind::ChooseReplacement {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.st.player(A).mana_pool.total(), 531441);
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaBundleAdded { amount: 531441, .. })),
        1
    );
}
#[test]
fn reject_other_actors_selectors_replacements_and_conditions() {
    for bad in [
        TWICE.replace("Activator$ You", "Activator$ Opponent"),
        TWICE.replace("ValidCard$ Permanent", "ValidCard$ Creature"),
        TWICE.replace("ReplaceAmount$ 2", "ReplaceMana$ G"),
        TWICE.replace("ReplaceAmount$ 2", "ReplaceAmount$ 2 | Amount$ 2"),
        TWICE.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        TWICE.replace(
            "ValidCard$ Permanent",
            "ValidCard$ Permanent | ManaAmount$ GE2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_106_12b_a_sacrifice_to_fund_the_filter_can_remove_its_multiplier() {
    let active = TWICE.replace("Types:Artifact", "Types:Creature Wolf\nPT:2/2");
    let black = spell("Test Deep", "U U B B");
    let sac = TOWER.replace("T Sac<1/Creature>", "Sac<1/Creature>");
    for cub in [true, false] {
        let mut sc = scenario(&[&active, &sac, BEAR, &black, RING]);
        sc.cards(
            A,
            Battlefield,
            &["Test Mirrors", "Test Fangs", "Test Filter"],
        );
        sc.card(A, Hand, "Test Deep");
        if cub {
            sc.card(A, Battlefield, "Test Cub");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Deep"), cub);
        if cub {
            s.cast("Test Deep").tap("Test Fangs", Black);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0]))
                .tap("Test Filter", Blue)
                .pass_all();
            assert!(s.find(A, Battlefield, "Test Deep").is_some());
        }
    }
}
