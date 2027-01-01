//! D-2457. CR 115.3, 502.3, 601.2c, 608.2b,c,h and 701.26a.
use card_model::{ContinuousEffect, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    player_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Ice";
const ICE:&str="Name:Trial Ice
ManaCost:X U
Types:Instant
A:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SubAbility$ Chill | SpellDescription$ Text.
SVar:Chill:DB$ Pump | Defined$ Targeted | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent | ConditionPresent$ Creature.YouCtrl+powerGE4 | ConditionCompare$ GE1
SVar:X:Count$xPaid
Oracle:Tap X target creatures. If your force is ready, they miss their next untap.";
const BEAR: &str = "Name:Trial Cub\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const OX: &str = "Name:Trial Ox\nManaCost:3 G\nTypes:Creature Ox\nPT:4/4\nOracle:Text.";
const BOUNCE: &str = "Name:Trial Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(ICE), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ICE, BEAR, OX, BOUNCE], &[]),
        2457,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(A, Hand, &[NAME, "Trial Recall"]);
    sc
}
fn ice(s: &mut Script, ids: &[ObjectId]) {
    s.cast(NAME).x(ids.len() as u32);
    if !ids.is_empty() {
        let indices = ids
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
        s.respond(Response::Pick(indices));
    }
    s.pay();
}
fn restricted(s: &Script, id: ObjectId) -> bool {
    player_view(&s.st, B)
        .lasting
        .iter()
        .any(|e| e.about == Some(id))
}
fn upkeep(s: &mut Script, player: PlayerId) {
    for _ in 0..100 {
        if s.st.turn.active == player
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("no upkeep")
}
#[test]
fn check_power_at_resolution_then_track_each_object_through_its_controllers_next_step() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, "Trial Ox");
    let enemy = sc.card(B, Battlefield, "Trial Cub");
    let stolen = sc.card(B, Battlefield, "Trial Cub");
    sc.st.objects.get_mut(&enemy).unwrap().tapped = true;
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("x target creatures")
            && text.contains("next untap")
            && text.contains("power 4"),
        "{text}"
    );
    assert_eq!(text.matches("target").count(), 1, "{text}");
    assert!(text.contains("each of those creatures"), "{text}");
    ice(&mut s, &[stolen, enemy, own]);
    s.pass_all();
    for id in [own, enemy, stolen] {
        assert!(s.st.object(id).tapped && restricted(&s, id));
    }
    let card = s.st.object(own).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: own,
            card,
            controller: A,
            affected: vec![stolen],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
        },
    );
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        upkeep(g, B);
        assert!(g.st.object(enemy).tapped && !restricted(g, enemy));
        assert!(restricted(g, own) && restricted(g, stolen));
        upkeep(g, A);
        for id in [own, stolen] {
            assert!(g.st.object(id).tapped && !restricted(g, id));
        }
        upkeep(g, B);
        assert!(!g.st.object(enemy).tapped);
        upkeep(g, A);
        assert!(!g.st.object(stolen).tapped && !g.st.object(own).tapped);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn when_one_target_leaves_only_the_survivor_can_be_affected() {
    for lose_power in [true, false] {
        let mut sc = scene();
        let own = sc.card(A, Battlefield, "Trial Ox");
        let enemy = sc.card(B, Battlefield, "Trial Cub");
        let spare = sc.card(B, Battlefield, "Trial Ox");
        let gone = if lose_power { own } else { spare };
        let mut s = Script::new(sc.build());
        ice(&mut s, &[gone, enemy]);
        s.cast("Trial Recall")
            .target_object(gone)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.st.object(enemy).tapped);
        assert!(!restricted(&s, gone));
        assert_eq!(restricted(&s, enemy), !lose_power);
        upkeep(&mut s, B);
        assert_eq!(s.st.object(enemy).tapped, !lose_power);
    }
}
#[test]
fn zero_is_legal_and_losing_every_target_stops_resolution() {
    for x in [0, 1] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Trial Ox");
        let enemy = sc.card(B, Battlefield, "Trial Cub");
        let mut s = Script::new(sc.build());
        ice(&mut s, &[enemy][..x]);
        if x > 0 {
            s.cast("Trial Recall").target_object(enemy).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), x);
        assert!(!restricted(&s, enemy));
    }
}
#[test]
fn other_target_links_and_other_durations_stay_blocked() {
    for bad in [
        ICE.replace("SP$ Tap", "SP$ Untap"),
        ICE.replace("Defined$ Targeted", "Defined$ Targeted & Self"),
        ICE.replace("TargetMin$ X", "TargetMin$ 0"),
        ICE.replace(
            "GE1\nSVar:X",
            "GE1 | SubAbility$ Another\nSVar:Another:DB$ Untap | Defined$ Targeted\nSVar:X",
        ),
        ICE.replace("their next untap", "during your next untap step"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
