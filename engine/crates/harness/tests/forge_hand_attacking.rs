//! D-909. CR 508.4, 603.5, 603.7c.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LEAD: &str = "Name:Test Vale Lead\nManaCost:3\nTypes:Creature Knight\nPT:3/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Bring | TriggerZones$ Battlefield | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Bring:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.YouCtrl | Tapped$ True | Attacking$ True | AtEOT$ Hand\n\
 Oracle:Whenever Test Vale Lead attacks, you may put a creature card from your hand onto the battlefield tapped and attacking. Return that creature to your hand at the beginning of the next end step.";
const CALLER: &str = "Name:Test Vale Caller\nManaCost:4\nTypes:Creature Knight\nPT:3/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Attacked$ Opponent | Execute$ Bring | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Bring:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.Dragon+YouCtrl,Creature.Bird+YouCtrl | Tapped$ True | Attacking$ TriggeredDefender\n\
 Oracle:Whenever Test Vale Caller attacks an opponent, you may put a Dragon or Bird creature card from your hand onto the battlefield tapped and attacking that opponent.";
const HELPER: &str = "Name:Test Vale Helper\nManaCost:4\nTypes:Creature Bird\nPT:4/4\nK:Defender\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Defender\\nWhenever Test Vale Helper attacks, you gain 2 life.";
const SAGE: &str = "Name:Test Vale Sage\nManaCost:4\nTypes:Legendary Planeswalker Guide\nLoyalty:5\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:[+1]: You gain 2 life.";
const CUT: &str = "Name:Test Vale Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Vale Fog\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LEAD, CALLER, HELPER, SAGE, CUT, LOSS], &[]),
        909,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Hand, "Forest");
    sc.card(B, Hand, "Test Vale Cut");
    sc
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
}
fn end(s: &mut Script) {
    for _ in 0..24 {
        if s.st.turn.step == Step::End {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("no end step");
}
#[test]
fn attacker_from_hand_chooses_a_defender_and_returns_even_after_the_trigger_source_leaves() {
    let mut sc = setup();
    let lead = sc.card(A, Battlefield, "Test Vale Lead");
    let card = sc.card(A, Hand, "Test Vale Helper");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lead)).join(" ");
    assert!(
        text.contains("tapped and attacking")
            && text.contains("next end step")
            && !text.contains("may you may"),
        "{text}"
    );
    attack(&mut s, lead);
    s.pass()
        .cast("Test Vale Cut")
        .target_object(lead)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, C).decision.is_none());
    assert_eq!(s.options(), &[OptionDesc::Card { card }]);
    s.pick("helper", |_, _| true);
    let helper = s.find(A, Battlefield, "Test Vale Helper").unwrap();
    assert_ne!(helper, card);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: helper });
    assert!(s.st.object(helper).tapped);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pick("attack another", |_, o| {
            *o == OptionDesc::Attack {
                attacker: helper,
                defender: C,
            }
        });
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.delayed.len(), 1);
        assert_eq!(g.st.delayed[0].objects, [helper]);
        assert_eq!(g.count(|e|matches!(e,Event::EnteredAttacking{attacker,defender:C,planeswalker:None} if *attacker==helper)),1);
        end(g);
        assert_eq!(g.st.player(C).life, 36);
        assert_eq!(g.st.player(A).life, 40);
        g.pass_all();
        assert!(g.find(A, Hand, "Test Vale Helper").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn the_directly_attacked_player_is_fixed_and_only_matching_cards_are_offered() {
    for walker in [false, true] {
        let mut sc = setup();
        let caller = sc.card(A, Battlefield, "Test Vale Caller");
        let sage = sc.card(B, Battlefield, "Test Vale Sage");
        sc.counters(sage, CounterKind::LOYALTY, 5);
        sc.card(A, Hand, "Test Vale Lead");
        let helper = sc.card(A, Hand, "Test Vale Helper");
        let mut s = Script::new(sc.build());
        if walker {
            s.pass_all().pick("attack walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==sage));
            assert!(s.st.stack.is_empty());
            continue;
        }
        attack(&mut s, caller);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options(), &[OptionDesc::Card { card: helper }]);
        s.pick("helper", |_, _| true);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::EnteredAttacking {
                    defender: B,
                    planeswalker: None,
                    ..
                }
            )),
            1
        );
        end(&mut s);
        assert_eq!(s.st.player(B).life, 33);
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Battlefield, "Test Vale Helper").is_some());
    }
}
#[test]
fn a_departed_defender_cannot_be_replaced() {
    let mut sc = setup();
    sc.life(B, 1);
    let caller = sc.card(A, Battlefield, "Test Vale Caller");
    sc.cards(A, Hand, &["Test Vale Fog", "Test Vale Helper"]);
    let mut s = Script::new(sc.build());
    attack(&mut s, caller);
    s.cast("Test Vale Fog")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert!(!s.st.in_game(B));
    s.pick("helper", |_, _| true);
    let helper = s.find(A, Battlefield, "Test Vale Helper").unwrap();
    assert!(s.st.object(helper).tapped);
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 0);
    end(&mut s);
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn declining_does_not_schedule_a_return() {
    let mut sc = setup();
    let lead = sc.card(A, Battlefield, "Test Vale Lead");
    sc.card(A, Hand, "Test Vale Helper");
    let mut s = Script::new(sc.build());
    attack(&mut s, lead);
    s.pass_all().respond(Response::Pick(Vec::new()));
    assert!(s.find(A, Hand, "Test Vale Helper").is_some());
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 0);
}
#[test]
fn reject_wrong_subjects_destinations_or_multi_card_entries() {
    for bad in [
        LEAD.replace("Tapped$ True", "Tapped$ False"),
        LEAD.replace("Creature.YouCtrl", "Land.YouCtrl"),
        LEAD.replace("Attacking$ True", "Attacking$ TriggeredDefender"),
        LEAD.replace("Attacking$ True", "Attacking$ True | ChangeNum$ 2"),
        LEAD.replace("Mode$ Attacks", "Mode$ Blocks"),
        CALLER.replace("Attacked$ Opponent | ", ""),
        CALLER.replace("Attacked$ Opponent", "Attacked$ Planeswalker"),
        CALLER.replace("Attacking$ TriggeredDefender", "Attacking$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
