//! D-587. See docs/rules-notes/d587-attacking-a-life-leader.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str =
    "Name:Test Peak Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nK:Dethrone\nOracle:Dethrone";
const STEED: &str = "Name:Test Peak Steed\nManaCost:2\nTypes:Creature Horse\nPT:2/3\nK:Dethrone\n\
 T:Mode$ Attacks | ValidCard$ Creature.Self | TriggerZones$ Battlefield | Execute$ Ready | FirstAttack$ True | CheckDefinedPlayer$ TriggeredDefender.withMostLife | TriggerDescription$ Text.\n\
 SVar:Ready:DB$ UntapAll | ValidCards$ Creature.attacking | SubAbility$ More\n\
 SVar:More:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat\n\
 Oracle:Dethrone\\nWhenever Test Peak Steed attacks for the first time each turn, if it's attacking the player with the most life or tied for most life, untap all attacking creatures. After this phase, there is an additional combat phase.";
const CROWN: &str = "Name:Test Peak Crown\nManaCost:3\nTypes:Creature Bird\nPT:2/4\nK:Dethrone\n\
 S:Mode$ Continuous | Affected$ Creature.Other+YouCtrl | AddKeyword$ Dethrone | Description$ Text.\n\
 T:Mode$ ChangesZone | ValidCard$ Card.YouCtrl+counters_GE1_P1P1 | Origin$ Battlefield | Destination$ Graveyard | Execute$ Watch | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Watch:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | Execute$ Return | RememberObjects$ TriggeredNewCardLKICopy | TriggerDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True\n\
 Oracle:Dethrone\\nOther creatures you control have dethrone.\\nWhenever a creature you control with a +1/+1 counter on it dies, return that card to the battlefield under your control at the beginning of the next end step.";
const STONE: &str = "Name:Test Peak Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const WALKER: &str = "Name:Test Peak Keeper\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Peak Feast\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Peak Peace\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Peak Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(add: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, add, WALKER, STONE, GAIN, OUT, KILL], &[]),
        587,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Peak Feast",
            "Test Peak Peace",
            "Test Peak Storm",
            "Test Peak Storm",
        ],
    );
    sc
}
fn attack(s: &mut Script, id: ObjectId, defender: PlayerId) {
    s.pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
fn reach(s: &mut Script, step: Step) {
    for _ in 0..35 {
        if s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("never reached {step:?}");
}
#[test]
fn compare_all_players_only_when_declaring_an_attack_on_a_player() {
    for (life, pass) in [
        ([40, 40, 40], true),
        ([40, 45, 45], true),
        ([44, 43, 42], false),
        ([40, 42, 43], false),
    ] {
        let mut sc = setup(STEED);
        for (p, n) in [A, B, C].into_iter().zip(life) {
            sc.life(p, n);
        }
        let id = sc.card(A, Battlefield, "Test Peak Fox");
        let mut s = Script::new(sc.build());
        attack(&mut s, id, B);
        assert_eq!(s.st.stack.len(), usize::from(pass));
        if pass {
            s.cast("Test Peak Feast").pass_all().pass_all();
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
    }
    let mut sc = setup(STEED);
    let id = sc.card(A, Battlefield, "Test Peak Steed");
    let walker = sc.card(B, Battlefield, "Test Peak Keeper");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("walker",|_,o| matches!(o,OptionDesc::AttackPlaneswalker{attacker,planeswalker} if *attacker==id && *planeswalker==walker));
    assert!(s.st.stack.is_empty());
}
#[test]
fn first_attack_rechecks_life_and_destination_but_dethrone_does_not() {
    for (effect, extra) in [
        ("gain", false),
        ("peace", false),
        ("kill", true),
        ("none", true),
    ] {
        let mut sc = setup(STEED);
        let id = sc.card(A, Battlefield, "Test Peak Steed");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("attacks the player with the most life or tied for most life")
                && text.contains("if it's attacking the player"),
            "{text}"
        );
        attack(&mut s, id, B);
        assert_eq!(s.st.stack.len(), 2);
        match effect {
            "gain" => {
                s.cast("Test Peak Feast").pass_all();
            }
            "peace" => {
                s.cast("Test Peak Peace").target_object(id).pass_all();
            }
            "kill" => {
                s.cast("Test Peak Storm").target_object(id).pass_all();
            }
            _ => {}
        }
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all().pass_all();
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(
            player_view(&s.st, A).phases.pending.len(),
            usize::from(extra),
            "{effect}"
        );
        if effect != "kill" {
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
            assert_eq!(s.st.object(id).tapped, !extra);
        }
        if effect == "none" {
            reach(&mut s, Step::BeginningOfCombat);
            attack(&mut s, id, C);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
            assert!(s.st.object(id).tapped);
        }
    }
}
#[test]
fn each_grant_triggers_and_only_creatures_with_counters_can_return() {
    let mut sc = setup(CROWN);
    let id = sc.card(A, Battlefield, "Test Peak Fox");
    let crown = sc.card(A, Battlefield, "Test Peak Crown");
    let stone = sc.card(A, Battlefield, "Test Peak Stone");
    sc.counters(stone, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(crown)).join(" ");
    assert!(text.contains("creature you control"), "{text}");
    attack(&mut s, id, B);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    s.cast("Test Peak Storm").target_object(stone).pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Peak Storm").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    reach(&mut s, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let back = s.find(A, Battlefield, "Test Peak Fox").unwrap();
    assert_ne!(id, back);
    assert_eq!(s.st.object(back).counters_of(CounterKind::PlusOne), 0);
    assert!(s.find(A, Graveyard, "Test Peak Stone").is_some());
}
#[test]
fn reject_unrelated_defender_conditions_and_malformed_grants() {
    for bad in [
        STEED.replace("withMostLife", "withLeastLife"),
        STEED.replace("FirstAttack$ True", "FirstCombat$ True"),
        STEED.replace("Creature.Self", "Creature.YouCtrl"),
        STEED.replace("if it's attacking", "unless it's attacking"),
        STEED.replace("Dethrone", "Dethrone:2"),
        CROWN.replace("AddKeyword$ Dethrone", "AddKeyword$ Dethrone:2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
