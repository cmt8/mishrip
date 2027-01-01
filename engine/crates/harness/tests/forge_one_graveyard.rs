//! D-163. Invented target groups. See docs/rules-notes/d163-one-graveyard.md.

use card_model::describe::rules_text;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{Event, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SWAP: &str = "Name:Test Switch\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell,Activated,Triggered | Optional$ True | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn trail(count: u8, where_from: &str) -> String {
    format!(
        "Name:Test Trail\nManaCost:1\nTypes:Creature Human Scout\nPT:1/1\n\
        A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card.OppOwn | TargetMin$ {count} | TargetMax$ {count} | SubAbility$ Go | SpellDescription$ Text.\n\
        SVar:Go:DB$ Explore\nOracle:The targets come from {where_from}."
    )
}

fn scenario(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(4),
        forge_test_catalog(&[text, SWAP, REMOVE], &[]),
        163,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Zone::Battlefield, "Test Trail");
    sc.card(A, Zone::Library, "Forest");
    sc
}

fn offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(o),
            } => *o,
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

fn can_activate(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. }))
}

// CR 601.2c. Every offered first choice has at least one completion,
// even if there are enough cards in total across several graveyards.
#[test]
fn only_a_graveyard_with_enough_targets_can_supply_the_first_card() {
    for n in [2, 3, 5] {
        for enough in [true, false] {
            let mut sc = scenario(&trail(n, "an opponent's graveyard"));
            sc.library(A, "Forest", 2);
            sc.cards(A, Zone::Graveyard, &vec!["Forest"; n as usize]);
            sc.cards(B, Zone::Graveyard, &vec!["Forest"; n as usize - 1]);
            let mut pool = sc.cards(
                C,
                Zone::Graveyard,
                &vec!["Forest"; n as usize - usize::from(!enough)],
            );
            sc.card(D, Zone::Graveyard, "Forest");
            let mut s = Script::new(sc.build());
            assert_eq!(can_activate(&s), enough);
            if enough {
                s.activate("Test Trail");
                while !pool.is_empty() {
                    assert_eq!(offered(&s), pool);
                    s.target_object(pool.pop().unwrap());
                }
                s.pass_all();
                assert_eq!(s.st.zones.list(Zone::Graveyard, C).len(), 0);
                assert_eq!(
                    s.count(|e| matches!(e, Event::Explored { player: A, .. })),
                    1
                );
            }
        }
    }
}

#[test]
fn first_choice_restricts_the_remaining_slots() {
    let mut sc = scenario(&trail(2, "an opponent’s graveyard"));
    let ids = sc.cards(B, Zone::Graveyard, &["Forest"; 2]);
    sc.cards(C, Zone::Graveyard, &["Forest"; 2]);
    let mut s = Script::new(sc.build());
    s.activate("Test Trail");
    assert_eq!(offered(&s).len(), 4);
    s.target_object(ids[0]);
    assert_eq!(offered(&s), &[ids[1]]);
}

// CR 115.7d–e. Retargeting both cards to another graveyard is legal,
// even though changing just one would not be. No later step can mix two.
#[test]
fn a_new_graveyard_for_the_whole_group() {
    for switch in [true, false] {
        let mut sc = scenario(&trail(2, "an opponent's graveyard"));
        let old = sc.cards(B, Zone::Graveyard, &["Forest"; 2]);
        let new = sc.cards(C, Zone::Graveyard, &["Forest"; 3]);
        let short = sc.card(D, Zone::Graveyard, "Forest");
        sc.card(A, Zone::Hand, "Test Switch");
        let mut s = Script::new(sc.build());
        s.activate("Test Trail")
            .target_object(old[0])
            .target_object(old[1]);
        let ability = s.st.stack.last().unwrap().id;
        s.cast("Test Switch").target_object(ability).pass_all();
        assert!(!offered(&s).contains(&short));
        assert!(offered(&s).contains(&new[0]));
        if switch {
            s.target_object(new[0]);
            assert_eq!(offered(&s), &new[1..]);
            s.target_object(new[1]);
        } else {
            s.target_object(old[0]);
        }
        s.pass_all();
        assert_eq!(
            s.st.zones.list(Zone::Graveyard, B).len(),
            if switch { 2 } else { 0 }
        );
        assert_eq!(
            s.st.zones.list(Zone::Graveyard, C).len(),
            if switch { 1 } else { 3 }
        );
    }
}

