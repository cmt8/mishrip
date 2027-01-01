//! D-945. See docs/rules-notes/d945-stun-prohibitions.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const WARD: &str = "Name:Test Frost Ward\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ RemoveCounter | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const CRAB: &str = "Name:Test Frost Crab\nManaCost:2\nTypes:Creature Crab\nPT:1/4\nOracle:Text.";
const UNTAP: &str = "Name:Test Crack Ice\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Thaw\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ All | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const MOVER: &str = "Name:Test Frost Gate\nManaCost:2\nTypes:Artifact\nA:AB$ MoveCounter | Cost$ 0 | Source$ Self | ValidTgts$ Creature | CounterType$ STUN | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Winter Gem\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ SubCounter<1/STUN> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Winter Altar\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ RemoveAnyCounter<1/Any/Permanent> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Winter Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ SubCounter<1/STUN> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Smoke\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut scripts = vec![WARD, CRAB, UNTAP, BOUNCE];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        945,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_122_1d_614_6_the_untap_is_replaced_even_when_removal_cannot_happen() {
    let mut sc = setup(&[]);
    let ward = sc.card(B, Field, "Test Frost Ward");
    let crab = sc.card(A, Field, "Test Frost Crab");
    sc.counters(crab, C::STUN, 1);
    sc.tapped(crab);
    sc.cards(
        A,
        Hand,
        &[
            "Test Crack Ice",
            "Test Wind",
            "Test Crack Ice",
            "Test Crack Ice",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(ward)).join(" ");
    assert!(
        text.contains("Stun counters can't be removed from permanents your opponents control"),
        "{text}"
    );
    s.cast("Test Crack Ice")
        .target_object(crab)
        .pay()
        .pass_all();
    assert!(s.st.object(crab).tapped);
    assert_eq!(s.st.object(crab).counters_of(C::STUN), 1);
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 0);
    s.cast("Test Wind").target_object(ward).pay().pass_all();
    s.cast("Test Crack Ice")
        .target_object(crab)
        .pay()
        .pass_all();
    assert!(s.st.object(crab).tapped);
    assert_eq!(s.st.object(crab).counters_of(C::STUN), 0);
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 1);
    s.cast("Test Crack Ice")
        .target_object(crab)
        .pay()
        .pass_all();
    assert!(!s.st.object(crab).tapped);
}

#[test]
fn cr_614_17_the_prohibition_checks_who_controls_the_affected_permanent() {
    let mut sc = setup(&[CLEAR]);
    sc.card(B, Field, "Test Frost Ward");
    let mine = sc.card(A, Field, "Test Frost Crab");
    let theirs = sc.card(B, Field, "Test Frost Crab");
    for crab in [mine, theirs] {
        sc.counters(crab, C::STUN, 2);
        sc.counters(crab, C::CHARGE, 3);
    }
    sc.cards(A, Hand, &["Test Thaw"; 2]);
    let mut s = Script::new(sc.build());
    for crab in [mine, theirs] {
        s.cast("Test Thaw").target_object(crab).pay().pass_all();
        assert_eq!(s.st.object(crab).counters_of(C::CHARGE), 0);
    }
    assert_eq!(s.st.object(mine).counters_of(C::STUN), 2);
    assert_eq!(s.st.object(theirs).counters_of(C::STUN), 0);
}

#[test]
fn cr_118_3_a_prohibited_removal_pays_neither_normal_nor_mana_ability_costs() {
    let mut sc = setup(&[GIFT, ALTAR, LENS, SPELL]);
    let ward = sc.card(B, Field, "Test Frost Ward");
    let gem = sc.card(A, Field, "Test Winter Gem");
    let lens = sc.card(A, Field, "Test Winter Lens");
    let altar = sc.card(A, Field, "Test Winter Altar");
    sc.counters(gem, C::STUN, 1);
    sc.counters(lens, C::STUN, 1);
    sc.cards(A, Hand, &["Test Smoke", "Test Wind"]);
    let mut s = Script::new(sc.build());
    for allowed in [false, true] {
        assert_eq!(s.can_cast("Test Smoke"), allowed);
        for obj in [altar, gem] {
            assert_eq!(
                s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==obj)),
                allowed
            );
        }
        if !allowed {
            s.cast("Test Wind").target_object(ward).pay().pass_all();
        }
    }
    s.cast("Test Smoke").pay().pass_all();
    assert_eq!(s.st.object(lens).counters_of(C::STUN), 0);
}

#[test]
fn cr_122_5_an_immovable_counter_is_not_created_on_the_recipient() {
    for blocked in [false, true] {
        let mut sc = setup(&[MOVER]);
        if blocked {
            sc.card(B, Field, "Test Frost Ward");
        }
        let gate = sc.card(A, Field, "Test Frost Gate");
        let crab = sc.card(A, Field, "Test Frost Crab");
        sc.counters(gate, C::STUN, 1);
        let mut s = Script::new(sc.build());
        s.activate("Test Frost Gate").target_object(crab).pass_all();
        assert_eq!(s.st.object(gate).counters_of(C::STUN), u32::from(blocked));
        assert_eq!(s.st.object(crab).counters_of(C::STUN), u32::from(!blocked));
    }
}

#[test]
fn cr_608_2d_addition_is_still_possible_and_adjustment_cannot_remove() {
    let charge = "Name:Test Winter Dial\nManaCost:0\nTypes:Artifact\n\
    A:AB$ PutCounter | Cost$ T | ValidTgts$ Permanent,Player | CounterType$ ExistingCounter | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let change = "Name:Test Winter Tilt\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Switch | TriggerDescription$ Text.\n\
    SVar:Switch:DB$ AddOrRemoveCounter | ValidTgts$ Permanent | EachExistingCounter$ True | CounterNum$ 1\nOracle:Text.";
    let mut sc = setup(&[charge, change]);
    sc.card(B, Field, "Test Frost Ward");
    sc.card(A, Field, "Test Winter Dial");
    let crab = sc.card(A, Field, "Test Frost Crab");
    sc.counters(crab, C::STUN, 1);
    sc.card(A, Hand, "Test Winter Tilt");
    let mut s = Script::new(sc.build());
    s.activate("Test Winter Dial")
        .target_object(crab)
        .pass_all();
    assert_eq!(s.st.object(crab).counters_of(C::STUN), 2);
    s.cast("Test Winter Tilt")
        .pay()
        .pass_all()
        .target_object(crab)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(crab).counters_of(C::STUN), 3);
}

#[test]
fn unsupported_kinds_zones_conditions_and_scopes_stay_blocked() {
    for card in [
        WARD.replace("STUN", "SHIELD"),
        WARD.replace("Permanent.OppCtrl", "Creature.OppCtrl"),
        WARD.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        WARD.replace("Layer$ CantHappen", "Layer$ CantHappen | Result$ LT1"),
        WARD.replace(
            "Layer$ CantHappen",
            "Layer$ CantHappen | FutureConstraint$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
