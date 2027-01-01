//! D-406. Invented scripts. See docs/rules-notes/d406-attack-trigger-tap-costs.md.
use card_model::CounterKind;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOWL: &str = "Name:Test Howl\nManaCost:1 G\nTypes:Creature Wolf\nPT:2/3\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Rally | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Rally:AB$ Pump | Defined$ Self | Cost$ tapXType<X/Wolf> | NumAtt$ +X | SubAbility$ Burst\n\
SVar:Burst:DB$ DealDamage | NumDmg$ X | Defined$ TriggeredDefender.Opponent & Valid Planeswalker.TriggeredDefender\n\
SVar:X:Count$xPaid\nOracle:Text.";
const WOLF: &str = "Name:Test Pup\nManaCost:1\nTypes:Creature Wolf\nPT:1/1\nOracle:";
const SHIELD: &str = "Name:Test Bastion\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Gap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";

fn setup(walker: bool, vigilance: bool) -> (Script, ObjectId, ObjectId, Vec<ObjectId>) {
    let card = if vigilance {
        HOWL.replace("PT:2/3", "PT:2/3\nK:Vigilance")
    } else {
        HOWL.to_owned()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&card, WOLF, SHIELD, KILL], &[]),
        406,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Howl");
    sc.card(A, Hand, "Test Gap");
    let pw = sc.card(C, Battlefield, "Test Bastion");
    sc.counters(pw, CounterKind::LOYALTY, 6);
    let mut pack = Vec::new();
    for _ in 0..2 {
        let pup = sc.card(A, Battlefield, "Test Pup");
        sc.sick(pup);
        pack.push(pup);
    }
    let tired = sc.card(A, Battlefield, "Test Pup");
    sc.tapped(tired);
    sc.card(B, Battlefield, "Test Pup");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let attack = if walker {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker: pw,
        }
    } else {
        OptionDesc::Attack {
            attacker,
            defender: B,
        }
    };
    s.pass_all().pick("attack", |_, o| *o == attack);
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(Vec::new()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    (s, attacker, pw, pack)
}

fn pay(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
}
#[test]
fn cr_107_3f_choose_x_on_resolution_pump_and_deal_without_targeting() {
    for walker in [false, true] {
        let (mut s, id, pw, pack) = setup(walker, false);
        pay(&mut s);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        for &card in &pack {
            assert!(s.options().contains(&OptionDesc::Card { card }));
        }
        assert!(player_view(&s.st, B).decision.is_none());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![0, 1]));
            assert!(pack.iter().all(|&card| g.st.object(card).tapped));
            assert_eq!(chars(&g.st, id).power, Some(4));
            assert_eq!(g.st.player(B).life, if walker { 40 } else { 38 });
            assert_eq!(g.st.player(C).life, 40);
            assert_eq!(
                g.st.object(pw).counters_of(CounterKind::LOYALTY),
                if walker { 4 } else { 6 }
            );
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_302_6_a_vigilant_attacker_can_pay_its_own_cost() {
    let (mut s, id, _, _) = setup(false, true);
    pay(&mut s);
    assert_eq!(s.options().len(), 3);
    s.pick("vigilant attacker", |_, o| {
        *o == OptionDesc::Card { card: id }
    });
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.player(B).life, 39);
}
#[test]
fn cr_603_5_decline_or_pay_zero() {
    for zero in [true, false] {
        let (mut s, id, _, pack) = setup(false, false);
        if zero {
            pay(&mut s);
            s.respond(Response::Pick(Vec::new()));
        } else {
            s.pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(chars(&s.st, id).power, Some(2));
        assert!(!pack.iter().any(|&card| s.st.object(card).tapped));
    }
}
#[test]
fn cr_608_2h_departed_source_uses_last_destination() {
    for walker in [true, false] {
        let (mut s, id, pw, _) = setup(walker, false);
        s.cast("Test Gap").target_object(id).pay().pass_all();
        assert!(!s.st.objects.contains_key(&id));
        pay(&mut s);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.player(B).life, if walker { 40 } else { 39 });
        assert_eq!(
            s.st.object(pw).counters_of(CounterKind::LOYALTY),
            if walker { 5 } else { 6 }
        );
    }
}
#[test]
fn cr_506_4c_departed_walker_does_not_redirect_damage() {
    let (mut s, id, pw, _) = setup(true, false);
    s.cast("Test Gap").target_object(pw).pay().pass_all();
    pay(&mut s);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!(chars(&s.st, id).power, Some(3));
}
#[test]
fn unknown_amount_trigger_or_additional_price_fails_closed() {
    for bad in [
        HOWL.replace("Count$xPaid", "Count$CardPower"),
        HOWL.replace("Card.Self", "Creature.YouCtrl"),
        HOWL.replace("OptionalDecider$ You | ", ""),
        HOWL.replace("tapXType<X/Wolf>", "tapXType<X/Wolf> T"),
        HOWL.replace("Planeswalker.TriggeredDefender", "Planeswalker.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
