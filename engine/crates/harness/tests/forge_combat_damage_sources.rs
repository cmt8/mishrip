//! D-1604. See docs/rules-notes/d1604-combat-damage-sources.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GATE: &str = "Name:Test Amber Gate\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ DamageDoneOnce | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:AB$ DigUntil | Cost$ Sac<1/Card.TriggeredSources> | Valid$ Creature.sharesCreatureTypeWith Sacrificed | FoundDestination$ Battlefield | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True\nOracle:You may sacrifice one of them. If you do, reveal cards until you find a creature with a shared type.";
const RING: &str = "Name:Test Amber Ring\nManaCost:1\nTypes:Artifact\n\
T:Mode$ DamageDoneOnce | ValidSource$ Creature.withFlying+YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ PutCounter | Defined$ TriggeredSources | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Finish\n\
SVar:Finish:DB$ Draw\nOracle:Text.";
const FOX: &str =
    "Name:Test Amber Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nK:Flying\nOracle:Flying";
const CAT: &str = "Name:Test Amber Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/3\nOracle:";
const MOUSE: &str = "Name:Test Amber Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:2/3\nOracle:";
const DEN: &str = "Name:Test Amber Den\nManaCost:1\nTypes:Kindred Artifact Fox\nOracle:";
const VOID: &str = "Name:Test Amber Void\nManaCost:1\nTypes:Creature\nPT:1/3\nOracle:";
const MANY: &str = "Name:Test Amber Shifter\nManaCost:1\nTypes:Creature Shapeshifter\nPT:2/3\nK:Changeling\nOracle:Changeling";
const TAKE: &str = "Name:Test Amber Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Amber Death\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, FOX, CAT, MOUSE, DEN, VOID, MANY, TAKE, KILL], &[]),
        1604,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(
        A,
        Battlefield,
        if watch == GATE {
            "Test Amber Gate"
        } else {
            "Test Amber Ring"
        },
    );
    sc
}
fn attack(sc: Scenario, attackers: &[(ObjectId, PlayerId)]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &(attacker, defender) in attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(Vec::new()));
    }
    s.pass_all().pass_all();
    s
}
#[test]
fn each_recipient_has_a_separate_group_and_declining_reveals_nothing() {
    let mut sc = scene(GATE);
    let attackers = sc.cards(A, Battlefield, &["Test Amber Fox"; 3]);
    let idle = sc.card(A, Battlefield, "Test Amber Fox");
    let mut s = attack(
        sc,
        &[(attackers[0], B), (attackers[1], B), (attackers[2], C)],
    );
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all();
    let mut sizes = Vec::new();
    for _ in 0..2 {
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        let cards = s.options();
        sizes.push(cards.len());
        assert!(!cards.contains(&OptionDesc::Card { card: idle }));
        assert_eq!(
            cards.contains(&OptionDesc::Card { card: attackers[2] }),
            cards.len() == 1
        );
        s.respond(Response::Pick(vec![]));
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
    }
    sizes.sort();
    assert_eq!(sizes, [1, 2]);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn sacrifice_one_and_reveal_the_first_typed_creature_using_last_known_information() {
    let mut sc = scene(GATE);
    let fox = sc.card(A, Battlefield, "Test Amber Fox");
    let cat = sc.card(A, Battlefield, "Test Amber Cat");
    let top = sc.cards(
        A,
        Library,
        &["Test Amber Shifter", "Test Amber Den", "Test Amber Cat"],
    );
    let mut s = attack(sc, &[(fox, B), (cat, B)]);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
        assert!(g.st.still_there(cat));
        assert!(g.find(A, Graveyard, "Test Amber Fox").is_some());
        assert!(g.find(A, Battlefield, "Test Amber Shifter").is_some());
        assert!(
            g.st.zones.list(Library, A)[..2]
                .iter()
                .all(|id| top[1..].contains(id))
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_typeless_sacrifice_has_no_match_even_with_changeling() {
    let mut sc = scene(GATE);
    let void = sc.card(A, Battlefield, "Test Amber Void");
    sc.card(A, Library, "Test Amber Shifter");
    let mut s = attack(sc, &[(void, B)]);
    s.pass_all().respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.list(Library, A).len(), 9);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==9)),
        1
    );
}
#[test]
fn departed_or_stolen_attackers_are_no_longer_sacrificable() {
    for spell in ["Test Amber Theft", "Test Amber Death"] {
        let mut sc = scene(GATE);
        let fox = sc.card(A, Battlefield, "Test Amber Fox");
        sc.card(B, Hand, spell);
        let mut s = attack(sc, &[(fox, B)]);
        s.pass()
            .cast(spell)
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}
#[test]
fn counter_each_member_even_if_stolen_and_draw_only_once() {
    for (valid, cat_count) in [
        ("Creature.withFlying+YouCtrl", 0),
        ("Fox.YouCtrl,Cat.YouCtrl", 1),
    ] {
        let mut sc = scene(&RING.replace("Creature.withFlying+YouCtrl", valid));
        let foxes = sc.cards(A, Battlefield, &["Test Amber Fox"; 2]);
        let cat = sc.card(A, Battlefield, "Test Amber Cat");
        let mouse = sc.card(A, Battlefield, "Test Amber Mouse");
        sc.card(B, Hand, "Test Amber Theft");
        let mut s = attack(sc, &[(foxes[0], B), (foxes[1], B), (cat, B), (mouse, B)]);
        let ring = s.find(A, Battlefield, "Test Amber Ring").unwrap();
        let words = rules_text(s.st.card_def(ring)).join(" ");
        assert!(
            words.contains("one or more") && words.contains("each of those creatures"),
            "{words}"
        );
        assert_eq!(s.st.stack.len(), 1);
        s.pass()
            .cast("Test Amber Theft")
            .target_object(foxes[0])
            .pass_all()
            .pass_all();
        for (id, n) in [(foxes[0], 1), (foxes[1], 1), (cat, cat_count), (mouse, 0)] {
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n);
        }
        assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    }
}
#[test]
fn reject_other_costs_and_incompatible_source_groups() {
    for bad in [
        GATE.replace("Sac<1/", "Sac<2/"),
        GATE.replace("DamageDoneOnce", "DamageDone"),
        GATE.replace("CombatDamage$ True", "CombatDamage$ False"),
        GATE.replace("Creature.sharesCreatureTypeWith Sacrificed", "Creature"),
        RING.replace("Defined$ TriggeredSources", "Defined$ TriggeredSource"),
        RING.replace("DB$ Draw", "DB$ Draw | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
