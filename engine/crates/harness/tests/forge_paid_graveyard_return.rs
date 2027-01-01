//! D-2042. See docs/rules-notes/d2042-paid-graveyard-return.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    mana::ManaType::Blue, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Winter Guide\nManaCost:3 U\nTypes:Creature Bird\nPT:1/3\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Pay | TriggerDescription$ Text.\n\
 SVar:Pay:AB$ ImmediateTrigger | Execute$ Rise | Cost$ X | TriggerDescription$ Text.\n\
 SVar:Rise:DB$ ChangeZone | TargetMin$ 0 | TargetMax$ Number | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | MaxTotalTargetCMC$ X | ValidTgts$ Creature.OwnedBy Spawner>TriggeredTarget\n\
 SVar:Number:Count$ValidGraveyard Creature.OwnedBy Spawner>TriggeredTarget\nSVar:X:Count$xPaid\nOracle:Put creature cards onto the battlefield under your control.";
const BANISH: &str = "Name:Test Winter Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Winter Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const NAMES: [&str; 5] = [
    "Test Ice Fox",
    "Test Ice Bird",
    "Test Ice Cat",
    "Test Ice Dog",
    "Test Ice Drake",
];

fn damage() -> (Script, [ObjectId; 5], ObjectId) {
    let creatures: Vec<_> = NAMES
        .iter()
        .enumerate()
        .map(|(cost, name)| {
            format!("Name:{name}\nManaCost:{cost}\nTypes:Creature Fox\nPT:1/1\nOracle:")
        })
        .collect();
    let mut cards = vec![GUIDE, BANISH, COPY];
    cards.extend(creatures.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        2042,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Island"; 3]);
    sc.card(A, Battlefield, "Test Winter Echo");
    let guide = sc.card(A, Battlefield, "Test Winter Guide");
    sc.card(A, Hand, "Test Winter Mist");
    let ids = NAMES.map(|name| sc.card(B, Graveyard, name));
    let own = sc.card(A, Graveyard, NAMES[0]);
    sc.card(B, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guide)).join(" ");
    for piece in [
        "pay {X}. When you do",
        "any number of target creature cards",
        "total mana value X or less from that player's graveyard",
        "under your control",
    ] {
        assert!(text.contains(piece), "{text}");
    }
    s.pass_all()
        .pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.player(B).life, 19);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    (s, ids, own)
}
fn pay(s: &mut Script, x: u32) {
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.respond(Response::Number(x));
    for _ in 0..x {
        s.tap("Island", Blue);
    }
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn done(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn payment_sets_the_combined_limit_independently_of_damage_and_still_allows_free_cards() {
    let (mut s, [zero, one, two, three, four], own) = damage();
    pay(&mut s, 3);
    assert!(offered(&s, three) && !offered(&s, four) && !offered(&s, own));
    assert!(!offered(&s, s.find(B, Graveyard, "Forest").unwrap()));
    s.target_object(two);
    assert!(offered(&s, one) && !offered(&s, three) && !offered(&s, two));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(one).target_object(zero);
        done(g);
        let trigger = &g.st.stack[0];
        assert_eq!(trigger.facts.player, Some(B));
        assert_eq!(trigger.facts.amount, 3);
        g.pass_all();
        for name in &NAMES[..3] {
            let card = g.find(B, Battlefield, name).unwrap();
            assert_eq!(chars(&g.st, card).controller, A);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn zero_is_a_payment_and_decline_creates_no_trigger() {
    let (mut s, [zero, one, ..], own) = damage();
    pay(&mut s, 0);
    assert!(offered(&s, zero) && !offered(&s, one) && !offered(&s, own));
    s.target_object(zero);
    done(&mut s);
    s.pass_all();
    assert!(s.find(B, Battlefield, NAMES[0]).is_some());
    let (mut decline, ..) = damage();
    decline.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(decline.st.stack.is_empty());
}

#[test]
fn copies_keep_both_the_graveyard_and_the_total_mana_value_limit() {
    let (mut s, [zero, one, two, three, four], own) = damage();
    pay(&mut s, 3);
    s.target_object(one).target_object(two);
    done(&mut s);
    let id = s.st.stack[0].id;
    s.activate("Test Winter Echo")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    assert!(offered(&s, three) && !offered(&s, four) && !offered(&s, own));
    s.target_object(three);
    if matches!(s.kind(), ChoiceKind::NewTarget { .. }) {
        s.target_object(zero);
    }
    assert_eq!(
        s.st.stack[1].targets[0],
        [Target::Object(three), Target::Object(zero)]
    );
    s.pass_all().pass_all();
    for name in &NAMES[..4] {
        assert!(s.find(B, Battlefield, name).is_some());
    }
}

#[test]
fn a_departed_card_does_not_prevent_the_remaining_target_entering() {
    let (mut s, [_, one, two, ..], _) = damage();
    pay(&mut s, 3);
    s.target_object(one).target_object(two);
    done(&mut s);
    s.cast("Test Winter Mist")
        .target_object(one)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, NAMES[1]).is_some());
    assert!(s.find(B, Battlefield, NAMES[2]).is_some());
}

#[test]
fn reject_ambiguous_graveyards_payments_and_destination_rules() {
    for bad in [
        GUIDE.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        GUIDE.replace("Cost$ X", "Cost$ 2"),
        GUIDE.replace("Count$xPaid", "Count$TriggerRememberAmount"),
        GUIDE.replace("GainControl$ True | ", ""),
        GUIDE.replace(
            "Count$ValidGraveyard Creature.OwnedBy Spawner>TriggeredTarget",
            "Count$ValidGraveyard Creature",
        ),
        GUIDE.replace("Spawner>TriggeredTarget", "Spawner>TriggeredSource"),
        GUIDE.replace("MaxTotalTargetCMC$ X", "MaxTotalTargetCMC$ 5"),
        GUIDE.replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
