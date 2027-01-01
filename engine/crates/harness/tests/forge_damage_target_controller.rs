//! D-643. Only the player is a target. See docs/rules-notes/d643-damage-target-controller.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TALE: &str = "Name:Test Sudden Tale\nManaCost:0\nTypes:Enchantment Saga\n\
K:Chapter:2:Blast,Draw\n\
SVar:Blast:DB$ DamageAll | ValidTgts$ Opponent | NumDmg$ 3 | ValidPlayers$ Targeted | ValidCards$ Creature.TargetedPlayerCtrl | SpellDescription$ Text.\n\
SVar:Draw:DB$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MAGE: &str = "Name:Test Sudden Sage\nManaCost:1 R\nTypes:Legendary Planeswalker Chandra\nLoyalty:5\n\
A:AB$ DamageAll | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Player | ValidPlayers$ Targeted | ValidCards$ Creature,Planeswalker | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GIANT: &str =
    "Name:Test Sudden Giant\nManaCost:4\nTypes:Creature Giant\nPT:4/5\nK:Hexproof\nOracle:Hexproof";
const LATE: &str =
    "Name:Test Late Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\nOracle:Flash";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TALE, MAGE, GIANT, LATE, BURST, SHIELD], &[]),
        643,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn chapter_hits_target_opponent_and_even_untargetable_creatures_they_control() {
    let mut sc = scene();
    let card = sc.card(A, Hand, "Test Sudden Tale");
    let a = sc.card(A, Battlefield, "Test Sudden Giant");
    let b = sc.card(B, Battlefield, "Test Sudden Giant");
    let c = sc.card(C, Battlefield, "Test Sudden Giant");
    let pw = sc.card(B, Battlefield, "Test Sudden Sage");
    sc.counters(pw, CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("target opponent") && text.contains("each creature"),
        "{text}"
    );
    s.cast("Test Sudden Tale").pay().pass_all();
    assert_eq!(
        s.options(),
        [B, C].map(|p| OptionDesc::Target {
            target: Target::Player(p)
        })
    );
    s.target_player(B);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        assert_eq!([a, b, c].map(|id| g.st.object(id).damage_marked), [0, 3, 0]);
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [40, 37, 40]);
        assert_eq!(g.st.object(pw).counters_of(CounterKind::LOYALTY), 5);
        assert_eq!(
            g.count(|e| matches!(e, Event::DamageDealt { amount: 3, .. })),
            2
        );
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn choose_self_and_include_only_current_creatures_and_planeswalkers() {
    let mut sc = scene();
    let pw = sc.card(A, Battlefield, "Test Sudden Sage");
    let other = sc.card(B, Battlefield, "Test Sudden Sage");
    for id in [pw, other] {
        sc.counters(id, CounterKind::LOYALTY, 6);
    }
    sc.card(A, Hand, "Test Late Bird");
    let mut s = Script::new(sc.build());
    s.activate("Test Sudden Sage").target_player(A);
    s.cast("Test Late Bird").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Late Bird").is_some());
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Late Bird").is_some());
    assert_eq!(s.st.object(pw).counters_of(CounterKind::LOYALTY), 1);
    assert_eq!(s.st.object(other).counters_of(CounterKind::LOYALTY), 6);
    assert_eq!(s.st.player(A).life, 37);
}

#[test]
fn arbitrary_damage_sources_filters_and_target_counts_are_blocked() {
    for card in [
        MAGE.replace("Creature,Planeswalker", "Land"),
        MAGE.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        MAGE.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        MAGE.replace("NumDmg$ 3", "NumDmg$ 3 | DamageSource$ Targeted"),
        MAGE.replace("NumDmg$ 3", "NumDmg$ X"),
        MAGE.replace("Targeted", "TargetedController"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-1793. A targeted player does not automatically take damage.
const NAME: &str = "Test Sea Burst";
const BURST:&str="Name:Test Sea Burst
ManaCost:0
Types:Instant
A:SP$ Charm | Choices$ Clone,Study,Flood | CharmNum$ 2
SVar:Clone:DB$ CopyPermanent | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.
SVar:Study:DB$ Draw | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.
SVar:Flood:DB$ DamageAll | ValidTgts$ Player | NumDmg$ 3 | ValidCards$ Creature | SpellDescription$ Text.
Oracle:Choose two —\\n• Copy target creature you control.\\n• A target player draws a card.\\n• Deal 3 damage to each creature target player controls.";
const SHIELD: &str = "Name:Test Sea Shroud\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn only_the_targets_creatures_take_damage_including_copies_created_by_earlier_modes() {
    let mut sc = scene();
    let card = sc.card(A, Hand, NAME);
    let giant = sc.card(A, Battlefield, "Test Sudden Giant");
    let other = sc.card(B, Battlefield, "Test Sudden Giant");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("3 damage to each creature target player controls"),
        "{text}"
    );
    s.cast(NAME)
        .respond(engine_core::Response::Pick(vec![0, 2]))
        .target_object(giant)
        .target_player(A);
    let mut save = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut save] {
        g.pass_all();
        assert_eq!(g.st.object(giant).damage_marked, 3);
        assert_eq!(g.st.object(other).damage_marked, 0);
        let token =
            g.st.zones
                .battlefield
                .iter()
                .find(|&&o| g.st.object(o).is_token)
                .unwrap();
        assert_eq!(g.st.object(*token).damage_marked, 3);
        assert_eq!(g.st.player(A).life, 40);
    }
    assert_eq!(s.st.state_hash(), save.st.state_hash());
}
#[test]
fn separate_target_words_and_legality_apply_even_on_empty_boards() {
    for target in [B, C] {
        for protect in [true, false] {
            let mut sc = scene();
            let giant = sc.card(B, Battlefield, "Test Sudden Giant");
            sc.cards(A, Hand, &[NAME, "Test Sea Shroud"]);
            let mut s = Script::new(sc.build());
            let draw = if protect { A } else { target };
            s.cast(NAME)
                .respond(engine_core::Response::Pick(vec![0, 1]))
                .target_player(draw)
                .target_player(target);
            if protect {
                s.cast("Test Sea Shroud").pass_all();
            }
            s.pass_all();
            assert_eq!(s.st.player(draw).drawn_this_turn, 1);
            assert_eq!(s.st.player(target).life, 40);
            assert_eq!(
                s.st.object(giant).damage_marked,
                if target == B && !protect { 3 } else { 0 }
            );
        }
    }
}
#[test]
fn player_scope_needs_one_valid_target_and_no_unrelated_player_list() {
    for bad in [
        BURST.replace("NumDmg$ 3", "NumDmg$ 3 | ValidPlayers$ Player"),
        BURST.replace("NumDmg$ 3", "NumDmg$ 3 | TargetMax$ 2"),
        BURST.replace("ValidCards$ Creature", "ValidCards$ Artifact"),
        BURST.replace("NumDmg$ 3", "NumDmg$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
