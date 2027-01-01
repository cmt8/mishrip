//! D-984. See docs/rules-notes/d984-counter-removal-results.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, mana::ManaType,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LIGHT: &str = "Name:Test Candle Dial\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Remove | TriggerDescription$ Text.\n\
 SVar:Remove:DB$ RemoveCounter | CounterType$ CHARGE | CounterNum$ All | RememberRemoved$ True | SubAbility$ Add\n\
 SVar:Add:DB$ Mana | Produced$ Combo Any | Amount$ Spent | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:Spent:Count$RememberedSize\nOracle:Text.";
const DRAW: &str = "Name:Test Candle Dial\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Remove | TriggerDescription$ Text.\n\
 SVar:Remove:DB$ RemoveCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | RememberRemoved$ True | SubAbility$ Add\n\
 SVar:Add:DB$ Draw | ConditionCheckSVar$ Spent | SubAbility$ Ash\n\
 SVar:Ash:DB$ Sacrifice | ConditionDefined$ Self | ConditionPresent$ Card.counters_EQ0_CHARGE | SubAbility$ Reward\n\
 SVar:Reward:DB$ GainLife | Defined$ You | LifeAmount$ 7 | ConditionDefined$ Self | ConditionPresent$ Card.counters_EQ0_CHARGE | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:Spent:Count$RememberedSize\nOracle:Text.";
const INTO: &str = "Name:Test Candle Dial\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
 SVar:Add:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Remove\n\
 SVar:Remove:DB$ RemoveCounter | ConditionPresent$ Card.Self+counters_GE2_CHARGE | CounterType$ CHARGE | CounterNum$ All | RememberRemoved$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ SetState | Defined$ Self | Mode$ Transform | ConditionCheckSVar$ Spent | ConditionSVarCompare$ GE2 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:Spent:Count$RememberedSize\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Candle Flame\nManaCost:no cost\nTypes:Creature Elemental\nPT:5/5\nOracle:";
