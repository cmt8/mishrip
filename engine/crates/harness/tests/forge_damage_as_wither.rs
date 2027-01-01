//! D-1808. See docs/rules-notes/d1808-damage-as-wither.md.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAW: &str = "Name:Test Pale Winter\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ WitherDamage | Description$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Counter Ban\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Winter Dart\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Winter Justice\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature.wasDealtDamageThisTurn | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Winter Ash\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Winter Wall\nManaCost:1\nTypes:Creature Wall\nPT:3/9\nOracle:";
const CAT: &str =
    "Name:Test Thin Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/6\nK:Lifelink\nOracle:Text.";
const BIRD: &str = "Name:Test Last Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test White Mist\nManaCost:1\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Creature | Prevent$ True | Description$ Text.\nOracle:Text.";

fn scene(law: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[law, BAN, HIT, KILL, DUST, WALL, CAT, BIRD, FOG], &[]),
        1808,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn use_the_rule_at_damage_time_for_spells_and_departed_sources() {
    let mut sc = scene(LAW);
    let law = sc.card(B, Battlefield, "Test Pale Winter");
    let wall = sc.card(B, Battlefield, "Test Winter Wall");
    sc.card(A, Battlefield, "Test Last Bird");
    sc.cards(A, Hand, &["Test Winter Dart", "Test Winter Justice"]);
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(law))
            .join(" ")
            .contains("as though its source had wither")
    );
    assert!(!s.can_cast("Test Winter Justice"));
    s.activate("Test Last Bird").target_object(wall);
    assert!(s.find(A, Graveyard, "Test Last Bird").is_some());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.can_cast("Test Winter Justice"));
        g.cast("Test Winter Dart").target_object(wall).pass_all();
        assert_eq!(g.st.object(wall).counters_of(C::MinusOne), 3);
        assert_eq!(g.st.object(wall).damage_marked, 0);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn a_source_leaving_before_the_hit_restores_ordinary_damage() {
    let mut sc = scene(LAW);
    let law = sc.card(A, Battlefield, "Test Pale Winter");
    let wall = sc.card(B, Battlefield, "Test Winter Wall");
    sc.card(A, Hand, "Test Winter Dart");
    sc.card(B, Hand, "Test Winter Ash");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Dart").target_object(wall).pass();
    s.cast("Test Winter Ash")
        .target_object(law)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 2);
    assert_eq!(s.st.object(wall).counters_of(C::MinusOne), 0);
}

#[test]
fn combat_hits_simultaneously_without_granting_a_keyword() {
    let mut sc = scene(LAW);
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(A, Battlefield, &["Test Pale Winter", "Test Pale Winter"]);
    let cat = sc.card(A, Battlefield, "Test Thin Cat");
    let wall = sc.card(B, Battlefield, "Test Winter Wall");
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, cat).has(Keyword::Wither));
    for _ in 0..45 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::EndOfCombat => break,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.player(A).life, 22);
    for (id, n) in [(cat, 3), (wall, 2)] {
        assert!(!chars(&s.st, id).has(Keyword::Wither));
        assert_eq!(s.st.object(id).damage_marked, 0);
        assert_eq!(s.st.object(id).counters_of(C::MinusOne), n);
    }
}

#[test]
fn prevention_and_counter_prohibitions_apply_at_different_stages() {
    for (other, dealt) in [("Test White Mist", false), ("Test Counter Ban", true)] {
        let mut sc = scene(LAW);
        sc.cards(A, Battlefield, &["Test Pale Winter", other]);
        let wall = sc.card(B, Battlefield, "Test Winter Wall");
        sc.cards(
            A,
            Hand,
            &[
                "Test Winter Dart",
                "Test Winter Dart",
                "Test Winter Justice",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Winter Dart").target_object(wall).pass_all();
        assert_eq!(s.st.object(wall).damage_marked, 0);
        assert_eq!(s.st.object(wall).counters_of(C::MinusOne), 0);
        assert_eq!(s.can_cast("Test Winter Justice"), dealt);
        s.cast("Test Winter Dart").target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 18);
    }
}

#[test]
fn reject_partial_or_nonbattlefield_variants() {
    for bad in [
        LAW.replace(
            "WitherDamage",
            "WitherDamage | ValidSource$ Creature.YouCtrl",
        ),
        LAW.replace("WitherDamage", "WitherDamage | IsCombat$ True"),
        LAW.replace("WitherDamage", "WitherDamage | ActiveZones$ Graveyard"),
        LAW.replace("Types:Enchantment", "Types:Instant"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
