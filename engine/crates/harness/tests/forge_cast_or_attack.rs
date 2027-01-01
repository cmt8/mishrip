//! D-1842. CR 508.1c, 508.1k, 601.2i and 601.3.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RULE: &str = "Name:Test Gate Keeper\nManaCost:0\nTypes:Creature Giant\nPT:3/4\nK:Flash\n\
 S:Mode$ CantAttack | ValidCard$ Creature.ControlledBy Opponent.castSpellThisTurn | Description$ Text.\n\
 S:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent.attackedWithCreaturesThisTurn | Description$ Text.\nOracle:Flash";
const RUNNER: &str =
    "Name:Test Courier\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nK:Haste\nOracle:Haste";
const MIST: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Eviction\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test March Guide\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KEEPER: &str = "Test Gate Keeper";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RULE, RUNNER, MIST, LIFT, WALKER], &[]),
        1842,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.card(p, Hand, "Test Mist");
    }
    let runner = sc.card(A, Battlefield, "Test Courier");
    (sc, runner)
}
fn until(s: &mut Script, active: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == active && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missing step")
}
#[test]
fn a_prior_spell_counts_even_if_the_restriction_arrived_later() {
    for owner in [A, B] {
        let (mut sc, attacker) = scene();
        sc.card(owner, Hand, KEEPER);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist").pass_all();
        if owner == B {
            s.pass();
        }
        s.cast(KEEPER).pass_all();
        let id = s.find(owner, Battlefield, KEEPER).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("cast a spell this turn")
                && text.contains("attacked with a creature this turn"),
            "{text}"
        );
        until(&mut s, A, Step::DeclareAttackers);
        for defender in [B, C] {
            assert_eq!(
                s.options()
                    .contains(&OptionDesc::Attack { attacker, defender }),
                owner == A
            );
        }
    }
}
#[test]
fn a_declared_attack_against_a_walker_restricts_only_its_attacking_player() {
    let (mut sc, attacker) = scene();
    let planeswalker = sc.card(C, Battlefield, "Test March Guide");
    sc.counters(planeswalker, CounterKind::LOYALTY, 4);
    sc.card(B, Hand, KEEPER);
    sc.card(A, Hand, "Forest");
    sc.card(C, Hand, "Test Eviction");
    let mut s = Script::new(sc.build());
    until(&mut s, A, Step::DeclareAttackers);
    s.pick("attack", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert!(s.can_cast("Test Mist"));
    s.pass().cast(KEEPER).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(!g.can_cast("Test Mist"));
        g.pass();
        assert!(g.can_cast("Test Mist"));
        g.pass();
        assert!(g.can_cast("Test Mist"));
        g.cast("Test Eviction").target_object(attacker).pass_all();
        assert!(!g.can_cast("Test Mist"));
        until(g, A, Step::PostcombatMain);
        assert!(!g.can_cast("Test Mist") && !g.can_cast("Test Courier"));
        g.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        until(g, B, Step::Upkeep);
        g.pass().pass();
        assert_eq!(g.who(), A);
        assert!(g.can_cast("Test Mist"));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn removing_the_restriction_allows_casting_again() {
    let (mut sc, attacker) = scene();
    let rule = sc.card(B, Battlefield, KEEPER);
    sc.card(B, Hand, "Test Eviction");
    let mut s = Script::new(sc.build());
    until(&mut s, A, Step::DeclareAttackers);
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert!(!s.can_cast("Test Mist"));
    s.pass()
        .cast("Test Eviction")
        .target_object(rule)
        .pass_all();
    assert!(s.can_cast("Test Mist"));
}
#[test]
fn reject_different_players_windows_and_filtered_spells() {
    for bad in [
        RULE.replace("Opponent.castSpell", "You.castSpell"),
        RULE.replace("castSpellThisTurn", "castSpellLastTurn"),
        RULE.replace("Card | Caster$", "Creature | Caster$"),
        RULE.replace("Opponent.attacked", "You.attacked"),
        RULE.replace(
            "attackedWithCreaturesThisTurn",
            "attackedWithCreaturesLastTurn",
        ),
        RULE.replace("castSpellThisTurn", "castSpellThisTurn | Target$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
