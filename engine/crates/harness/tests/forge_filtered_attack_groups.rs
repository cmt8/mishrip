//! D-2034. A filtered declaration identifies just the creatures that caused the trigger.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MARCH: &str = "Name:Test Crimson Trek\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ AttackersDeclared | ValidAttackers$ Fox.YouCtrl | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Gift:DB$ Pump | Defined$ TriggeredAttackers | KW$ Deathtouch\nOracle:Text.";
const FOX: &str = "Name:Test Bright Fur\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const WOLF: &str = "Name:Test Night Fur\nManaCost:2\nTypes:Creature Wolf\nPT:2/2\nOracle:";
const CHANGE: &str = "Name:Test Nightfall\nManaCost:0\nTypes:Instant\n\
A:SP$ Animate | ValidTgts$ Permanent | Types$ Creature,Frog | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Power$ 1 | Toughness$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Wolf Cry\nManaCost:3\nTypes:Artifact\n\
S:Mode$ Panharmonicon | ValidMode$ Attacks,AttackersDeclared,AttackersDeclaredOneTarget | ValidCard$ Permanent.YouCtrl | ValidCause$ Wolf | Description$ Text.\nOracle:Text.";

fn board(source: &str, echo: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[source, FOX, WOLF, CHANGE, echo], &[]),
        2034,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 3);
    }
    sc
}

#[test]
fn one_group_across_defenders_does_not_expand_to_other_attackers() {
    let mut sc = board(MARCH, ECHO);
    let source = sc.card(A, Battlefield, "Test Crimson Trek");
    sc.card(A, Battlefield, "Test Wolf Cry");
    let foxes = sc.cards(A, Battlefield, &["Test Bright Fur"; 2]);
    let wolf = sc.card(A, Battlefield, "Test Night Fur");
    sc.card(A, Hand, "Test Nightfall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Fox") && text.contains("gain deathtouch"),
        "{text}"
    );
    s.pass_all();
    for (attacker, defender) in [(foxes[0], B), (foxes[1], C), (wolf, B)] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    // The Wolf attacked too, but did not cause this ability to trigger.
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(player_view(&s.st, B).stack[0].attackers, foxes);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.cast("Test Nightfall")
        .target_object(foxes[0])
        .pass_all()
        .pass_all();
    for id in foxes {
        assert!(chars(&s.st, id).has(Keyword::Deathtouch));
    }
    assert!(!chars(&s.st, wolf).has(Keyword::Deathtouch));
}

#[test]
fn threshold_and_extra_trigger_both_use_the_matching_group() {
    let source = MARCH.replace("Fox.YouCtrl", "Fox.YouCtrl | ValidAttackersAmount$ GE2");
    for two in [false, true] {
        let mut sc = board(
            &source,
            &ECHO.replace("ValidCause$ Wolf", "ValidCause$ Fox"),
        );
        sc.card(A, Battlefield, "Test Crimson Trek");
        sc.card(A, Battlefield, "Test Wolf Cry");
        let first = sc.card(A, Battlefield, "Test Bright Fur");
        let second = sc.card(
            A,
            Battlefield,
            if two {
                "Test Bright Fur"
            } else {
                "Test Night Fur"
            },
        );
        let mut s = Script::new(sc.build());
        s.pass_all();
        for attacker in [first, second] {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        if two {
            s.respond(Response::Order(vec![1, 0]));
            assert_eq!(s.st.stack.len(), 2);
            for item in player_view(&s.st, A).stack {
                assert_eq!(item.attackers, [first, second]);
            }
        } else {
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn other_group_references_and_unknown_filters_stay_blocked() {
    for bad in [
        MARCH.replace("TriggeredAttackers", "TriggeredAttacker"),
        MARCH.replace("Fox.YouCtrl", "Fox.YouCtrl+Wrong"),
        MARCH.replace("KW$ Deathtouch", "KW$ Deathtouch | ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
