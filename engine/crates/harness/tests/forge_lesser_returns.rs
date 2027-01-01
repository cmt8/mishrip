//! D-1237. See docs/rules-notes/d1237-lesser-returns.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    stack::Target,
    testing::Scenario,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ALTAR: &str = r#"Name:Test Slate Altar
ManaCost:2
Types:Enchantment
T:Mode$ Sacrificed | ValidCard$ Creature.YouCtrl | Execute$ Wake | OptionalDecider$ You | TriggerZones$ Battlefield | ResolvedLimit$ 1 | TriggerDescription$ Text.
SVar:Wake:DB$ ChangeZone | ValidTgts$ Creature.cmcLTValue+YouOwn | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True
SVar:Value:TriggeredCard$CardManaCost
Oracle:You may return a target with lesser mana value. Do this only once each turn."#;
const GATE: &str = r#"Name:Test Slate Gate
ManaCost:6
Types:Creature Bird
PT:3/4
K:Flying
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self,Creature.Other+YouCtrl+withFlying | Execute$ Wake | TriggerDescription$ Text.
SVar:Wake:DB$ ChangeZone | ValidTgts$ Creature.cmcLTValue+YouOwn+NotDefinedTriggeredCard | Origin$ Graveyard | Destination$ Battlefield
SVar:Value:TriggeredCard$CardManaCost
Oracle:Return another target with lesser mana value."#;
const OFFER: &str = "Name:Test Slate Scale\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ Sac<1/Creature> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Slate Mirror\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Slate Rain\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Slate Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Test Slate Hawk";
const CHEAP: &str = "Test Slate Fox";
const TIE: &str = "Test Slate Bull";
const MIRROR: &str = "Test Slate Mirror";
const OWN: &str = "Test Slate Gate";

fn game(watch: &str) -> (Script, ObjectId, ObjectId, ObjectId) {
    let card = |name, mv| {
        format!("Name:{name}\nManaCost:{mv}\nTypes:Creature Bird\nPT:2/2\nK:Flying\nOracle:Flying")
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                watch,
                OFFER,
                COPY,
                KILL,
                EXILE,
                &card(BIRD, 5),
                &card(CHEAP, 2),
                &card(TIE, 5),
            ],
            &[],
        ),
        1237,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let observer = if watch == ALTAR {
        "Test Slate Altar"
    } else {
        OWN
    };
    sc.cards(A, Battlefield, &[observer, "Test Slate Scale"]);
    let bird = sc.card(A, Battlefield, BIRD);
    let next = sc.card(A, Battlefield, TIE);
    sc.counters(next, card_model::CounterKind::FINALITY, 1);
    let mirror = sc.card(A, Battlefield, MIRROR);
    sc.cards(A, Hand, &["Test Slate Rain", "Test Slate Dust"]);
    sc.cards(A, Graveyard, &[CHEAP, TIE, "Forest"]);
    sc.card(B, Graveyard, CHEAP);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, observer).unwrap())).join(" ");
    assert!(text.contains("lesser mana value"), "{text}");
    assert!(
        text.contains(if watch == ALTAR {
            "only once each turn"
        } else {
            "another target"
        }),
        "{text}"
    );
    (s, bird, next, mirror)
}

fn legal(s: &Script) -> Vec<String> {
    let mut choices = s
        .options()
        .iter()
        .map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => {
                assert_eq!(s.st.object(*id).owner, A);
                s.name(*id)
            }
            other => panic!("{other:?}"),
        })
        .collect::<Vec<_>>();
    choices.sort();
    choices
}
fn sacrifice(s: &mut Script, id: ObjectId) {
    s.activate("Test Slate Scale").pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
fn answer(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("return", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn a_copy_can_return_itself_after_a_sacrifice_but_another_excludes_the_new_card() {
    for watch in [ALTAR, GATE] {
        let (mut s, bird, _, mirror) = game(watch);
        s.activate(MIRROR).target_object(bird).pay().pass_all();
        sacrifice(&mut s, mirror);
        if watch == ALTAR {
            assert_eq!(legal(&s), [CHEAP, MIRROR]);
            s.target(MIRROR).pass_all();
            answer(&mut s, true);
            let new = s.find(A, Battlefield, MIRROR).unwrap();
            assert!(s.st.object(new).tapped);
        } else {
            assert_eq!(legal(&s), [CHEAP]);
            s.target(CHEAP).pass_all();
            let new = s.find(A, Battlefield, CHEAP).unwrap();
            assert!(!s.st.object(new).tapped);
            assert!(s.find(A, Graveyard, MIRROR).is_some());
        }
    }
}
#[test]
fn the_source_itself_can_trigger_and_a_tie_fails() {
    let (mut s, _, _, _) = game(GATE);
    s.cast("Test Slate Rain").target(OWN).pay().pass_all();
    assert_eq!(legal(&s), [TIE, CHEAP]);
    s.target(TIE).pass_all();
    assert!(s.find(A, Graveyard, TIE).is_none());
}
#[test]
fn pending_instances_share_only_the_accepted_return() {
    for accept in [false, true] {
        let (mut s, bird, next, mirror) = game(ALTAR);
        s.activate(MIRROR).target_object(bird).pay().pass_all();
        sacrifice(&mut s, mirror);
        s.target(CHEAP);
        sacrifice(&mut s, bird);
        s.target(MIRROR);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        answer(&mut s, accept);
        s.pass_all().pass_all();
        if !accept {
            answer(&mut s, true);
        }
        assert!(
            s.find(A, Battlefield, if accept { MIRROR } else { CHEAP })
                .is_some()
        );
        assert!(
            s.find(A, Graveyard, if accept { CHEAP } else { MIRROR })
                .is_some()
        );
        sacrifice(&mut s, next);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn losing_the_target_leaves_the_choice_available() {
    let (mut s, bird, next, mirror) = game(ALTAR);
    s.activate(MIRROR).target_object(bird).pay().pass_all();
    sacrifice(&mut s, mirror);
    s.target(MIRROR);
    let dead = s.find(A, Graveyard, MIRROR).unwrap();
    s.cast("Test Slate Dust")
        .target_object(dead)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    sacrifice(&mut s, next);
    assert_eq!(legal(&s), [CHEAP]);
    s.target(CHEAP).pass_all();
    answer(&mut s, true);
}
#[test]
fn require_one_departure_one_target_and_a_supported_action() {
    for bad in [
        ALTAR.replace("TriggeredCard$CardManaCost", "TriggeredCard$CardPower"),
        ALTAR.replace("YouOwn", "YouOwn+NotDefinedTriggeredCard"),
        ALTAR.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        ALTAR.replace("ValidTgts$", "TargetMax$ 2 | ValidTgts$"),
        ALTAR.replace("Destination$ Battlefield", "Destination$ Exile"),
        GATE.replace("NotDefinedTriggeredCard", "NotDefinedSelf"),
        GATE.replace("Origin$ Battlefield", "Origin$ Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn sacrifice_sees_the_cost_even_with_an_exile_replacement_while_death_does_not() {
    for watch in [ALTAR, GATE] {
        let (mut s, _, next, _) = game(watch);
        sacrifice(&mut s, next);
        assert!(s.find(A, engine_core::zones::Zone::Exile, TIE).is_some());
        if watch == GATE {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        } else {
            assert_eq!(legal(&s), [CHEAP]);
            s.target(CHEAP).pass_all();
            answer(&mut s, true);
        }
    }
}
