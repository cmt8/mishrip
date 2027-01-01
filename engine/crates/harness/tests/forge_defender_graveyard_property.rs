//! D-2483. CR 108.4, 400.7, 508.5, 508.7 and 608.2b.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WOLF: &str = "Name:Test Wake Wolf\nManaCost:4\nTypes:Creature Wolf\nPT:3/4\nK:Encore:2 B\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Raise | TriggerDescription$ Text.\n\
SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | ValidTgts$ Creature.DefenderCtrl | Destination$ Battlefield | GainControl$ True\nOracle:Raise it to the battlefield under your control.";
const LAND: &str = "Name:Test Wake Cove\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ B\n\
A:AB$ Animate | Cost$ 1 | Defined$ Self | Power$ 2 | Toughness$ 2 | Types$ Creature,Rat | Colors$ Black | OverwriteColors$ True | Keywords$ Menace | Triggers$ Raid | SpellDescription$ Text.\n\
SVar:Raid:Mode$ Attacks | ValidCard$ Creature.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card.DefenderCtrl\nOracle:Text.";
const BAT: &str = "Name:Test Wake Bat\nManaCost:1\nTypes:Creature Bat\nPT:2/1\nOracle:";
const WALKER: &str = "Name:Test Wake Sage\nManaCost:2\nTypes:Legendary Planeswalker Guide\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CHANGE: &str = "Name:Test Wake Beacon\nManaCost:0\nTypes:Artifact\nK:Flash\n\
 T:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";
const BOUNCE: &str = "Name:Test Wake Ferry\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &str) -> (Scenario, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[extra, BAT, WALKER, CHANGE, BOUNCE], &[]),
        2483,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    for p in [A, C] {
        sc.card(p, Graveyard, "Test Wake Bat");
    }
    let cards = sc.cards(B, Graveyard, &["Forest", "Test Wake Bat"]);
    (sc, cards)
}

fn offered(s: &Script) -> Vec<ObjectId> {
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn attacking_a_walker_reanimates_from_its_controllers_graveyard() {
    let (mut sc, cards) = scene(WOLF);
    let attacker = sc.card(A, Battlefield, "Test Wake Wolf");
    let planeswalker = sc.card(B, Battlefield, "Test Wake Sage");
    sc.counters(planeswalker, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("target creature card from defending player's graveyard")
            && text.contains("under your control"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    });
    assert_eq!(offered(&s), [cards[1]]);
    s.target_object(cards[1]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let bat = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| g.name(id) == "Test Wake Bat")
            .unwrap();
        assert_eq!(g.st.object(bat).owner, B);
        assert_eq!(controller_of(&g.st, bat), A);
        assert_ne!(bat, cards[1]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn only_reselecting_a_new_defender_invalidates_the_target_after_the_attacker_leaves() {
    for change in [false, true] {
        let (mut sc, cards) = scene(WOLF);
        let attacker = sc.card(A, Battlefield, "Test Wake Wolf");
        sc.cards(A, Hand, &["Test Wake Beacon", "Test Wake Ferry"]);
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        assert_eq!(offered(&s), [cards[1]]);
        s.target_object(cards[1]);
        if change {
            s.cast("Test Wake Beacon")
                .pay()
                .pass_all()
                .target_object(attacker)
                .pass_all()
                .pick("accept", |_, o| *o == OptionDesc::Accept)
                .pick("change", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker,
                        defender: C,
                    }
                });
        }
        s.cast("Test Wake Ferry")
            .target_object(attacker)
            .pass_all()
            .pass_all();
        assert_eq!(s.find(B, Graveyard, "Test Wake Bat").is_some(), change);
        assert!(s.find(C, Graveyard, "Test Wake Bat").is_some());
    }
}

#[test]
fn two_animations_grant_independent_attacks_on_the_same_graveyard() {
    let (mut sc, cards) = scene(LAND);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let attacker = sc.card(A, Battlefield, "Test Wake Cove");
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.activate("Test Wake Cove").pay().pass_all();
    }
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    for &card in &cards {
        let targets = offered(&s);
        assert_eq!(targets.len(), 2);
        assert!(cards.iter().all(|id| targets.contains(id)));
        s.target_object(card);
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.find(B, Exile, "Forest").is_some());
    assert!(s.find(B, Exile, "Test Wake Bat").is_some());
}

#[test]
fn property_requires_the_sources_own_attack_and_a_consistent_owner() {
    for bad in [
        WOLF.replace("Card.Self", "Creature.YouCtrl"),
        WOLF.replace("Creature.DefenderCtrl", "Creature.DefenderCtrl+YouCtrl"),
        WOLF.replace(
            "Origin$ Graveyard",
            "Origin$ Graveyard | TargetsWithDefinedController$ You",
        ),
        WOLF.replace("Creature.DefenderCtrl", "Card.DefenderCtrl"),
        WOLF.replace(
            "Attacks | ValidCard$ Card.Self",
            "ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