const BOUNCE: &str = "Name:Test Candle Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn optional() -> String {
    INTO.replace(
        "SubAbility$ Remove",
        r#"SubAbility$ Gate
SVar:Gate:DB$ Branch | BranchConditionSVar$ Full | TrueSubAbility$ Remove
SVar:Full:Count$Valid Card.Self+counters_GE2_CHARGE"#,
    )
    .replace(
        "ConditionPresent$ Card.Self+counters_GE2_CHARGE",
        "Defined$ Self | Optional$ True",
    )
    .replace("RememberRemoved$ True", "RememberAmount$ True")
    .replace(" | ConditionSVarCompare$ GE2", "")
}
fn dusk(card: &str, n: u32) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, BOUNCE], &[]),
        984,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(B, Hand, "Test Candle Gust");
    let id = sc.card(A, Battlefield, "Test Candle Dial");
    if n > 0 {
        sc.counters(id, C::CHARGE, n);
    }
    sc.counters(id, C::PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    (s, id)
}
#[test]
fn one_color_per_counter_removed_and_other_kinds_stay() {
    let (mut s, id) = dusk(LIGHT, 3);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("number of counters removed this way"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 0);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Allocate(vec![0, 2, 0, 1, 0]));
        let pool = &g.st.player(A).mana_pool;
        assert_eq!(pool.amounts[ManaType::Blue.index()], 2);
        assert_eq!(pool.amounts[ManaType::Red.index()], 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_mana_choice_if_empty_or_the_source_has_left() {
    for n in [0, 3] {
        let (mut s, id) = dusk(LIGHT, n);
        if n > 0 {
            s.pass()
                .cast("Test Candle Gust")
                .target_object(id)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.player(A).mana_pool.amounts.iter().all(|m| *m == 0));
    }
}
#[test]
fn no_draw_without_removal_but_the_empty_check_is_independent() {
    for n in [0, 1, 2] {
        let (mut s, id) = dusk(DRAW, n);
        s.pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(n > 0));
        assert_eq!(s.st.player(A).life, if n <= 1 { 47 } else { 40 });
        assert_eq!(s.find(A, Graveyard, "Test Candle Dial").is_some(), n <= 1);
        if n > 1 {
            assert_eq!(s.st.object(id).counters_of(C::CHARGE), n - 1);
        }
    }
}
#[test]
fn threshold_only_allows_removing_the_whole_group_and_transforming_together() {
    let offer = optional();
    for (card, choice) in [(INTO, None), (&offer, Some(true)), (&offer, Some(false))] {
        for n in [0, 1, 4] {
            let (mut s, id) = dusk(card, n);
            s.pass_all();
            if let Some(accept) = choice
                && n > 0
            {
                s.pick("answer", |_, o| {
                    *o == if accept {
                        OptionDesc::Accept
                    } else {
                        OptionDesc::Decline
                    }
                });
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            let changed = n > 0 && choice != Some(false);
            assert_eq!(s.st.object(id).face, u8::from(changed));
            assert_eq!(
                s.st.object(id).counters_of(C::CHARGE),
                if changed { 0 } else { n + 1 }
            );
            assert_eq!(s.st.object(id).counters_of(C::PlusOne), 2);
        }
    }
}
#[test]
fn unrelated_quantities_unterminated_memory_and_ambiguous_placement_stay_blocked() {
    for bad in [
        LIGHT.replace("Count$RememberedSize", "Count$RememberedNumber"),
        LIGHT.replace("CounterNum$ All", "CounterNum$ Any"),
        LIGHT.replace("RememberRemoved$ True", "RememberRemoved$ False"),
        LIGHT.replace(
            "RememberRemoved$ True",
            "RememberRemoved$ True | RememberAmount$ True",
        ),
        LIGHT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        LIGHT.replace(" | SubAbility$ Clear", ""),
        LIGHT.replace("CounterType$ CHARGE", "CounterType$ Any"),
        LIGHT.replace("CounterNum$ All", "CounterNum$ All | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_targeted_removal_uses_only_the_chosen_kind_and_caps_the_numeric_reward() {
    let value = "Name:Test Candle Melt\nManaCost:0\nTypes:Instant\n\
 A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ M1M1 | CounterNum$ 2 | RememberAmount$ True | SubAbility$ Gain | SpellDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ N | SubAbility$ End\n\
 SVar:N:Count$RememberedNumber\nSVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    for n in [0, 1, 3] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[value], &[]),
            984,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        let id = sc.card(B, Battlefield, "Forest");
        sc.card(A, Hand, "Test Candle Melt");
        if n > 0 {
            sc.counters(id, C::MinusOne, n);
        }
        sc.counters(id, C::CHARGE, 4);
        let mut s = Script::new(sc.build());
        s.cast("Test Candle Melt")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.st.player(A).life, 40 + n.min(2) as i32);
        assert_eq!(
            s.st.object(id).counters_of(C::MinusOne),
            n.saturating_sub(2)
        );
        assert_eq!(s.st.object(id).counters_of(C::CHARGE), 4);
    }
}

#[test]
fn later_instructions_still_read_the_original_result_after_another_placement() {
    let alternate=LIGHT.replace("Mana | Produced$ Combo Any | Amount$ Spent | SubAbility$ Clear",r#"PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 2 | ConditionCheckSVar$ Spent | ConditionSVarCompare$ EQ0 | SubAbility$ Draw
SVar:Draw:DB$ Draw | ConditionCheckSVar$ Spent | ConditionSVarCompare$ EQ0 | SubAbility$ Gain
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 5 | ConditionCheckSVar$ Spent | SubAbility$ Clear"#);
    for n in [0, 2] {
        let (mut s, id) = dusk(&alternate, n);
        s.pass_all();
        assert_eq!(s.st.object(id).counters_of(C::CHARGE), 2 - n);
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(n == 0));
        assert_eq!(s.st.player(A).life, if n == 0 { 40 } else { 45 });
    }
}
