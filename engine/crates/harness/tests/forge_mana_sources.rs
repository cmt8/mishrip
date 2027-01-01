//! D-509. Invented scripts. See docs/rules-notes/d509-mana-sources.md.
use engine_core::mana::ManaType::Green;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Teller\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | ValidSA$ Spell.ManaFromTreasure | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const TRIO: &str = "Name:Test Harvest\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | ValidSA$ Spell.ManaFromCreature_3 | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const TOKEN: &str = "Name:Test Chip\nManaCost:1\nTypes:Artifact Treasure\n\
A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const DORK: &str = "Name:Test Root\nManaCost:1\nTypes:Creature Elf\nPT:1/1\n\
A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const FILTER: &str = "Name:Test Mill\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ 1 T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Crown\nManaCost:1\nTypes:Artifact\n\
T:Mode$ TapsForMana | ValidCard$ Creature | Activator$ You | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
SVar:More:DB$ Mana | Produced$ G\nOracle:Text.";
const DOUBLE: &str = "Name:Test Glass\nManaCost:3\nTypes:Artifact\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Again | Description$ Text.\n\
SVar:Again:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const SMALL: &str = "Name:Test Pup\nManaCost:G\nTypes:Creature Dog\nPT:1/1\nOracle:";
const BIG: &str = "Name:Test Hound\nManaCost:G G G\nTypes:Creature Dog\nPT:2/2\nOracle:";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![WATCH, TRIO, TOKEN, DORK, FILTER, EXTRA, DOUBLE, SMALL, BIG];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        509,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_106_3_choose_units_after_a_treasure_is_sacrificed() {
    for use_chip in [true, false] {
        let mut sc = scene(&[]);
        sc.cards(A, Battlefield, &["Test Teller", "Test Chip", "Forest"]);
        sc.cards(A, Hand, &["Test Pup", "Test Pup"]);
        let mut s = Script::new(sc.build());
        s.tap("Test Chip", Green).tap("Forest", Green);
        let view = player_view(&s.st, B);
        assert_eq!(view.players[0].origin_mana.len(), 1);
        assert!(view.players[0].origin_mana[0].origin.treasure);
        s.cast("Test Pup");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        assert!(
            matches!(s.options()[1],OptionDesc::PoolMana{origin,..} if origin.treasure&&!origin.creature)
        );
        assert!(option_line(&view, &s.options()[1]).contains("from a Treasure"));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Allocate(if use_chip {
                vec![0, 1]
            } else {
                vec![1, 0]
            }));
            assert_eq!(g.st.stack.len(), 1 + usize::from(use_chip));
            assert_eq!(g.st.player(A).origin_mana.len(), usize::from(!use_chip));
            if use_chip {
                g.pass_all();
            }
            g.pass_all().cast("Test Pup");
            assert_eq!(g.st.stack.len(), 1 + usize::from(!use_chip));
            if !use_chip {
                g.pass_all();
            }
            g.pass_all();
            assert_eq!(g.st.player(A).life, 22);
            assert!(g.st.player(A).origin_mana.is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_106_3_triggered_extra_has_its_own_source_but_a_multiplier_does_not() {
    for creature in [false, true] {
        let crown = if creature {
            EXTRA.replace("Types:Artifact", "Types:Creature Elf\nPT:1/1")
        } else {
            EXTRA.into()
        };
        let crown = crown.replace("Test Crown", "Test Halo Crown");
        let mut sc = scene(&[&crown]);
        sc.cards(
            A,
            Battlefield,
            &["Test Harvest", "Test Root", "Test Glass", "Test Halo Crown"],
        );
        sc.card(A, Hand, "Test Hound");
        let mut s = Script::new(sc.build());
        s.tap("Test Root", Green);
        let p = s.st.player(A);
        assert_eq!(p.mana_pool.total(), 3);
        assert_eq!(p.origin_mana[0].amount, 2 + u32::from(creature));
        s.cast("Test Hound");
        assert_eq!(s.st.stack.len(), 1 + usize::from(creature));
        if creature {
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, 20 + 3 * i32::from(creature));
    }
}

#[test]
fn cr_106_6_count_three_restricted_units_from_one_creature() {
    let restricted = DORK.replace("Test Root", "Test Branched Root").replace(
        "Produced$ G",
        "Produced$ G | Amount$ 3 | RestrictValid$ Spell.Creature",
    );
    let mut sc = scene(&[&restricted]);
    sc.cards(A, Battlefield, &["Test Harvest", "Test Branched Root"]);
    sc.card(A, Hand, "Test Hound");
    let mut s = Script::new(sc.build());
    s.tap("Test Branched Root", Green);
    let view = player_view(&s.st, B);
    let carried = &view.players[0].carried_mana[0];
    assert!(carried.origin.creature && carried.restricted && carried.amount == 3);
    s.cast("Test Hound");
    assert_eq!(s.st.stack.len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 23);
        assert!(g.st.player(A).restricted_mana.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_601_2h_only_the_unit_spent_on_the_spell_counts() {
    for pay_with_chip in [true, false] {
        let mut sc = scene(&[]);
        sc.cards(
            A,
            Battlefield,
            &["Test Teller", "Test Chip", "Test Mill", "Forest"],
        );
        sc.card(A, Hand, "Test Pup");
        let mut s = Script::new(sc.build());
        s.tap("Test Chip", Green)
            .tap("Forest", Green)
            .tap("Test Mill", Green);
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        s.respond(Response::Allocate(if pay_with_chip {
            vec![0, 1]
        } else {
            vec![1, 0]
        }));
        assert_eq!(
            s.st.player(A).origin_mana.len(),
            usize::from(!pay_with_chip)
        );
        s.cast("Test Pup");
        if !pay_with_chip {
            s.respond(Response::Allocate(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 1 + usize::from(!pay_with_chip));
    }
}

#[test]
fn reject_untracked_origins_and_different_events() {
    for bad in [
        WATCH.replace("ManaFromTreasure", "ManaFromCard.Self"),
        WATCH.replace("SpellCast", "SpellCastOrCopy"),
        WATCH.replace("You | TriggerZones", "Opponent | TriggerZones"),
        TRIO.replace("Creature_3", "Creature_0"),
        TRIO.replace("Creature_3", "Creature_3.Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_106_3_a_creature_treasure_matches_both_after_leaving() {
    let gem = TOKEN.replace("Test Chip", "Test Emerald Cub").replace(
        "Types:Artifact Treasure",
        "Types:Artifact Creature Treasure Cat\nPT:1/1",
    );
    let one = TRIO
        .replace("Creature_3", "Creature_1")
        .replace("Test Harvest", "Test Small Harvest");
    for (source, gain) in [("Test Teller", 2), ("Test Small Harvest", 3)] {
        let mut sc = scene(&[&gem, &one]);
        sc.cards(A, Battlefield, &[source, "Test Emerald Cub"]);
        sc.card(A, Hand, "Test Pup");
        let mut s = Script::new(sc.build());
        s.tap("Test Emerald Cub", Green);
        let unit = s.st.player(A).origin_mana[0];
        assert!(unit.origin.creature && unit.origin.treasure);
        s.cast("Test Pup").pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 20 + gain);
    }
}

#[test]
fn cr_702_51a_tapping_for_convoke_does_not_spend_mana_from_creatures() {
    let one = TRIO
        .replace("Creature_3", "Creature_1")
        .replace("Test Harvest", "Test Small Harvest");
    let pay = SMALL
        .replace("Test Pup", "Test Helper Pup")
        .replace("ManaCost:G", "ManaCost:1")
        .replace("Oracle:", "K:Convoke\nOracle:Convoke");
    let elf = "Name:Test Canopy Helper\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
    let mut sc = scene(&[&one, &pay, elf]);
    sc.cards(
        A,
        Battlefield,
        &["Test Small Harvest", "Test Canopy Helper"],
    );
    sc.card(A, Hand, "Test Helper Pup");
    let mut s = Script::new(sc.build());
    s.cast("Test Helper Pup").pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 0);
}
#[test]
fn cr_109_2_a_creature_card_in_hand_is_not_a_creature() {
    let one = TRIO
        .replace("Creature_3", "Creature_1")
        .replace("Test Harvest", "Test Small Harvest");
    let elf = "Name:Test Reserve Helper\nManaCost:1\nTypes:Creature Elf\nPT:1/1\n\
A:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ G | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[&one, elf]);
    sc.card(A, Battlefield, "Test Small Harvest");
    sc.cards(A, Hand, &["Test Reserve Helper", "Test Pup"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pup").pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
}

#[test]
fn cr_106_3_unobservable_types_cause_no_extra_spending_decisions() {
    // A Treasure watcher anywhere in the public catalog makes
    // Treasure matter. This catalog has no effect referencing
    // mana from creatures, so the Elf and Forest are equivalent.
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[DORK, TOKEN, SMALL, WATCH], &[]),
        509,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Test Root", "Forest"]);
    sc.card(A, Hand, "Test Pup");
    let mut s = Script::new(sc.build());
    s.tap("Test Root", Green)
        .tap("Forest", Green)
        .cast("Test Pup");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}
