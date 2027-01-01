//! D-1092. Targets of a sacrificed blocking creature.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::combat_role, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Frost Gate";
const GATE:&str="Name:Test Frost Gate
ManaCost:U
Types:Creature Wall
PT:0/5
K:Defender
A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature.blockedBySourceLKI | NumDmg$ 1 | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str =
    "Name:Test Frost Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nK:Flash\nOracle:Text.";
const OWL: &str = "Name:Test Frost Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nOracle:Text.";
const OUT: &str = "Name:Test Frost Calm\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Frost Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Frost Hide\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Shroud | SpellDescription$ Text.\nOracle:Text.";

fn scene(card: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, FOX, OWL, OUT, WIND, HIDE], &[]),
        1092,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, "Test Frost Fox");
    let other = sc.card(A, Battlefield, "Test Frost Owl");
    sc.cards(
        A,
        Hand,
        &["Test Frost Calm", "Test Frost Wind", "Test Frost Hide"],
    );
    let blocker = sc.card(B, Battlefield, NAME);
    let guard = sc.card(B, Battlefield, "Test Frost Owl");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(blocker)).join(" ");
    assert!(
        words.contains("target creature this creature is blocking"),
        "{words}"
    );
    s.pass_all();
    for id in [attacker, other] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
    }
    s.pass();
    assert!(
        !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility { source,.. } if *source==blocker))
    );
    s.pass();
    for (id, enemy) in [(blocker, attacker), (guard, other)] {
        s.pick("block",|_,o|matches!(o,OptionDesc::Block{blocker,attacker} if *blocker==id && *attacker==enemy));
    }
    s.pass().activate(NAME);
    let offered = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(offered, vec![attacker]);
    s.target_object(attacker).pay();
    (s, attacker, blocker)
}

#[test]
fn a_departed_blocker_remembers_the_same_attacker_even_after_combat_removal() {
    for removed in [false, true] {
        let (mut s, attacker, source) = scene(GATE);
        assert!(!s.st.objects.contains_key(&source));
        assert!(s.find(B, Graveyard, NAME).is_some());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if removed {
                g.pass()
                    .cast("Test Frost Calm")
                    .target_object(attacker)
                    .pay()
                    .pass_all();
                assert_eq!(combat_role(&g.st, attacker), (false, false));
            }
            g.pass_all();
            assert_eq!(g.st.object(attacker).damage_marked, 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn either_a_new_object_or_a_new_targeting_restriction_stops_the_damage() {
    for replace in [false, true] {
        let (mut s, attacker, _) = scene(GATE);
        s.pass()
            .cast(if replace {
                "Test Frost Wind"
            } else {
                "Test Frost Hide"
            })
            .target_object(attacker)
            .pay()
            .pass_all();
        if replace {
            s.cast("Test Frost Fox").pay().pass_all();
        }
        s.pass_all();
        let current = s.find(A, Battlefield, "Test Frost Fox").unwrap();
        assert_eq!(attacker != current, replace);
        assert_eq!(s.st.object(current).damage_marked, 0);
    }
}

#[test]
fn a_source_still_present_needs_the_current_relationship() {
    let (mut s, attacker, source) = scene(&GATE.replace("Sac<1/CARDNAME>", "0"));
    s.pass()
        .cast("Test Frost Calm")
        .target_object(source)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(attacker).damage_marked, 0);
}

#[test]
fn destruction_uses_the_same_departure_snapshot_and_invalid_qualifiers_are_blocked() {
    let removal = GATE
        .replace("DealDamage", "Destroy")
        .replace("NumDmg$ 1 | ", "");
    let (mut s, attacker, _) = scene(&removal);
    s.pass_all();
    assert!(!s.st.objects.contains_key(&attacker));
    assert!(s.find(A, Graveyard, "Test Frost Fox").is_some());
    for name in [
        "blockedBySourceThisTurn",
        "blockedBySourceLKI+attacking",
        "blockedByOtherLKI",
    ] {
        assert!(!forge_test_blockers(&GATE.replace("blockedBySourceLKI", name)).is_empty());
    }
}
