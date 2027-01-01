//! D-2454. CR 107.14, 118.12, 122.1, 400.7, 508.3a and 603.2c.
use card_model::{CounterKind as K, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Charge";
const COIL: &str = "Name:Trial Charge
ManaCost:0
Types:Artifact Creature Construct
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fuel | TriggerDescription$ Text.
SVar:Fuel:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2
T:Mode$ Attacks | ValidCard$ Creature.Artifact+YouCtrl | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.
SVar:Add:AB$ PutCounter | Cost$ PayEnergy<1> | Defined$ TriggeredAttackerLKICopy | CounterType$ Trample,P1P1,First Strike | CounterNum$ 1
Oracle:When this enters, you get {E}{E}. Whenever an artifact creature you control attacks, you may pay {E}. If you do, choose a counter.";
const ROBOT: &str =
    "Name:Trial Pawn\nManaCost:1\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:Text.";
const FOX: &str = "Name:Trial Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const RETURN: &str = "Name:Trial Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(COIL), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[COIL, ROBOT, FOX, RETURN], &[]),
        2454,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn attack(s: &mut Script, ids: &[ObjectId]) {
    s.pass_all().pass_all();
    for &attacker in ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
}
fn pay(s: &mut Script) {
    assert_eq!(s.who(), A);
    s.pick("energy", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .pay();
}
#[test]
fn separate_payments_and_counter_choices_follow_their_own_attackers() {
    let mut sc = scene();
    let spell = sc.card(A, Hand, NAME);
    let ids = sc.cards(A, Battlefield, &["Trial Pawn", "Trial Fox", "Trial Pawn"]);
    let mut s = Script::new(sc.build());
    let desc = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(
        desc.contains("trample") && desc.contains("first strike") && desc.contains("pay {e}"),
        "{desc}"
    );
    s.cast(NAME).pay().pass_all().pass_all();
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 2);
    attack(&mut s, &ids);
    assert_eq!(s.st.stack.len(), 2);
    let top = s.st.stack[1].subject.unwrap();
    let other = s.st.stack[0].subject.unwrap();
    assert_ne!(top, other);
    assert!([top, other].iter().all(|id| [ids[0], ids[2]].contains(id)));
    s.pass_all();
    pay(&mut s);
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 1);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCounter, A));
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 3);
    assert!(
        s.options().iter().all(
            |o| matches!(o,OptionDesc::ExistingCounter{target:Target::Object(id),..}if *id==top)
        )
    );
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick("first strike",|_,o|matches!(o,OptionDesc::ExistingCounter{kind,..}if kind.keyword()==Some(Keyword::FirstStrike)));
        assert!(chars(&g.st, top).has(Keyword::FirstStrike));
        g.pass_all();
        pay(g);
        g.pick("grow", |_, o| {
            matches!(
                o,
                OptionDesc::ExistingCounter {
                    kind: K::PlusOne,
                    ..
                }
            )
        });
        assert_eq!(chars(&g.st, other).power, Some(2));
        assert_eq!(g.st.player(A).counters_of(K::ENERGY), 0);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn a_single_energy_counter_can_pay_for_either_trigger_but_only_once() {
    for first in [true, false] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        sc.tapped(source);
        let ids = sc.cards(A, Battlefield, &["Trial Pawn", "Trial Pawn"]);
        sc.st.players[A.index()].counters.insert(K::ENERGY, 1);
        let mut s = Script::new(sc.build());
        attack(&mut s, &ids);
        let paid = s.st.stack[usize::from(first)].subject.unwrap();
        s.pass_all();
        if !first {
            s.pick("decline", |_, o| *o == OptionDesc::Decline)
                .pass_all();
        }
        pay(&mut s);
        s.pick("trample",|_,o|matches!(o,OptionDesc::ExistingCounter{kind,..}if kind.keyword()==Some(Keyword::Trample)));
        if first {
            s.pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), 0);
        for id in ids {
            assert_eq!(chars(&s.st, id).has(Keyword::Trample), id == paid);
        }
    }
}
#[test]
fn the_trigger_survives_a_return_but_only_the_original_attacker_can_get_a_counter() {
    for remove_attacker in [true, false] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        sc.tapped(source);
        let attacker = sc.card(A, Battlefield, "Trial Pawn");
        sc.card(A, Hand, "Trial Recall");
        sc.st.players[A.index()].counters.insert(K::ENERGY, 1);
        let mut s = Script::new(sc.build());
        attack(&mut s, &[attacker]);
        s.cast("Trial Recall")
            .target_object(if remove_attacker { attacker } else { source })
            .pay()
            .pass_all()
            .pass_all();
        pay(&mut s);
        if !remove_attacker {
            assert_eq!(s.kind(), ChoiceKind::ChooseCounter);
            s.pick("grow", |_, o| {
                matches!(
                    o,
                    OptionDesc::ExistingCounter {
                        kind: K::PlusOne,
                        ..
                    }
                )
            });
            assert_eq!(s.st.object(attacker).counters_of(K::PlusOne), 1);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), 0);
    }
}
#[test]
fn reject_other_recipients_and_non_choices() {
    for bad in [
        COIL.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
        COIL.replace(
            "Mode$ Attacks | ValidCard$",
            "Mode$ AttackersDeclared | ValidAttackers$",
        ),
        COIL.replace("Trample,P1P1,First Strike", "P1P1,P1P1"),
        COIL.replace(
            "First Strike | CounterNum$ 1",
            "First Strike | CounterNum$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
