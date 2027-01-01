//! D-761. See docs/rules-notes/d761-paired-counters.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sky Captain";
const CAPTAIN: &str = "Name:Test Sky Captain\nManaCost:1 W\nTypes:Creature Human\nPT:1/2\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Offer | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Offer:AB$ ImmediateTrigger | Cost$ PayEnergy<3> | Execute$ Choose | TriggerDescription$ Text.\n\
 SVar:Choose:DB$ Pump | ValidTgts$ Creature.attacking | SubAbility$ Pair\n\
 SVar:Pair:DB$ PutCounterAll | ValidCards$ Creature.targetedBy | CounterType$ P1P1 | CounterNum$ 2 | CounterType2$ Flying | CounterNum2$ 1 | SubAbility$ Change\n\
 SVar:Change:DB$ Animate | Defined$ Targeted | Types$ Angel | Duration$ Permanent\n\
 Oracle:Whenever you attack, you may pay {E}{E}{E}. When you do, put two +1/+1 counters and a flying counter on target attacking creature. It becomes an Angel in addition to its other types.";
const FOX: &str = "Name:Test White Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nOracle:";
const BOUNCE: &str = "Name:Test Lost Wings\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Return target creature to its owner's hand.";
fn attack(energy: u32) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CAPTAIN, FOX, BOUNCE], &[]),
        761,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.tapped(source);
    let fox = sc.card(A, Battlefield, "Test White Fox");
    sc.card(B, Hand, "Test Lost Wings");
    let mut st = sc.build();
    st.players[A.index()]
        .counters
        .insert(CounterKind::ENERGY, energy);
    let mut s = Script::new(st);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("two +1/+1 counters and a flying counter on target attacking creature"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: fox,
            defender: B,
        }
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    (s, source, fox)
}
#[test]
fn paying_for_the_reflexive_trigger_allows_one_attacker_to_receive_both_kinds() {
    let (mut s, captain, fox) = attack(4);
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 1);
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.options().len(), 1);
    s.target_object(fox);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert_eq!(g.st.stack.len(), 1);
        assert!(!chars(&g.st, fox).has(Keyword::Flying));
        g.pass_all();
        for _ in 0..25 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        assert_eq!(g.st.object(fox).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(
            g.st.object(fox)
                .counters_of(CounterKind::of_keyword(Keyword::Flying).unwrap()),
            1
        );
        assert!(g.st.object(captain).counters.is_empty());
        let c = chars(&g.st, fox);
        assert!(c.has(Keyword::Flying) && c.has_subtype("Angel") && c.has_subtype("Fox"));
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn declining_or_having_too_little_energy_creates_no_trigger() {
    for energy in [2, 3] {
        let (mut s, _, fox) = attack(energy);
        if s.kind() != ChoiceKind::Priority {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), energy);
        assert!(s.st.stack.is_empty());
        assert!(s.st.object(fox).counters.is_empty());
    }
}
#[test]
fn an_illegal_target_loses_both_kinds_of_counters_and_the_subtype() {
    let (mut s, _, fox) = attack(3);
    s.pick("pay", |_, o| *o == OptionDesc::Accept)
        .pay()
        .target_object(fox);
    s.pass()
        .cast("Test Lost Wings")
        .target_object(fox)
        .pass_all()
        .pass_all();
    let card = s.find(A, Hand, "Test White Fox").unwrap();
    assert!(s.st.object(card).counters.is_empty());
    assert!(!chars(&s.st, card).has_subtype("Angel"));
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 0);
}
#[test]
fn no_ambiguous_targets_or_missing_second_amount() {
    for bad in [
        CAPTAIN.replace("Creature.attacking", "Permanent"),
        CAPTAIN.replace("Creature.targetedBy", "Creature"),
        CAPTAIN.replace(" | CounterNum2$ 1", ""),
        CAPTAIN.replace("CounterType2$ Flying", "CounterType2$ P1P1"),
        CAPTAIN.replace(
            "CounterNum2$ 1",
            "CounterNum2$ 1 | ValidCards2$ Creature.Other",
        ),
        CAPTAIN.replace("CounterNum$ 2", "CounterNum$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn an_activated_ability_from_the_graveyard_grants_the_same_pair() {
    let donor = "Name:Test Sky Donor\nManaCost:2\nTypes:Creature Bird\nPT:1/2\n\
A:AB$ Pump | PrecostDesc$ Renew — | Cost$ 1 ExileFromGrave<1/CARDNAME/this card> | ActivationZone$ Graveyard | ValidTgts$ Creature | SorcerySpeed$ True | SubAbility$ Pair | SpellDescription$ Text.\n\
SVar:Pair:DB$ PutCounterAll | ValidCards$ Creature.targetedBy | CounterType$ P1P1 | CounterNum$ 2 | CounterType2$ Flying | CounterNum2$ 1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[donor, FOX], &[]),
        761,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Graveyard, "Test Sky Donor");
    sc.card(A, Battlefield, "Forest");
    let fox = sc.card(B, Battlefield, "Test White Fox");
    let mut s = Script::new(sc.build());
    s.activate("Test Sky Donor")
        .target_object(fox)
        .pay()
        .pass_all();
    assert!(s.find(A, Exile, "Test Sky Donor").is_some());
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 2);
    assert!(chars(&s.st, fox).has(Keyword::Flying));
}
