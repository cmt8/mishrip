//! D-261. Distinct quantities read at different points in resolution.
//! Invented scripts. Rules in docs/rules-notes/d261-multiple-amounts.md.

use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SMALL: &str = "Name:Test Doe\nManaCost:1\nTypes:Creature Elk\nPT:1/2\nOracle:Text.";
const BIG: &str = "Name:Test Stag\nManaCost:2\nTypes:Creature Elk\nPT:5/3\nOracle:Text.";
const COUNTS: &str = "Name:Test Census\nManaCost:0\nTypes:Instant\n\
    A:SP$ Draw | NumCards$ N | SubAbility$ Heal | SpellDescription$ Text.\n\
    SVar:N:Count$Valid Creature.YouCtrl\n\
    SVar:Heal:DB$ GainLife | LifeAmount$ M\n\
    SVar:M:Count$Valid Creature.YouCtrl+powerGE4/Times.4\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut list = vec![SMALL, BIG];
    list.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&list, &[]),
        261,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}

#[test]
fn an_independent_count_can_include_a_different_subset() {
    let mut sc = setup(&[COUNTS]);
    sc.cards(A, Zone::Battlefield, &["Test Doe", "Test Stag", "Test Doe"]);
    sc.card(B, Zone::Battlefield, "Test Stag");
    sc.card(A, Zone::Hand, "Test Census");
    let mut s = Script::new(sc.build());
    s.cast("Test Census").pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 3);
    assert_eq!(s.st.player(A).life, 24);
}

#[test]
fn one_count_is_frozen_and_another_counts_the_cards_just_drawn() {
    let spell = COUNTS
        .replace(
            "Valid Creature.YouCtrl+powerGE4/Times.4",
            "ValidHand Card.YouOwn/Times.2",
        )
        .replace("Valid Creature.YouCtrl", "ValidHand Card.YouOwn")
        .replace("LifeAmount$ M", "LifeAmount$ M | SubAbility$ Lose")
        .replace(
            "Oracle:Text.",
            "SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ N\nOracle:Text.",
        );
    let mut sc = setup(&[&spell]);
    sc.cards(A, Zone::Hand, &["Test Census", "Test Doe", "Test Stag"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Census").pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 4);
    // The first use of N saw two cards. M then sees four.
    assert_eq!(s.st.player(A).life, 20 + 8 - 2);
}

#[test]
fn a_signed_pair_reads_the_source_once_including_its_last_known_values() {
    let source = "Name:Test Mirror\nManaCost:1\nTypes:Creature Illusion\nPT:-2/5\n\
        A:AB$ Animate | Cost$ 1 | ValidTgts$ Creature.Other | Power$ P | Toughness$ Q | SpellDescription$ Text.\n\
        SVar:P:Count$CardPower\nSVar:Q:Count$CardToughness\nOracle:Text.";
    let remove = "Name:Test Vanish\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
    for before in [true, false] {
        let mut sc = setup(&[source, remove]);
        let host = sc.card(A, Zone::Battlefield, "Test Mirror");
        let target = sc.card(A, Zone::Battlefield, "Test Doe");
        sc.card(A, Zone::Battlefield, "Forest");
        sc.card(A, Zone::Hand, "Test Vanish");
        let mut s = Script::new(sc.build());
        s.activate("Test Mirror").target_object(target).pay();
        if before {
            s.cast("Test Vanish").target_object(host).pass_all();
        }
        s.pass_all();
        if !before {
            s.cast("Test Vanish").target_object(host).pass_all();
        }
        let c = chars(&s.st, target);
        assert_eq!((c.power, c.toughness), (Some(-2), Some(5)));
    }
}

#[test]
fn a_second_shared_binding_still_blocks() {
    let spell = COUNTS
        .replace("LifeAmount$ M", "LifeAmount$ M | SubAbility$ Lose")
        .replace(
            "Oracle:Text.",
            "SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ M\nOracle:Text.",
        );
    assert!(
        forge_test_blockers(&spell)
            .iter()
            .any(|s| s == "expr:two-variables")
    );
}

#[test]
fn the_first_amount_limits_the_choice_the_second_uses_the_number_moved() {
    use engine_core::{Event, Response};
    let spell = "Name:Test Exchange\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | ChangeType$ Card | ChangeNum$ N | RememberChanged$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
        SVar:N:Count$ValidHand Card.YouOwn\n\
        SVar:Draw:DB$ Draw | NumCards$ M | SubAbility$ Forget\n\
        SVar:M:Count$RememberedSize/Plus.1\n\
        SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Put any number of cards from your hand on the bottom of your library.";
    for n in 0..=2 {
        let mut sc = setup(&[spell]);
        sc.cards(A, Zone::Hand, &["Test Exchange", "Test Doe", "Test Stag"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Exchange").pass_all();
        s.respond(Response::Pick((0..n).collect()));
        if n == 2 {
            s.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), n + 1);
        assert_eq!(s.st.zones.hands[0].len(), 3);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert!(
            s.st.zones.libraries[0][..n]
                .iter()
                .all(|id| s.name(*id).starts_with("Test "))
        );
    }
}

// D-1518. A single symmetric bonus can be the second amount.
const CHANGE: &str = "Name:Test Winter Herd\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Draw | NumCards$ X | SubAbility$ Herd | SpellDescription$ Text.\n\
SVar:Herd:DB$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +Y | NumDef$ +Y\n\
SVar:X:Count$Valid Creature.powerGE4+YouCtrl\nSVar:Y:Count$ValidHand Card.YouOwn\nOracle:Text.";
#[test]
fn a_shared_boost_counts_the_hand_after_drawing_then_stays_fixed() {
    for have_big in [false, true] {
        let mut sc = setup(&[CHANGE, COUNTS]);
        sc.cards(A, Zone::Hand, &["Test Winter Herd", "Test Census"]);
        let own = sc.card(A, Zone::Battlefield, "Test Doe");
        let other = sc.card(B, Zone::Battlefield, "Test Stag");
        if have_big {
            sc.card(A, Zone::Battlefield, "Test Stag");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Winter Herd").pay().pass_all();
        let n = if have_big { 2 } else { 1 };
        assert_eq!(s.st.zones.hands[0].len(), n);
        let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            let stats = |s: &Script, id| {
                let c = chars(&s.st, id);
                (c.power, c.toughness)
            };
            let boosted = (Some(1 + n as i32), Some(2 + n as i32));
            assert_eq!(stats(g, own), boosted);
            assert_eq!(stats(g, other), (Some(5), Some(3)));
            g.cast("Test Census").pay();
            assert_eq!(g.st.zones.hands[0].len(), n - 1);
            assert_eq!(stats(g, own), boosted);
            g.pass_all();
            assert_eq!(stats(g, own), boosted);
        }
        assert_eq!(harness::save_json(&s.st), harness::save_json(&replay.st));
    }
}
