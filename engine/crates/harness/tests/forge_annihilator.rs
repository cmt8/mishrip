//! D-547. See docs/rules-notes/d547-annihilator.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WORM: &str = "Test Wurm";
const ATTACKER: &str =
    "Name:Test Wurm\nManaCost:4\nTypes:Creature Wurm\nPT:2/2\nK:Annihilator:2\nOracle:Text.";
const GRANT: &str = "Name:Test Hunger\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Trample & Annihilator:1 | Description$ Text.\nOracle:Text.";
const PW: &str = "Name:Test Shield\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SCOURGE: &str = "Name:Test Scourge\nManaCost:1\nTypes:Creature Wurm\nPT:1/1\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Spawn | TriggerDescription$ Text.\nSVar:Spawn:DB$ Token | TokenScript$ test_hatchling | TokenAttacking$ True | TokenTapped$ True\nOracle:Text.";
const HATCH: &str = "Name:Test Hatchling\nManaCost:no cost\nTypes:Creature Wurm\nPT:1/1\nK:Annihilator:2\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[ATTACKER, GRANT, PW, REMOVE, SCOURGE],
            &[("test_hatchling", HATCH)],
        ),
        547,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(B, Battlefield, "Forest");
    sc
}
#[test]
fn cr_702_86a_defending_player_chooses_before_blocks_even_if_attacker_leaves() {
    for walker in [true, false] {
        let mut sc = setup();
        let attacker = sc.card(A, Battlefield, WORM);
        sc.card(A, Hand, "Test Fade");
        let defender = C;
        let attack = if walker {
            let pw = sc.card(C, Battlefield, "Test Shield");
            sc.counters(pw, CounterKind::LOYALTY, 5);
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: pw,
            }
        } else {
            OptionDesc::Attack { attacker, defender }
        };
        sc.cards(C, Battlefield, &["Forest"; 3]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(attacker)).join(" ");
        assert!(
            text.contains("Annihilator 2")
                && text.contains("defending player sacrifices 2 permanents"),
            "{text}"
        );
        s.pass_all().pick("attack", |_, o| *o == attack);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Fade").target(WORM).pay().pass_all().pass_all();
        assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Sacrifice));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        assert_eq!(s.options().len(), 3 + usize::from(walker));
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.respond(Response::Pick(vec![0, 1]));
            assert_eq!(g.st.zones.graveyards[C.index()].len(), 2);
            assert!(g.st.zones.graveyards[B.index()].is_empty());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_702_86b_granted_and_printed_instances_choose_independently() {
    let mut sc = setup();
    let attacker = sc.card(A, Battlefield, WORM);
    sc.card(A, Battlefield, "Test Hunger");
    sc.cards(C, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    let mut amounts = Vec::new();
    for _ in 0..2 {
        s.pass_all();
        assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Sacrifice));
        let Primitive::PickN { min, max } = s.decision().prim else {
            panic!()
        };
        assert_eq!(min, max);
        amounts.push(min);
        s.respond(Response::Pick((0..min).collect()))
            .keep_graveyard_order();
    }
    amounts.sort();
    assert_eq!(amounts, [1, 2]);
    assert_eq!(s.st.zones.graveyards[C.index()].len(), 3);
}
#[test]
fn cr_609_3_fewer_available_permanents() {
    let mut sc = setup();
    let attacker = sc.card(A, Battlefield, WORM);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(B, Graveyard, "Forest").is_some());
}
#[test]
fn cr_508_4_an_attacking_token_did_not_attack() {
    let mut sc = setup();
    let attacker = sc.card(A, Battlefield, "Test Scourge");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    if s.kind() != ChoiceKind::Priority {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.find(A, Battlefield, "Test Hatchling").is_some());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_amounts_stay_blocked() {
    for n in ["-1", "1:2", "X", "0", "+2", "1.5"] {
        let needle = format!("Annihilator:{n}");
        assert!(!forge_test_blockers(&ATTACKER.replace("Annihilator:2", &needle)).is_empty());
        assert!(!forge_test_blockers(&GRANT.replace("Annihilator:1", &needle)).is_empty());
    }
}