#[test]
fn an_already_illegal_target_may_be_kept() {
    let mut sc = scenario(&trail(2, "an opponent's graveyard"));
    let old = sc.cards(B, Zone::Graveyard, &["Forest"; 2]);
    let new = sc.card(C, Zone::Graveyard, "Forest");
    sc.cards(A, Zone::Hand, &["Test Switch", "Test Lift"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Trail")
        .target_object(old[0])
        .target_object(old[1]);
    let ability = s.st.stack.last().unwrap().id;
    s.cast("Test Lift").target_object(old[1]).pass_all();
    s.cast("Test Switch").target_object(ability).pass_all();
    assert!(offered(&s).contains(&new));
    s.target_object(new).pass_all();
    assert!(s.st.objects.contains_key(&old[0]));
    assert!(!s.st.objects.contains_key(&new));
    assert_eq!(s.count(|e| matches!(e, Event::Explored { .. })), 1);
}

#[test]
fn the_plural_permits_several_opponents_and_the_ambiguous_form_blocks() {
    let mut sc = scenario(&trail(2, "your opponents' graveyards"));
    let b = sc.card(B, Zone::Graveyard, "Forest");
    let c = sc.card(C, Zone::Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Zone::Battlefield, "Test Trail").unwrap();
    assert!(
        rules_text(s.st.card_def(source))
            .join(" ")
            .contains("your opponents' graveyards")
    );
    s.activate("Test Trail")
        .target_object(b)
        .target_object(c)
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Explored { .. })), 1);
    for words in [
        "another zone",
        "an opponent's graveyard or from your opponents' graveyards",
    ] {
        assert!(!forge_test_blockers(&trail(2, words)).is_empty());
    }
}

// The graveyard group does not constrain the next "target". Exercise
// both destruction filters and a separate target in a different graveyard.
#[test]
fn an_independent_target_after_returning_a_group_to_hand() {
    for (count, next) in [
        (2, "Destroy | ValidTgts$ Artifact,Enchantment"),
        (2, "Destroy | ValidTgts$ Creature.attacking"),
        (
            3,
            "ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn",
        ),
    ] {
        let text = trail(count, "an opponent's graveyard")
            .replace("Destination$ Exile", "Destination$ Hand")
            .replace("DB$ Explore", &format!("DB$ {next}"));
        let trinket = "Name:Test Totem\nManaCost:1\nTypes:Artifact\nOracle:Text.";
        let mut sc = Scenario::new(
            GameConfig::free_for_all(4),
            forge_test_catalog(&[&text, trinket], &[]),
            163,
        );
        sc.turn(D, Step::PrecombatMain);
        sc.card(A, Zone::Battlefield, "Test Trail");
        let attacking = next.contains("attacking");
        let extra = if count == 3 {
            sc.card(A, Zone::Graveyard, "Test Trail")
        } else if attacking {
            sc.card(D, Zone::Battlefield, "Test Trail")
        } else {
            sc.card(D, Zone::Battlefield, "Test Totem")
        };
        let pool = sc.cards(C, Zone::Graveyard, &vec!["Forest"; count as usize]);
        sc.cards(B, Zone::Graveyard, &vec!["Forest"; count as usize]);
        let mut s = Script::new(sc.build());
        if attacking {
            s.pass_all().pass_all();
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: extra,
                    defender: A,
                }
            });
        }
        s.pass().activate("Test Trail");
        for (i, &target) in pool.iter().enumerate() {
            if i > 0 {
                assert_eq!(offered(&s), &pool[i..]);
            }
            s.target_object(target);
        }
        assert_eq!(offered(&s), &[extra]);
        s.target_object(extra).pass_all();
        assert_eq!(s.st.zones.list(Zone::Hand, C).len(), count as usize);
        assert!(!s.st.objects.contains_key(&extra));
        if count == 3 {
            assert_eq!(s.st.zones.battlefield.len(), 2);
        } else {
            assert_eq!(s.st.zones.list(Zone::Graveyard, D).len(), 1);
        }
    }
}
