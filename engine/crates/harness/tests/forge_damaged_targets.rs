//! D-2406. CR 115.4, 120.3, 608.2b, 615.6, 707.10c (2026-11-06).
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const AGAIN: &str = "Name:Test Singe Again\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any.wasDealtDamageThisTurn | NumDmg$ 1 | SubAbility$ Learn | SpellDescription$ Text.\n\
    SVar:Learn:DB$ Draw\nOracle:Text.";
const TAP: &str = "Name:Test First Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Evening Tax\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Douse\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Sudden Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Sudden Veil\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Second Spark\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const MOVE: &str = "Name:Test Switch Spark\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Cinder Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/4\nOracle:";
const WALKER: &str = "Name:Test Cinder Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Cinder Siege\nManaCost:2\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Cinder Tower\nManaCost:no cost\nColors:red\nTypes:Creature Wall\nPT:0/4\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                AGAIN, TAP, LOSS, WARD, BACK, VEIL, COPY, MOVE, CAT, WALKER, SIEGE,
            ],
            &[],
        ),
        2406,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc
}

fn targets(s: &Script) -> Vec<Target> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target { target } => Some(*target),
            _ => None,
        })
        .collect()
}

#[test]
fn recipients_are_specific_and_neither_life_loss_nor_prevention_counts() {
    let mut sc = scene();
    let card = sc.card(A, Hand, "Test Singe Again");
    sc.cards(
        A,
        Hand,
        &[
            "Test Evening Tax",
            "Test Douse",
            "Test First Spark",
            "Test First Spark",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("any target that was dealt damage this turn"),
        "{text}"
    );
    s.cast("Test Evening Tax")
        .target_player(A)
        .pass_all()
        .cast("Test Douse")
        .target_player(B)
        .pass_all()
        .cast("Test First Spark")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 40);
    assert!(!s.can_cast("Test Singe Again"));
    s.cast("Test First Spark").target_player(C).pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Singe Again");
    assert_eq!(targets(&s), [Target::Player(C)]);
    s.target_player(C).pass_all();
    assert_eq!(s.st.player(C).life, 38);
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
}

#[test]
fn damage_to_a_walker_or_battle_leaves_no_damage_marks_and_still_counts() {
    let mut sc = scene();
    let siege = sc.card(B, Battlefield, "Test Cinder Siege");
    let walker = sc.card(C, Battlefield, "Test Cinder Guard");
    sc.counters(siege, CounterKind::DEFENSE, 4);
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.cards(
        A,
        Hand,
        &[
            "Test First Spark",
            "Test First Spark",
            "Test Singe Again",
            "Test Singe Again",
        ],
    );
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: C });
    for id in [siege, walker] {
        s.cast("Test First Spark").target_object(id).pass_all();
        assert_eq!(s.st.object(id).damage_marked, 0);
    }
    for id in [siege, walker] {
        s.cast("Test Singe Again");
        assert_eq!(targets(&s).len(), 2);
        s.target_object(id).pass_all();
    }
    assert_eq!(s.st.object(siege).counters_of(CounterKind::DEFENSE), 2);
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 2);
}

#[test]
fn removed_marks_do_not_erase_damage_and_returning_is_a_fresh_object() {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, "Test Cinder Cat");
    sc.cards(
        A,
        Hand,
        &[
            "Test First Spark",
            "Test Singe Again",
            "Test Singe Again",
            "Test Sudden Retreat",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test First Spark").target_object(cat).pass_all();
    execute(&mut s.st, GameAction::RemoveDamage { object: cat });
    s.cast("Test Singe Again")
        .target_object(cat)
        .cast("Test Sudden Retreat")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Island").is_none());
    s.cast("Test Cinder Cat").pass_all();
    assert!(!s.can_cast("Test Singe Again"));
}

#[test]
fn new_hexproof_makes_the_only_target_illegal_and_stops_the_draw() {
    let mut sc = scene();
    let cat = sc.card(B, Battlefield, "Test Cinder Cat");
    sc.cards(A, Hand, &["Test First Spark", "Test Singe Again"]);
    sc.card(B, Hand, "Test Sudden Veil");
    let mut s = Script::new(sc.build());
    s.cast("Test First Spark")
        .target_object(cat)
        .pass_all()
        .cast("Test Singe Again")
        .target_object(cat)
        .pass()
        .cast("Test Sudden Veil")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(cat).damage_marked, 1);
    assert!(s.st.zones.list(Hand, A).is_empty());
}

#[test]
fn copies_and_target_changes_use_the_same_history_and_include_new_damage() {
    for spell in ["Test Second Spark", "Test Switch Spark"] {
        let mut sc = scene();
        let cat = sc.card(B, Battlefield, "Test Cinder Cat");
        sc.card(A, Battlefield, "Test Cinder Cat");
        sc.cards(
            A,
            Hand,
            &[
                "Test First Spark",
                "Test First Spark",
                "Test Singe Again",
                spell,
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test First Spark")
            .target_object(cat)
            .pass_all()
            .cast("Test Singe Again")
            .target_object(cat);
        let original = s.st.stack[0].id;
        s.cast("Test First Spark")
            .target_player(B)
            .pass_all()
            .cast(spell)
            .target_object(original)
            .pass_all();
        let options = targets(&s);
        assert!(options.contains(&Target::Player(B)));
        assert!(
            options
                .iter()
                .all(|&t| t == Target::Object(cat) || t == Target::Player(B))
        );
        s.target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 38);
        if spell == "Test Second Spark" {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(cat).damage_marked,
            if spell == "Test Second Spark" { 2 } else { 1 }
        );
    }
}

#[test]
fn unrelated_history_filters_stay_blocked() {
    for bad in [
        "Any.dealtDamageThisTurn",
        "Any.wasDealtDamageThisTurn+YouCtrl",
        "Any.!wasDealtDamageThisTurn",
    ] {
        assert!(!forge_test_blockers(&AGAIN.replace("Any.wasDealtDamageThisTurn", bad)).is_empty());
    }
}

#[test]
fn recipients_reset_after_the_turn() {
    let mut sc = scene();
    let cat = sc.card(B, Battlefield, "Test Cinder Cat");
    sc.cards(
        A,
        Hand,
        &["Test First Spark", "Test First Spark", "Test Singe Again"],
    );
    sc.card(B, Hand, "Test Singe Again");
    let mut s = Script::new(sc.build());
    s.cast("Test First Spark")
        .target_player(C)
        .pass_all()
        .cast("Test First Spark")
        .target_object(cat)
        .pass_all();
    assert!(s.can_cast("Test Singe Again"));
    for _ in 0..120 {
        if s.st.turn.active == B
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            assert!(!s.can_cast("Test Singe Again"));
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("did not reach the next upkeep");
}
