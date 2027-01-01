//! D-919. Vary the replacement amount independently of the dealer.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHRINE: &str = "Name:Test Echo Pylon\nManaCost:X 1\nTypes:Enchantment\n\
 K:etbCounter:VERSE:X\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Opponent,Permanent.OppCtrl | ReplaceWith$ Add | Description$ Text.\n\
 SVar:Add:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ ReplaceCount$DamageAmount/Plus.Bonus\nSVar:X:Count$xPaid\nSVar:Bonus:Count$CardCounters.VERSE\nOracle:Text.";
const GUARD: &str = "Name:Test Earth Singer\nManaCost:1\nTypes:Creature Elf\nPT:2/9\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Permanent.OppCtrl,Opponent | IsCombat$ False | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ Total\nSVar:Total:ReplaceCount$DamageAmount/Plus.Base\nSVar:Base:Count$CardPower\nOracle:Text.";
const ADD: &str = "Name:Test New Verse\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ VERSE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Ash\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FUSE: &str = "Name:Test Red Fuse\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Ice Coat\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Second Blaze\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ReplaceWith$ Double | Description$ Text.\n\
 SVar:Double:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHRINE, GUARD, ADD, HIT, FUSE, WARD, DOUBLE], &[]),
        919,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.cards(A, Hand, &["Test Ash"; 4]);
    sc
}

#[test]
fn use_current_counter_count_for_each_recipient_and_each_source() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Echo Pylon", "Test New Verse"]);
    let target = sc.card(B, Battlefield, "Test Earth Singer");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Pylon").x(2).pay().pass_all();
    let id = s.find(A, Battlefield, "Test Echo Pylon").unwrap();
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("number of verse counters")
    );
    s.cast("Test Ash").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 35);
    s.cast("Test New Verse").target_object(id).pay().pass_all();
    s.cast("Test Ash").target_object(target).pay().pass_all();
    assert_eq!(s.st.object(target).damage_marked, 6);
    s.cast("Test Ash").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 37);
}

#[test]
fn distinguish_dealer_from_permanent_adding_damage_and_filter_opposing_sources() {
    for (controller, damage) in [(A, 5), (B, 2)] {
        let mut sc = scene();
        let singer = sc.card(controller, Battlefield, "Test Earth Singer");
        sc.counters(singer, CounterKind::PlusOne, 1);
        let id = sc.card(A, Battlefield, "Test Red Fuse");
        let mut s = Script::new(sc.build());
        s.activate("Test Red Fuse")
            .target_player(B)
            .pay()
            .pass_all();
        assert!(s.events.iter().any(
            |e| matches!(e,Event::DamageDealt{source,amount,..} if *source==id && *amount==damage)
        ));
        assert_eq!(s.st.player(B).damage_received_this_turn, damage);
    }
}

#[test]
fn use_signed_power_before_clamping_the_damage_to_zero() {
    for (sub, expected) in [(0, 5), (2, 3), (3, 2), (6, 0)] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Earth Singer");
        if sub != 0 {
            sc.counters(id, CounterKind::MinusOne, sub);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Ash").target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).damage_received_this_turn, expected);
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            usize::from(expected > 0)
        );
    }
}

#[test]
fn damage_can_be_prevented_before_the_addition_and_its_order_survives_restore() {
    for shield in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Echo Pylon");
        sc.counters(
            id,
            CounterKind::Named(CounterName::new("verse").unwrap()),
            2,
        );
        sc.counters(id, CounterKind::Named(CounterName::new("oil").unwrap()), 3);
        if shield {
            sc.card(A, Hand, "Test Ice Coat");
        } else {
            sc.card(A, Battlefield, "Test Second Blaze");
        }
        let mut s = Script::new(sc.build());
        if shield {
            s.cast("Test Ice Coat").target_player(B).pay().pass_all();
        }
        s.cast("Test Ash").target_player(B).pay().pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        for first in [false, true] {
            let mut x = Script::new(load_json(&save_json(&s.st)).unwrap());
            x.pick("order", |_, o| {
                matches!(o,OptionDesc::Replacement{source,..} if *source==id) == first
            });
            let base = if first { 5 } else { 3 };
            let extra = if first { 0 } else { 2 };
            let expected = if shield {
                if first { 2 } else { 0 }
            } else {
                base * 2 + extra
            };
            assert_eq!(x.st.player(B).damage_received_this_turn, expected);
        }
    }
}

#[test]
fn a_noncombat_addition_cannot_increase_attack_damage() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Earth Singer");
    let mut s = Script::new(sc.build());
    for _ in 0..45 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::EndOfCombat => break,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.player(B).life, 38);
}

#[test]
fn other_variable_replacements_stay_blocked() {
    for card in [
        SHRINE.replace("Counters.VERSE", "Counters.ALL"),
        SHRINE.replace("Counters.VERSE", "Counters.VERSE/Twice"),
        SHRINE.replace("Count$CardCounters.VERSE", "Count$ChosenNumber"),
        SHRINE.replace("Plus.Bonus", "Plus.Missing"),
        GUARD.replace("CardPower", "CardToughness"),
        GUARD.replace("Plus.Base", "Minus.Base"),
        GUARD.replace("Plus.Base", "Plus.Base/Twice"),
        GUARD.replace("Battlefield", "Command"),
        GUARD.replace("VarName$ DamageAmount", "VarName$ CounterNum"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
