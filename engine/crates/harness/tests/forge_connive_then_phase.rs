//! D-2441. CR 601.2c, 608.2b–d, 701.50c and 702.26.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test River Mist";
const BODY:&str="Name:Test River Mist
ManaCost:X U
Types:Instant
A:SP$ Connive | ValidTgts$ Creature.YouCtrl | TargetMin$ X | TargetMax$ X | SubAbility$ Mist | SpellDescription$ Text.
SVar:Mist:DB$ Phases | Defined$ Targeted | AnyNumber$ True
SVar:X:Count$xPaid
Oracle:X target creatures you control connive. Then you choose which of those creatures phase out.";
const NEWT: &str = "Test River Newt";
const CREATURE: &str = "Name:Test River Newt\nManaCost:0\nTypes:Creature Fish\nPT:1/2\nOracle:";
const AURA: &str = "Name:Test River Veil\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test River Bend\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test River Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Script, Vec<ObjectId>, ObjectId) {
    assert_eq!(forge_test_blockers(BODY), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, CREATURE, AURA, STEAL, BOUNCE], &[]),
        2441,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, NEWT, 8);
    }
    let mine = sc.cards(A, Battlefield, &[NEWT; 3]);
    sc.card(B, Battlefield, NEWT);
    let aura = sc.card(B, Battlefield, "Test River Veil");
    sc.attach(aura, mine[0]);
    sc.cards(A, Battlefield, &["Island"; 5]);
    sc.cards(A, Hand, &[SPELL, "Forest", "Test River Recall"]);
    sc.card(B, Hand, "Test River Bend");
    (Script::new(sc.build()), mine, aura)
}

fn announce(s: &mut Script, ids: &[ObjectId]) {
    s.cast(SPELL).x(ids.len() as u32);
    if !ids.is_empty() {
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: ids.len(),
                max: ids.len()
            }
        );
        assert_eq!(s.options().len(), 3);
        if ids.len() == 2 {
            for bad in [vec![], vec![0], vec![0, 0], vec![0, 1, 2]] {
                assert!(s.decision().validate(&Response::Pick(bad)).is_err());
            }
        }
        let picks = ids
            .iter()
            .map(|id| {
                s.options()
                    .iter()
                    .position(|o| {
                        *o == OptionDesc::Target {
                            target: Target::Object(*id),
                        }
                    })
                    .unwrap()
            })
            .collect();
        s.respond(Response::Pick(picks));
    }
    s.pay();
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::ConniveOrder);
    s.pick(
        "connive next",
        |_, o| matches!(o,OptionDesc::Conniver{creature,..} if *creature==id),
    );
}
fn discard(s: &mut Script, name: &str) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, A));
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick(
        "discard",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
fn order(s: &Script) -> Vec<ObjectId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Connived {
                player: A,
                object,
                count: 1,
            } => Some(*object),
            _ => None,
        })
        .collect()
}
#[test]
fn choose_each_next_creature_only_after_the_previous_discard() {
    let (mut s, mine, aura) = setup();
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("X target creatures you control") && text.contains("phase out"),
        "{text}"
    );
    announce(&mut s, &mine);
    s.pass_all();
    choose(&mut s, mine[2]);
    discard(&mut s, NEWT);
    assert_eq!(order(&s), [mine[2]]);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.st.object(mine[2]).counters_of(PlusOne), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, mine[0]);
        discard(g, "Forest");
        discard(g, NEWT);
        assert_eq!(g.st.object(mine[0]).counters_of(PlusOne), 0);
        assert_eq!(g.st.object(mine[1]).counters_of(PlusOne), 1);
        assert_eq!(g.kind(), ChoiceKind::PhaseOut);
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 3 });
        g.pick("phase out despite discarding a land", |_, o| {
            *o == OptionDesc::Card { card: mine[0] }
        });
        for id in [mine[0], aura] {
            assert_eq!(g.st.object(id).zone, PhasedOut);
        }
        for id in [mine[1], mine[2]] {
            assert_eq!(g.st.object(id).zone, Battlefield);
        }
    }
    assert_eq!(order(&s), [mine[2], mine[0], mine[1]]);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn only_legal_targets_connive_and_only_they_can_phase_out() {
    for stolen in [false, true] {
        let (mut s, mine, _) = setup();
        announce(&mut s, &mine[0..2]);
        if stolen {
            s.pass().cast("Test River Bend").target_object(mine[1]);
        } else {
            s.cast("Test River Recall").target_object(mine[1]);
        }
        s.pass_all().pass_all();
        discard(&mut s, NEWT);
        assert_eq!(order(&s), [mine[0]]);
        assert_eq!(s.kind(), ChoiceKind::PhaseOut);
        assert_eq!(s.options(), [OptionDesc::Card { card: mine[0] }]);
        s.respond(Response::Pick(vec![]));
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(mine[0]).zone, Battlefield);
    }
}

#[test]
fn phase_all_targets_but_no_other_creature() {
    let (mut s, mine, _) = setup();
    announce(&mut s, &mine[1..]);
    s.pass_all();
    choose(&mut s, mine[1]);
    discard(&mut s, NEWT);
    discard(&mut s, NEWT);
    assert_eq!(s.kind(), ChoiceKind::PhaseOut);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![0, 1]));
        assert_eq!(g.st.object(mine[0]).zone, Battlefield);
        assert_eq!(g.st.object(mine[1]).zone, PhasedOut);
        assert_eq!(g.st.object(mine[2]).zone, PhasedOut);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn zero_resolves_but_no_remaining_legal_targets_fizzles() {
    for n in [0, 1] {
        let (mut s, mine, _) = setup();
        announce(&mut s, &mine[0..n]);
        if n == 1 {
            s.cast("Test River Recall")
                .target_object(mine[0])
                .pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(order(&s).is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), n);
    }
}

#[test]
fn reject_a_different_group_count_or_follow_up() {
    for bad in [
        BODY.replace("Creature.YouCtrl", "Creature"),
        BODY.replace("TargetMin$ X", "TargetMin$ 0"),
        BODY.replace("Count$xPaid", "Count$Valid Creature"),
        BODY.replace("Defined$ Targeted", "Defined$ Self"),
        BODY.replace("AnyNumber$ True", "AnyNumber$ False"),
        BODY.replace("AnyNumber$ True", "AnyNumber$ True | Optional$ True"),
        BODY.replace("SP$ Connive", "SP$ Connive | NumCards$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
