//! D-763. See docs/rules-notes/d763-equipped-combat.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KNIFE: &str = "Name:Test Watchman's Knife\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:1\n\
 S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ First Strike | IsPresent$ Creature.EquippedBy+blockingValid Goblin,Creature.EquippedBy+blockingValid Orc,Goblin.blockingValid Creature.EquippedBy,Orc.blockingValid Creature.EquippedBy | Description$ Text.\n\
 Oracle:Equipped creature has first strike as long as it's blocking or blocked by a Goblin or Orc.\\nEquip {1}";
const NAME: &str = "Test Watchman's Knife";
const FOX: &str = "Name:Test Stalking Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Clear Path\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn fight(attack: bool, kind: &str) -> (Script, ObjectId, ObjectId, ObjectId) {
    let enemy = format!("Name:Test Rival\nManaCost:2\nTypes:Creature {kind}\nPT:2/2\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KNIFE, FOX, KILL, &enemy], &[]),
        763,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let gear = sc.card(A, Battlefield, NAME);
    let fox = sc.card(if attack { A } else { B }, Battlefield, "Test Stalking Fox");
    let rival = sc.card(if attack { B } else { A }, Battlefield, "Test Rival");
    sc.attach(gear, fox);
    sc.card(A, Hand, "Test Clear Path");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("blocking or blocked by a Goblin or Orc"),
        "{text}"
    );
    let who = if attack { fox } else { rival };
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: who,
                defender: B,
            }
        })
        .pass_all();
    assert!(!chars(&s.st, fox).has(Keyword::FirstStrike));
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==who),
    );
    (s, gear, fox, rival)
}
#[test]
fn use_the_other_creatures_subtype_in_either_direction() {
    for attack in [false, true] {
        for kind in ["Orc", "Goblin", "Bear"] {
            let (mut s, _, fox, rival) = fight(attack, kind);
            let first = kind != "Bear";
            assert_eq!(chars(&s.st, fox).has(Keyword::FirstStrike), first);
            let view = player_view(&s.st, B);
            let seen = view.battlefield.iter().find(|o| o.id == fox).unwrap();
            assert_eq!(seen.keywords.contains(&Keyword::FirstStrike), first);
            let n = s.events.len();
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pass_all();
                assert!(!g.st.still_there(rival));
                assert_eq!(g.st.still_there(fox), first);
                if first {
                    assert!(!chars(&g.st, fox).has(Keyword::FirstStrike));
                    g.pass_all();
                    assert_eq!(g.st.player(B).life, 40);
                }
            }
            assert_eq!(&s.events[n..], saved.events);
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn a_vanished_blocker_or_equipment_ends_the_effect_before_damage() {
    for remove_equipment in [false, true] {
        let (mut s, gear, fox, rival) = fight(true, "Goblin");
        assert!(chars(&s.st, fox).has(Keyword::FirstStrike));
        s.cast("Test Clear Path")
            .target_object(if remove_equipment { gear } else { rival })
            .pass_all();
        assert!(!chars(&s.st, fox).has(Keyword::FirstStrike));
        assert!(s.st.combat.as_ref().unwrap().attackers[0].blocked);
        s.pass_all();
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.still_there(fox), !remove_equipment);
    }
}
#[test]
fn asymmetry_and_noncreature_tests_cannot_become_symmetric_conditions() {
    for bad in [
        KNIFE.replace(",Orc.blockingValid Creature.EquippedBy", ""),
        KNIFE.replace("Goblin", "Forest"),
        KNIFE.replace("AffectedDefined$ Equipped", "AffectedDefined$ Self"),
        KNIFE.replace(
            " | Description$ Text.",
            " | PresentCompare$ GE2 | Description$ Text.",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
