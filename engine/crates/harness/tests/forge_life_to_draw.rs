//! D-536. See docs/rules-notes/d536-life-to-draw.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GEAR: &str = "Name:Test Ghost Visor\nManaCost:2\nTypes:Artifact Equipment\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.AttachedBy | Execute$ Price | TriggerDescription$ Text.\n\
SVar:Price:AB$ Draw | Cost$ PayLife<X> | NumCards$ X\nSVar:X:TriggeredCard$CardPower\nOracle:Text.";
const LENS: &str = "Name:Test Pain Lens\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Price | TriggerDescription$ Text.\n\
SVar:Price:AB$ Draw | Cost$ PayLife<X> | NumCards$ X\nSVar:X:PlayerCountRegisteredOpponents$HasPropertywasDealtCombatDamageThisTurn\nOracle:Text.";
const CAT: &str = "Name:Test Large Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/1\nOracle:";
const KILL: &str = "Name:Test Snap Chill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GEAR, LENS, CAT, KILL], &[]),
        536,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn pay(s: &mut Script, n: u32) {
    let life = s.st.player(A).life;
    let hand = s.st.zones.hands[A.index()].len();
    s.pick(
        "pay life",
        |_, o| matches!(o,OptionDesc::PayCost{cost}if cost.life==n),
    );
    assert_eq!(s.st.player(A).life, life - n as i32);
    assert_eq!(s.st.zones.hands[A.index()].len(), hand + n as usize);
}
#[test]
fn cr_608_2h_calculate_leaving_power_with_counters_once() {
    for life in [3, 12] {
        let mut sc = setup();
        sc.life(A, life);
        let cat = sc.card(A, Battlefield, "Test Large Cat");
        sc.counters(cat, card_model::CounterKind::PlusOne, 1);
        let gear = sc.card(A, Battlefield, "Test Ghost Visor");
        sc.attach(gear, cat);
        sc.card(A, Hand, "Test Snap Chill");
        let mut s = Script::new(sc.build());
        s.cast("Test Snap Chill")
            .target_object(cat)
            .pass_all()
            .pass_all();
        if life == 3 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).life, life);
        } else {
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            pay(&mut s, 4);
            pay(&mut replay, 4);
            assert_eq!(save_json(&s.st), save_json(&replay.st));
        }
    }
}
#[test]
fn cr_800_4i_include_an_eliminated_opponent_once() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Pain Lens");
    for _ in 0..3 {
        sc.card(A, Battlefield, "Test Large Cat");
    }
    sc.life(B, 1);
    let mut s = Script::new(sc.build());
    let mut attackers = [B, C, C].into_iter();
    for _ in 0..150 {
        if s.has(|_, o| matches!(o, OptionDesc::PayCost { .. })) {
            assert!(s.st.player(B).has_lost);
            pay(&mut s, 2);
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                if let Some(enemy) = attackers.next() {
                    s.pick(
                        "attack",
                        |_, o| matches!(o,OptionDesc::Attack{defender,..}if *defender==enemy),
                    );
                } else {
                    s.respond(Response::Pick(vec![]));
                }
            }
            ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass();
            }
            k => panic!("{k:?}"),
        }
    }
    panic!("no postcombat payment");
}
#[test]
fn reject_a_mismatched_draw_or_unsupported_trigger_amount() {
    for text in [
        LENS.replace("NumCards$ X", "NumCards$ 2"),
        GEAR.replace("TriggeredCard$CardPower", "TriggeredCard$CardToughness"),
        GEAR.replace("NumCards$ X", "NumCards$ X | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
