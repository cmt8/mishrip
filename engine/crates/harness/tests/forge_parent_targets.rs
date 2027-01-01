//! D-212, referring back to a target. Invented cards in Forge
//! syntax. See docs/rules-notes/d212-parent-target.md.

use card_model::CounterKind;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KNIGHT: &str =
    "Name:Test Guild Knight\nManaCost:2 R\nTypes:Artifact Creature Knight\nPT:2/3\nOracle:";
const TAKE: &str = "Name:Test Guild Transfer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Guild Raid\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn spell(text: &str) -> String {
    format!("Name:Test Guild Contract\nManaCost:0\nTypes:Instant\nA:SP$ {text}\nOracle:Text.")
}
fn game(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KNIGHT, TAKE, REMOVE, &spell(text)], &[]),
        212,
    );
    sc.library(A, "Forest", 10);
    sc.library(B, "Forest", 10);
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Guild Contract");
    sc
}

#[test]
fn cr_608_2b_new_shroud_does_not_require_another_legality_check() {
    let mut sc = game(
        "Pump | ValidTgts$ Creature | KW$ Shroud | SubAbility$ Again | SpellDescription$ Text.\n\
        SVar:Again:DB$ Untap | Defined$ ParentTarget",
    );
    let id = sc.card(B, Battlefield, "Test Guild Knight");
    sc.tapped(id);
    let mut s = Script::new(sc.build());
    s.cast("Test Guild Contract").target_object(id).pass_all();
    assert!(chars(&s.st, id).has(card_model::Keyword::Shroud));
    assert!(!s.st.object(id).tapped);
}

#[test]
fn cr_608_2b_the_nearest_unconditional_target_is_the_player_who_drew() {
    let sc = game(
        "DealDamage | ValidTgts$ Any | NumDmg$ 2 | SubAbility$ Cards | SpellDescription$ Text.\n\
        SVar:Cards:DB$ Draw | ValidTgts$ Player | NumCards$ 1 | SubAbility$ Gain\n\
        SVar:Gain:DB$ GainLife | Defined$ ParentTarget | LifeAmount$ 4",
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Guild Contract")
        .target_player(A)
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 44);
    assert_eq!(s.st.zones.list(Hand, B).len(), 1);
}

#[test]
fn cr_400_7j_find_the_new_permanent() {
    let mut sc = game(
        "ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SubAbility$ Mark | SpellDescription$ Text.\n\
        SVar:Mark:DB$ PutCounter | Defined$ ParentTarget | CounterType$ P1P1 | CounterNum$ 2",
    );
    let old = sc.card(A, Graveyard, "Test Guild Knight");
    let mut s = Script::new(sc.build());
    s.cast("Test Guild Contract").target_object(old).pass_all();
    let new = s.find(A, Battlefield, "Test Guild Knight").unwrap();
    assert_ne!(old, new);
    assert_eq!(chars(&s.st, new).power, Some(4));
}

#[test]
fn cr_608_2h_destroyed_creatures_last_controller() {
    let mut sc = game(
        "Destroy | ValidTgts$ Creature | SubAbility$ Burn | SpellDescription$ Text.\n\
        SVar:Burn:DB$ DealDamage | Defined$ ParentTargetedController | NumDmg$ 3",
    );
    let id = sc.card(B, Battlefield, "Test Guild Knight");
    sc.card(A, Hand, "Test Guild Transfer");
    let mut s = Script::new(sc.build());
    s.cast("Test Guild Contract")
        .target_object(id)
        .cast("Test Guild Transfer")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Guild Knight").is_some());
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr_122_1_counters_now_and_before_moving() {
    for (action, kind, gain) in [
        ("PutCounter | CounterType$ P1P1 | CounterNum$ 2", "P1P1", 3),
        (
            "ChangeZone | Origin$ Battlefield | Destination$ Exile",
            "ALL",
            5,
        ),
    ] {
        let mut sc = game(&format!(
            "{action} | ValidTgts$ Creature | SubAbility$ Gain | SpellDescription$ Text.\n\
            SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:Targeted$CardCounters.{kind}"
        ));
        let id = sc.card(B, Battlefield, "Test Guild Knight");
        sc.counters(id, CounterKind::CHARGE, 4);
        sc.counters(id, CounterKind::PlusOne, 1);
        let mut s = Script::new(sc.build());
        s.cast("Test Guild Contract").target_object(id).pass_all();
        assert_eq!(s.st.player(A).life, 40 + gain);
    }
}

#[test]
fn cr_608_2b_count_only_the_permanent_that_was_exiled() {
    for legal in [true, false] {
        let mut sc = game(
            "ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | SubAbility$ Mark | SpellDescription$ Text.\n\
            SVar:Mark:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ X\n\
            SVar:X:ParentTargeted$CardManaCost",
        );
        let first = sc.card(B, Battlefield, "Test Guild Knight");
        let second = sc.card(A, Battlefield, "Test Guild Knight");
        sc.card(A, Hand, "Test Guild Raid");
        let mut s = Script::new(sc.build());
        s.cast("Test Guild Contract")
            .target_object(first)
            .target_object(second);
        if !legal {
            s.cast("Test Guild Raid").target_object(first).pass_all();
        }
        s.pass_all();
        assert_eq!(chars(&s.st, second).power, Some(if legal { 5 } else { 2 }));
    }
}

#[test]
fn cr_608_2h_damage_reads_the_parents_counters_or_power() {
    for (what, n) in [("CardCounters.P1P1", 2), ("CardPower/Times.2", 8)] {
        let mut sc = game(&format!(
            "PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Hit | SpellDescription$ Text.\n\
            SVar:Hit:DB$ DealDamage | DamageSource$ ParentTarget | ValidTgts$ Player | NumDmg$ X\n\
            SVar:X:ParentTargeted${what}"
        ));
        let id = sc.card(A, Battlefield, "Test Guild Knight");
        let mut s = Script::new(sc.build());
        s.cast("Test Guild Contract")
            .target_object(id)
            .target_player(B)
            .pass_all();
        assert_eq!(s.st.player(B).life, 40 - n);
    }
}

#[test]
fn refuse_unsupported_parent_slots_and_references() {
    for text in [
        "Tap | Defined$ ParentTarget",
        "Tap | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SubAbility$ More\nSVar:More:DB$ Untap | Defined$ ParentTarget",
        "Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ More\nSVar:More:DB$ Untap | Defined$ ParentTarget",
        "ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SubAbility$ More\nSVar:More:DB$ Untap | Defined$ ParentTarget",
        "DealDamage | ValidTgts$ Player | NumDmg$ X\nSVar:X:Targeted$CardCounters.ALL",
        "DealDamage | ValidTgts$ Creature | NumDmg$ X\nSVar:X:ParentTargeted$CardCounters.ALL",
        "Tap | ValidTgts$ Creature | SubAbility$ More\nSVar:More:DB$ Untap | Defined$ ParentTarget.attacking",
    ] {
        assert!(!forge_test_blockers(&spell(text)).is_empty(), "{text}");
    }
}
