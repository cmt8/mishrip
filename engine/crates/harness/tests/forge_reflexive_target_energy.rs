//! D-2482. CR 107.14, 118.3, 118.5, 202.3, 603.12, 608.2b, 400.7.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Arc Bear";
const BEAR:&str="Name:Test Arc Bear
ManaCost:0
Types:Artifact Creature Bear
PT:3/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Charge | TriggerDescription$ Text.
SVar:Charge:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 4
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:DB$ ImmediateTrigger | RememberObjects$ Targeted | ValidTgts$ Permanent.nonLand | UnlessCost$ PayEnergy<X> | UnlessPayer$ You | UnlessSwitched$ True | Execute$ Break | TriggerDescription$ Text.
SVar:Break:DB$ Destroy | Defined$ DelayTriggerRememberedLKI
SVar:X:Targeted$CardManaCost
Oracle:Text.";
const COG: &str = "Name:Test Arc Cog\nManaCost:3\nTypes:Artifact\nOracle:";
const X: &str = "Name:Test Arc Gear\nManaCost:X\nTypes:Artifact\nOracle:";
const BIG: &str = "Name:Test Arc Rotor\nManaCost:5\nTypes:Artifact\nOracle:";
const CUT: &str = "Name:Test Arc Cutter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Arc Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Arc Screen\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Permanent.nonLand | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const BLINK:&str="Name:Test Arc Loop
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Clean
SVar:Clean:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn scene(name: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BEAR, COG, X, BIG, CUT, STOP, WARD, BLINK], &[]),
        2482,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let target = sc.card(B, Battlefield, name);
    sc.card(B, Battlefield, "Island");
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Arc Cutter",
            "Test Arc Cutter",
            "Test Arc Halt",
            "Test Arc Loop",
        ],
    );
    sc.card(B, Hand, "Test Arc Screen");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("mana value") && text.to_lowercase().contains("when you do"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all().pass_all();
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 4);
    s.cast("Test Arc Cutter").target(NAME).pay().pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(target)
        }]
    );
    s.target_object(target);
    (s, target)
}
#[test]
fn a_target_is_chosen_even_if_the_price_is_impossible() {
    let (mut s, id) = scene("Test Arc Rotor");
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(id).zone, Battlefield);
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 4);
}
#[test]
fn an_illegal_target_prevents_payment() {
    let (mut s, id) = scene("Test Arc Cog");
    s.pass()
        .cast("Test Arc Screen")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 4);
}
#[test]
fn a_zero_price_still_needs_a_decision() {
    for accept in [true, false] {
        let (mut s, _) = scene("Test Arc Gear");
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("zero payment", |_, o| {
            matches!(o, OptionDesc::Accept) == accept
        });
        assert_eq!(s.st.stack.len(), usize::from(accept));
        if accept {
            s.pass_all();
        }
        assert_eq!(s.find(B, Graveyard, "Test Arc Gear").is_some(), accept);
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 4);
    }
}
#[test]
fn the_second_trigger_has_no_target_and_tracks_only_the_same_permanent() {
    for response in ["hexproof", "counter", "blink"] {
        let (mut s, id) = scene("Test Arc Cog");
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pick(
                "pay three",
                |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.energy==3),
            );
            assert_eq!(g.st.player(A).counters_of(CounterKind::ENERGY), 1);
            assert_eq!(g.st.stack.len(), 1);
            assert!(g.st.stack[0].targets.iter().all(Vec::is_empty));
            let trigger = g.st.stack[0].id;
            match response {
                "hexproof" => {
                    g.pass()
                        .cast("Test Arc Screen")
                        .target_object(id)
                        .pay()
                        .pass_all()
                        .pass_all();
                    assert!(g.find(B, Graveyard, "Test Arc Cog").is_some());
                }
                "counter" => {
                    g.cast("Test Arc Halt")
                        .target_object(trigger)
                        .pay()
                        .pass_all();
                    assert_eq!(g.st.object(id).zone, Battlefield);
                }
                _ => {
                    g.cast("Test Arc Loop")
                        .target_object(id)
                        .pay()
                        .pass_all()
                        .pass_all();
                    assert_ne!(g.find(B, Battlefield, "Test Arc Cog").unwrap(), id);
                }
            }
            assert_eq!(g.st.player(A).counters_of(CounterKind::ENERGY), 1);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn reject_other_prices_and_retargeted_or_redefined_followups() {
    for (from, to) in [
        ("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        ("UnlessSwitched$ True", "UnlessSwitched$ False"),
        ("Targeted$CardManaCost", "Targeted$CardPower"),
        ("RememberObjects$ Targeted", "RememberObjects$ Self"),
        ("Defined$ DelayTriggerRememberedLKI", "ValidTgts$ Permanent"),
    ] {
        assert!(
            !forge_test_blockers(&BEAR.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}

// D-2741. The direct payoff shares the payment, without a second trigger.
mod control {
    use super::*;
    use engine_core::layers::chars;
    const SPELL: &str = "Name:Test Acquire\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 4 | SubAbility$ Offer | SpellDescription$ Text.\n\
    SVar:Offer:DB$ GainControl | ValidTgts$ Artifact,Creature | UnlessCost$ PayEnergy<X> | UnlessPayer$ You | UnlessSwitched$ True\n\
    SVar:X:Targeted$CardManaCost\nOracle:Text.";
    const DOUBLE: &str = "Name:Test Battery\nManaCost:1\nTypes:Artifact\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Double | Description$ Text.\n\
    SVar:Double:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
    const MASK: &str = "Name:Test Arc Mask\nManaCost:5\nTypes:Creature Shapeshifter\nPT:1/3\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    const CUB: &str = "Name:Test Arc Cub\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
    fn cast(name: &str, energy: u32, doubled: bool) -> (Script, ObjectId) {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[SPELL, COG, BIG, X, CUB, MASK, BLINK, WARD, DOUBLE], &[]),
            2741,
        );
        sc.turn(A, Step::PostcombatMain);
        sc.library(A, "Island", 5);
        sc.library(B, "Island", 5);
        if energy > 0 {
            sc.st.players[A.index()]
                .counters
                .insert(CounterKind::ENERGY, energy);
        }
        if doubled {
            sc.card(A, Battlefield, "Test Battery");
        }
        let id = sc.card(B, Battlefield, name);
        sc.card(B, Battlefield, "Test Arc Cub");
        sc.card(A, Hand, "Test Acquire");
        sc.cards(B, Hand, &["Test Arc Loop", "Test Arc Screen"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Acquire").unwrap())).join(" ");
        assert!(
            text.contains("mana value") && text.contains("gain control"),
            "{text}"
        );
        s.cast("Test Acquire").target_object(id).pay();
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), energy);
        (s, id)
    }
    fn pay(s: &mut Script, n: u32) {
        assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
        s.pick("pay", |_, o| {
            matches!(o,OptionDesc::PayCost{cost} if cost.energy==n)
                || n == 0 && *o == OptionDesc::Accept
        });
        assert!(s.st.stack.is_empty());
    }
    #[test]
    fn direct_control_can_use_old_or_doubled_energy_and_survives_cleanup() {
        for (energy, double, available) in [(0, false, 4), (1, false, 5), (0, true, 8)] {
            let (mut s, id) = cast("Test Arc Rotor", energy, double);
            s.pass_all();
            assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), available);
            if available < 5 {
                assert_eq!(s.kind(), ChoiceKind::Priority);
                assert_eq!(chars(&s.st, id).controller, B);
            } else {
                let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
                for g in [&mut s, &mut saved] {
                    pay(g, 5);
                    assert_eq!(
                        g.st.player(A).counters_of(CounterKind::ENERGY),
                        available - 5
                    );
                    g.pass_all().pass_all();
                    assert_eq!(g.st.turn.step, Step::Upkeep);
                    assert_eq!(chars(&g.st, id).controller, A);
                    assert_eq!(g.st.object(id).owner, B);
                }
                assert_eq!(s.st.state_hash(), saved.st.state_hash());
            }
        }
    }
    #[test]
    fn paying_zero_and_declining_have_different_results() {
        for name in ["Test Arc Gear", "Test Arc Cog"] {
            for accept in [true, false] {
                let (mut s, id) = cast(name, 0, false);
                s.pass_all();
                let n = if name == "Test Arc Gear" { 0 } else { 3 };
                if accept {
                    pay(&mut s, n);
                } else {
                    s.pick("decline", |_, o| *o == OptionDesc::Decline);
                }
                assert_eq!(chars(&s.st, id).controller, if accept { A } else { B });
                assert_eq!(
                    s.st.player(A).counters_of(CounterKind::ENERGY),
                    if accept { 4 - n } else { 4 }
                );
            }
        }
    }
    #[test]
    fn blink_and_hexproof_prevent_the_energy_gain() {
        for answer in ["Test Arc Loop", "Test Arc Screen"] {
            let (mut s, id) = cast("Test Arc Cog", 1, false);
            s.pass()
                .cast(answer)
                .target_object(id)
                .pay()
                .pass_all()
                .pass_all();
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 1);
            assert!(s.find(B, Battlefield, "Test Arc Cog").is_some());
        }
    }
    #[test]
    fn use_the_targets_current_mana_value_after_a_copy_effect() {
        let (mut s, id) = cast("Test Arc Mask", 0, false);
        s.pass()
            .activate("Test Arc Mask")
            .target("Test Arc Cub")
            .pay()
            .pass_all()
            .pass_all();
        pay(&mut s, 2);
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 2);
        assert_eq!(chars(&s.st, id).controller, A);
    }
    #[test]
    fn altered_price_quantity_duration_and_payer_are_rejected() {
        for bad in [
            SPELL.replace("Targeted$CardManaCost", "Targeted$CardPower"),
            SPELL.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
            SPELL.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
            SPELL.replace("UnlessCost$", "LoseControl$ EOT | UnlessCost$"),
            SPELL.replace("UnlessCost$", "TargetMax$ 2 | UnlessCost$"),
            SPELL.replace("ENERGY", "POISON"),
        ] {
            assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
        }
    }
}
