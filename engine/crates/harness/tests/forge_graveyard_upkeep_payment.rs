//! D-2435. CR 400.7, 603.3d, 603.4, 608.2a–b.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Coast Herald";
const HERALD: &str = "Name:Test Coast Herald\nManaCost:2 U\nTypes:Creature Bird\nPT:1/3\nK:Cycling:0\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Graveyard | IsPresent$ Card.StrictlySelf | PresentZone$ Graveyard | Execute$ Fetch | TriggerDescription$ Text.\n\
SVar:Fetch:AB$ ChangeZone | Cost$ 1 U | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouCtrl\n\
Oracle:At the beginning of your upkeep, if this card is in your graveyard, you may pay {1}{U}. If you do, return target creature card from your graveyard to your hand.";
const FOX: &str = "Name:Test Coast Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const FETCH: &str = "Name:Test Coast Net\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    assert_eq!(forge_test_blockers(source), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, FOX, FETCH], &[]),
        2435,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn targets(mana: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = scene(HERALD);
    let src = sc.card(A, Graveyard, NAME);
    let fox = sc.card(A, Graveyard, "Test Coast Fox");
    sc.card(A, Graveyard, "Island");
    sc.cards(B, Graveyard, &["Test Coast Fox", NAME]);
    sc.card(A, Hand, "Test Coast Net");
    sc.card(A, Battlefield, NAME);
    if mana {
        sc.cards(A, Battlefield, &["Island", "Island"]);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("if this card is in your graveyard")
            && text.contains("you may pay")
            && text.contains("target creature card"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    for id in [src, fox] {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    (s, src, fox)
}
fn decide(s: &mut Script, accept: bool) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayUnlessCost));
    s.pick("payment", |_, o| {
        *o == if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    })
    .pay();
}
#[test]
fn choose_before_payment_and_allow_the_source_itself() {
    for (self_target, accept) in [(false, true), (true, true), (false, false)] {
        let (mut s, src, fox) = targets(true);
        let id = if self_target { src } else { fox };
        s.target_object(id);
        assert_eq!(s.st.stack.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            decide(g, accept);
            assert_eq!(
                g.find(A, Hand, if self_target { NAME } else { "Test Coast Fox" })
                    .is_some(),
                accept
            );
            assert_eq!(
                g.st.object(g.find(A, Battlefield, "Island").unwrap())
                    .tapped,
                accept
            );
            assert!(
                g.st.zones
                    .list(Graveyard, A)
                    .contains(&if self_target { fox } else { src })
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn target_and_source_are_checked_independently_before_payment() {
    for (move_source, cycle_back) in [(false, false), (true, false), (true, true)] {
        let (mut s, src, fox) = targets(true);
        s.target_object(fox)
            .cast("Test Coast Net")
            .target_object(if move_source { src } else { fox })
            .pass_all();
        if cycle_back {
            s.activate(NAME).pass_all();
            assert_ne!(s.find(A, Graveyard, NAME).unwrap(), src);
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert!(
            !s.st
                .object(s.find(A, Battlefield, "Island").unwrap())
                .tapped
        );
        if move_source {
            assert_eq!(s.find(A, Graveyard, "Test Coast Fox"), Some(fox));
        }
    }
}
#[test]
fn it_still_triggers_without_mana_but_payment_cannot_be_made() {
    let (mut s, _, fox) = targets(false);
    s.target_object(fox).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.find(A, Graveyard, "Test Coast Fox"), Some(fox));
}
fn self_return(cost: &str, action: &str) -> String {
    HERALD
        .replace(
            "Execute$ Fetch",
            "PresentPlayer$ You | OptionalDecider$ You | Execute$ Fetch",
        )
        .replace("ValidTgts$ Creature.YouCtrl", "Defined$ Self")
        .replace("Cost$ 1 U", &format!("Cost$ {cost}"))
        .replace("pay {1}{U}", action)
        .replace("target creature card from your graveyard", "this card")
}
#[test]
fn returning_this_card_uses_one_payment_decision_and_no_target() {
    for (cost, action) in [
        ("PayLife<1>", "pay 1 life"),
        ("U", "pay {U}"),
        ("Discard<1/Card>", "discard a card"),
    ] {
        let mut sc = scene(&self_return(cost, action));
        sc.card(A, Graveyard, NAME);
        sc.card(A, Hand, "Test Coast Fox");
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        let life = s.st.player(A).life;
        s.pass_all().pass_all();
        decide(&mut s, true);
        if s.kind() == ChoiceKind::Discard {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.player(A).life, life - i32::from(cost == "PayLife<1>"));
        assert_eq!(
            s.find(A, Graveyard, "Test Coast Fox").is_some(),
            cost == "Discard<1/Card>"
        );
        assert!(s.find(A, Hand, NAME).is_some());
    }
}
#[test]
fn reject_modified_checks_or_mismatched_targets() {
    for (old, new) in [
        ("PresentZone$ Graveyard", "PresentZone$ Exile"),
        (
            "PresentZone$ Graveyard",
            "PresentZone$ Graveyard | NoResolvingCheck$ True",
        ),
        (
            "PresentZone$ Graveyard",
            "PresentZone$ Graveyard | PresentPlayer$ Opponent",
        ),
        ("Creature.YouCtrl", "Creature.OppCtrl"),
        ("Creature.YouCtrl", "Creature.YouCtrl | TargetMin$ 0"),
        ("TriggerZones$ Graveyard", "TriggerZones$ Battlefield"),
    ] {
        assert!(
            !forge_test_blockers(&HERALD.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

#[test]
fn a_life_payment_disappears_if_the_source_leaves_before_resolution() {
    let mut sc = scene(&self_return("PayLife<1>", "pay 1 life"));
    let src = sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, "Test Coast Net");
    let mut s = Script::new(sc.build());
    let life = s.st.player(A).life;
    s.pass_all()
        .cast("Test Coast Net")
        .target_object(src)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, life);
    assert!(s.find(A, Hand, NAME).is_some());
}
