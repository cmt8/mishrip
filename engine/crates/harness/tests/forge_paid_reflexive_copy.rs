//! D-2825. CR 107.14, 603.12, 608.2b, 707.2, 707.9a.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHAPE: &str = "Name:Test Glass Moth
ManaCost:1
Types:Creature Insect
PT:1/2
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Recharge | TriggerDescription$ Text.
SVar:Recharge:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ TriggerCount$DamageAmount
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:AB$ ImmediateTrigger | Cost$ PayEnergy<2> | Execute$ Mirror
SVar:Mirror:DB$ Clone | AddTriggers$ Drain | ValidTgts$ Creature.Other+YouCtrl | AddSVars$ Drain,Recharge | GainThisAbility$ True
SVar:Drain:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Recharge | TriggerZones$ Battlefield
Oracle:Text. At the beginning of combat on your turn, you may pay {E}{E}. When you do, copy another target creature you control with two extra abilities.";
const CAT: &str = "Name:Test Glass Cat\nManaCost:0\nTypes:Creature Cat\nPT:3/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Life | TriggerDescription$ Text.\nSVar:Life:DB$ GainLife | Defined$ You | LifeAmount$ 9\nOracle:Text.";
const FROG: &str = "Name:Test Glass Frog\nManaCost:0\nTypes:Creature Frog\nPT:2/3\nOracle:Text.";
const CUT: &str = "Name:Test Glass Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(energy: u32) -> (Scenario, ObjectId) {
    assert_eq!(forge_test_blockers(SHAPE), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHAPE, CAT, FROG, CUT], &[]),
        2825,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.st.players[A.index()].counters.insert(K::ENERGY, energy);
    sc.card(A, Hand, "Test Glass Cut");
    let id = sc.card(A, Battlefield, "Test Glass Moth");
    (sc, id)
}
fn spend(s: &mut Script) {
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all()
        .pick("pay energy", |_, o| {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        })
        .pay();
}
fn priority(s: &mut Script, step: Step) {
    for _ in 0..60 {
        if s.st.turn.active == A && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("no {step:?}");
}
fn hit(s: &mut Script, source: ObjectId, damage: u32) {
    let old = s.st.player(A).counters_of(K::ENERGY);
    let life = s.st.player(B).life;
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: source,
            defender: B,
        }
    });
    priority(s, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, life - i32::try_from(damage).unwrap());
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), old + damage);
}

#[test]
fn pay_before_choosing_then_retain_both_triggers_across_distinct_copies() {
    let (mut sc, id) = scene(2);
    let cat = sc.card(A, Battlefield, "Test Glass Cat");
    let frog = sc.card(A, Battlefield, "Test Glass Frog");
    let rival = sc.card(B, Battlefield, "Test Glass Frog");
    let mut s = Script::new(sc.build());
    let desc = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        desc.contains("this ability")
            && desc.contains("pay {e}{e}")
            && desc.contains("when you do"),
        "{desc}"
    );
    s.pass_all();
    spend(&mut s);
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 0);
    for (obj, legal) in [(id, false), (cat, true), (frog, true), (rival, false)] {
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==obj)),
            legal
        );
    }
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(cat);
        assert_eq!(chars(&g.st, id).power, Some(1));
        g.pass_all();
        assert_eq!(chars(&g.st, id).power, Some(3));
        assert_eq!(g.st.player(A).life, 40);
        hit(g, id, 3);
        priority(g, Step::BeginningOfCombat);
        spend(g);
        g.target_object(frog).pass_all();
        assert_eq!(chars(&g.st, id).power, Some(2));
        assert_eq!(g.st.player(A).counters_of(K::ENERGY), 1);
        hit(g, id, 2);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn insufficient_energy_keeps_original_damage_trigger() {
    let (mut sc, id) = scene(1);
    sc.card(A, Battlefield, "Test Glass Cat");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    hit(&mut s, id, 1);
}

#[test]
fn paid_trigger_without_a_legal_model_never_refunds() {
    for respond in [false, true] {
        let (mut sc, id) = scene(2);
        let model = respond.then(|| sc.card(A, Battlefield, "Test Glass Cat"));
        let mut s = Script::new(sc.build());
        s.pass_all();
        spend(&mut s);
        if let Some(c) = model {
            s.target_object(c)
                .cast("Test Glass Cut")
                .target_object(c)
                .pass_all()
                .pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), 0);
        assert_eq!(chars(&s.st, id).power, Some(1));
    }
}

#[test]
fn unrelated_damage_quantity_or_extra_variable_is_rejected() {
    assert!(forge_test_blockers(SHAPE).is_empty());
    for bad in [
        SHAPE.replace("Drain,Recharge", "Drain,Recharge,Spare"),
        SHAPE.replace(
            "CombatDamage$ True",
            "CombatDamage$ False | DamageAmount$ GE2",
        ),
        SHAPE.replace("TriggerCount$DamageAmount", "TriggerCount$Amount"),
        SHAPE.replace("PayEnergy<2>", "PayEnergy<Z>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_retained_reflexive_trigger_needs_one_printed_parent() {
    use card_model::{AbilityDef, CardScript, Trigger};
    let (sc, id) = scene(2);
    let mut script = CardScript {
        verified: true,
        tests: vec!["reflexive".into()],
        card: sc.st.card_def(id).clone(),
    };
    assert!(card_db::validate(&script, card_db::Strictness::Strict).is_empty());
    let inner = script
        .card
        .granted
        .iter()
        .position(|a| {
            matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Reflexive,
                    ..
                }
            )
        })
        .unwrap();
    let parent = script.card.paid_reflexive_parent(inner).unwrap();
    script
        .card
        .abilities
        .push(script.card.abilities[usize::from(parent)].clone());
    assert!(script.card.paid_reflexive_parent(inner).is_none());
    let errors = card_db::validate(&script, card_db::Strictness::Strict);
    assert!(
        errors
            .iter()
            .any(|m| m.contains("one printed payment trigger")),
        "{errors:?}"
    );
}
