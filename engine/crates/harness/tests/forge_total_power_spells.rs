//! D-1811. See docs/rules-notes/d1811-total-power-spells.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Marsh Homecoming";
const SPELL: &str = "Name:Test Marsh Homecoming\nManaCost:1\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ X | ValidTgts$ Creature.YouOwn | MaxTotalTargetPower$ 3 | SubAbility$ Farewell | SpellDescription$ Text.\n\
SVar:Farewell:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\n\
SVar:X:Count$ValidGraveyard Creature.YouOwn\nOracle:Text.";
const EXILE: &str = "Name:Test Marsh Trap\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NAMES: [&str; 5] = [
    "Test Dune Rat",
    "Test Dune Slug",
    "Test Dune Hawk",
    "Test Dune Boar",
    "Test Dune Giant",
];
fn scene(spell: &str) -> (Script, [ObjectId; 5]) {
    let bodies: Vec<_> = NAMES
        .iter()
        .zip([-1, 0, 2, 4, 5])
        .map(|(name, n)| {
            format!("Name:{name}\nManaCost:2\nTypes:Creature Beast\nPT:{n}/3\nOracle:")
        })
        .collect();
    let mut cards = vec![spell, EXILE];
    cards.extend(bodies.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        1811,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[NAME, "Test Marsh Trap"]);
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Graveyard, NAMES[1]);
    let ids = NAMES.map(|name| sc.card(A, Graveyard, name));
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("total power 3 or less"), "{text}");
    s.cast(NAME);
    (s, ids)
}
fn finish(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
    s.pay();
}

#[test]
fn signed_completion_is_required_before_payment_and_the_spell_exiles_once() {
    let (mut s, [negative, zero, _, four, five]) = scene(SPELL);
    for id in [five, s.find(B, Graveyard, NAMES[1]).unwrap()] {
        assert!(!s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    s.target_object(four);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(negative).target_object(zero);
        finish(g);
        g.pass_all();
        assert!(g.find(A, Exile, NAME).is_some());
        for i in [0, 1, 3] {
            assert!(g.find(A, Battlefield, NAMES[i]).is_some());
        }
        assert!(g.find(B, Graveyard, NAMES[1]).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn zero_targets_exile_the_spell_but_all_illegal_targets_stop_it() {
    for targets in [0, 1, 2] {
        let (mut s, [negative, _, two, four, _]) = scene(SPELL);
        match targets {
            0 => {}
            1 => {
                s.target_object(negative);
            }
            _ => {
                s.target_object(negative).target_object(four);
            }
        }
        finish(&mut s);
        if targets != 0 {
            s.cast("Test Marsh Trap").target_object(negative).pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(A, Exile, NAME).is_some(), targets == 0);
        assert_eq!(s.find(A, Graveyard, NAME).is_some(), targets != 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(targets != 0)
        );
        assert!(s.st.still_there(two) && s.st.still_there(four));
    }
}

#[test]
fn a_partial_return_survives_if_the_remaining_total_fits() {
    let (mut s, [_, zero, two, _, _]) = scene(SPELL);
    s.target_object(zero).target_object(two);
    finish(&mut s);
    s.cast("Test Marsh Trap")
        .target_object(zero)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(A, Battlefield, NAMES[2]).is_some());
}

#[test]
fn without_the_followup_the_resolved_spell_goes_to_the_graveyard() {
    let plain = SPELL.replace(" | SubAbility$ Farewell", "").replace(
        "SVar:Farewell:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\n",
        "",
    );
    let (mut s, [_, _, two, _, _]) = scene(&plain);
    s.target_object(two);
    finish(&mut s);
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Battlefield, NAMES[2]).is_some());
}

#[test]
fn unsupported_costs_groups_and_destinations_remain_blocked() {
    for bad in [
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace("Origin$ Stack", "Origin$ Hand"),
        SPELL.replace("Destination$ Exile", "Destination$ Library"),
        SPELL.replace("Power$ 3", "Power$ X"),
        SPELL.replace("Power$ 3", "Power$ 3 | MaxTotalTargetCMC$ 2"),
        SPELL.replace("Creature.YouOwn", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
