//! D-2047. Announced X and the number of different counter kinds.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Vale Engine";
const ENGINE: &str = "Name:Test Vale Engine\nManaCost:X\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Team | TriggerDescription$ Text.\n\
SVar:Team:DB$ PutCounter | Support$ X\n\
A:AB$ Animate | Cost$ T | ValidTgts$ Creature | Triggers$ Reward | SubAbility$ Path | SpellDescription$ Text.\n\
SVar:Reward:Mode$ DamageDone | ValidTarget$ Player | ValidSource$ Card.Self | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Draw | TriggerDescription$ Text.\n\
SVar:Draw:DB$ Draw | Defined$ You | NumCards$ Count$DifferentCounterKinds_Card.Self\n\
SVar:Path:DB$ Effect | RememberObjects$ Targeted | ExileOnMoved$ Battlefield | StaticAbilities$ Rule\n\
SVar:Rule:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | Description$ Text.\n\
SVar:X:Count$xPaid\nOracle:When this artifact enters, support X.\\n{T}: Target creature can't be blocked this turn and gains a triggered ability.";
const TEAM: &str = "Name:Test Vale Hike\nManaCost:X\nTypes:Sorcery\nA:SP$ PutCounter | Support$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Support X.";
const BEAR: &str = "Name:Test Vale Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/4\nOracle:";
const DIM: &str = "Name:Test Vale Dim\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const MARK: &str = "Name:Test Vale Mark\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ LOYALTY | CounterNum$ 3\nOracle:Text.";
fn scene(engine: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[engine, TEAM, BEAR, DIM, MARK], &[]),
        2047,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Vale Dim", "Test Vale Mark"]);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn position(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .position(|o| {
            *o == OptionDesc::Target {
                target: Target::Object(id),
            }
        })
        .unwrap()
}
#[test]
fn entering_creature_excludes_itself_and_uses_paid_x_for_the_group() {
    let mut sc = scene(
        &ENGINE
            .replace(
                "Types:Artifact",
                "Types:Artifact Creature Construct\nPT:1/1",
            )
            .replace("this artifact", "this creature"),
    );
    let ids = sc.cards(A, Battlefield, &["Test Vale Bear"; 2]);
    let enemy = sc.card(B, Battlefield, "Test Vale Bear");
    let card = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(text.contains("up to X other target creatures"), "{text}");
    s.cast(NAME).x(2).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 3);
    let ours = position(&s, ids[0]);
    let theirs = position(&s, enemy);
    let before = save_json(&s.st);
    for bad in [vec![ours, ours], vec![0, 1, 2]] {
        assert!(engine_core::step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(save_json(&s.st), before);
    }
    let mut saved = Script::new(load_json(&before).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![ours, theirs]));
        g.cast("Test Vale Dim")
            .target_object(enemy)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(ids[0]).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(g.st.object(ids[1]).counters_of(CounterKind::PlusOne), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn spell_can_support_fewer_creatures_and_x_can_be_zero() {
    for x in [0, 3] {
        let mut sc = scene(ENGINE);
        let ids = sc.cards(B, Battlefield, &["Test Vale Bear"; 3]);
        sc.card(A, Hand, "Test Vale Hike");
        let mut s = Script::new(sc.build());
        s.cast("Test Vale Hike").x(x);
        if x > 0 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
            let slot = position(&s, ids[1]);
            s.respond(Response::Pick(vec![slot]));
        }
        s.pay().pass_all();
        assert_eq!(
            s.st.object(ids[1]).counters_of(CounterKind::PlusOne),
            u32::from(x > 0)
        );
        assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 0);
    }
}
#[test]
fn unblockable_grantee_supplies_the_distinct_counter_kinds_even_if_it_leaves() {
    for remove in [false, true] {
        let mut sc = scene(ENGINE);
        let source = sc.card(A, Battlefield, NAME);
        let bear = sc.card(A, Battlefield, "Test Vale Bear");
        sc.card(B, Battlefield, "Test Vale Bear");
        sc.counters(bear, CounterKind::CHARGE, 6);
        sc.counters(bear, CounterKind::PlusOne, 2);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("different kinds of counters") && text.contains("can't be blocked"),
            "{text}"
        );
        s.activate(NAME).target_object(bear).pay().pass_all();
        for _ in 0..48 {
            if !s.st.stack.is_empty() {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers => s.pick("bear", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker: bear,
                        defender: B,
                    }
                }),
                ChoiceKind::DeclareBlockers => {
                    assert!(!s.has(|_, o| matches!(o, OptionDesc::Block { .. })));
                    s.respond(Response::Pick(vec![]))
                }
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(s.st.player(B).life, 16);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Vale Mark")
            .target_object(bear)
            .pay()
            .pass_all();
        if remove {
            s.cast("Test Vale Dim").target_object(bear).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 3);
    }
}
#[test]
fn unsupported_x_sources_and_counter_scopes_are_rejected() {
    for bad in [
        ENGINE.replace("Count$xPaid", "Count$CardsInYourHand"),
        ENGINE.replace("ManaCost:X", "ManaCost:2"),
        ENGINE.replace("Support$ X", "Support$ X | SubAbility$ Draw"),
        ENGINE.replace(
            "DifferentCounterKinds_Card.Self",
            "DifferentCounterKinds_Card.Targeted",
        ),
        ENGINE.replace(
            "CombatDamage$ True",
            "CombatDamage$ True | FutureCondition$ True",
        ),
        TEAM.replace("Count$xPaid", "Number$2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
