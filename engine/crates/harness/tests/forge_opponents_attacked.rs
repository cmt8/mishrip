//! D-1671. CR 508.1b, 608.2i, 800.4i. Count attacked players across combats.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Drum Circle";
const SOURCE:&str="Name:Test Drum Circle\nManaCost:2\nTypes:Enchantment
T:Mode$ Phase | Phase$ EndCombat | ValidPlayer$ You | CheckSVar$ Went | TriggerZones$ Battlefield | Execute$ Raise | TriggerDescription$ Text.
SVar:Raise:DB$ Token | TokenAmount$ X | TokenScript$ test_beat | TokenOwner$ You
SVar:Went:Count$AttackersDeclared
SVar:X:PlayerCountPropertyYou$OpponentsAttackedThisTurn
Oracle:At end of combat on your turn, if you attacked this turn, create X tokens.";
const TOKEN: &str = "Name:Test Beat\nManaCost:no cost\nTypes:Artifact\nOracle:";
const BEAR: &str =
    "Name:Test Brave Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nK:Vigilance\nOracle:Vigilance";
const WALKER: &str = "Name:Test Bold Guide\nManaCost:3 G\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SECOND: &str = "Name:Test Charge Again\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | ConditionPlayerTurn$ True | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Stay Back\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(n: usize) -> (Scenario, Vec<ObjectId>, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[SOURCE, BEAR, WALKER, SECOND, KILL, REDUCTION],
            &[("test_beat", TOKEN)],
        ),
        1671,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Charge Again", "Test Stay Back"]);
    let pw = sc.card(C, Battlefield, "Test Bold Guide");
    sc.counters(pw, CounterKind::LOYALTY, 5);
    let attacks = (0..n)
        .map(|_| sc.card(A, Battlefield, "Test Brave Bear"))
        .collect();
    (sc, attacks, pw)
}
fn until(s: &mut Script, step: Step) {
    for _ in 0..70 {
        if s.kind() == ChoiceKind::Priority && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("expected {step:?}");
}
fn begin(s: &mut Script) {
    until(s, Step::BeginningOfCombat);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
fn tokens(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|id| s.st.object(**id).is_token)
        .count()
}
#[test]
fn direct_declarations_count_once_even_after_the_attacker_and_opponent_leave() {
    let (mut sc, a, pw) = setup(3);
    sc.life(B, 1);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("opponents you attacked this turn"), "{text}");
    begin(&mut s);
    attack(&mut s, a[0], B);
    attack(&mut s, a[1], B);
    s.pick("walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: a[2],
            planeswalker: pw,
        }
    });
    s.cast("Test Stay Back")
        .target_object(a[0])
        .pay()
        .pass_all();
    until(&mut s, Step::EndOfCombat);
    assert!(!s.st.in_game(B));
    assert_eq!(s.st.stack.len(), 1);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    restored.pass_all();
    assert_eq!(tokens(&restored), 1);
}
#[test]
fn compare_the_turn_and_combat_across_repeated_and_new_destinations() {
    for (second, count) in [(Some(B), 2), (Some(C), 3), (None, 2)] {
        let (sc, a, _) = setup(1);
        let mut s = Script::new(sc.build());
        s.cast("Test Charge Again").pay().pass_all();
        begin(&mut s);
        attack(&mut s, a[0], B);
        until(&mut s, Step::EndOfCombat);
        s.pass_all();
        assert_eq!(tokens(&s), 1);
        begin(&mut s);
        if let Some(p) = second {
            attack(&mut s, a[0], p);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        until(&mut s, Step::EndOfCombat);
        s.pass_all();
        assert_eq!(tokens(&s), count);
    }
}
#[test]
fn attacking_only_a_planeswalker_triggers_but_counts_zero_players() {
    for walker in [false, true] {
        let (sc, a, pw) = setup(1);
        let mut s = Script::new(sc.build());
        begin(&mut s);
        if walker {
            s.pick("walker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker: a[0],
                    planeswalker: pw,
                }
            });
        } else {
            s.respond(Response::Pick(vec![]));
        }
        until(&mut s, Step::EndOfCombat);
        assert_eq!(s.st.stack.len(), usize::from(walker));
        if walker {
            s.pass_all();
        }
        assert_eq!(tokens(&s), 0);
    }
}
#[test]
fn other_players_and_time_periods_do_not_use_this_history() {
    for text in [
        "PlayerCountPropertyYou$OpponentsAttacked",
        "PlayerCountPropertyOpponent$OpponentsAttackedThisTurn",
        "PlayerCountPropertyYou$OpponentsAttackedThisCombat",
    ] {
        assert!(
            !forge_test_blockers(
                &SOURCE.replace("PlayerCountPropertyYou$OpponentsAttackedThisTurn", text)
            )
            .is_empty(),
            "{text}"
        );
    }
}
const REDUCTION:&str="Name:Test Cleared Trail\nManaCost:2\nTypes:Instant
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
SVar:X:PlayerCountPropertyYou$OpponentsAttackedThisTurn
Oracle:This spell costs {1} less to cast for each opponent you attacked this turn.\\nYou gain 2 life.";

#[test]
fn two_direct_defenders_reduce_only_the_attackers_own_spell_until_the_turn_ends() {
    let (mut sc, a, _) = setup(2);
    let spell = "Test Cleared Trail";
    sc.cards(A, Hand, &[spell, spell]);
    sc.card(B, Hand, spell);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(spell));
    begin(&mut s);
    attack(&mut s, a[0], B);
    attack(&mut s, a[1], C);
    assert!(s.can_cast(spell));
    s.cast(spell).pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.pass();
    assert_eq!(s.who(), B);
    assert!(!s.can_cast(spell));
    until(&mut s, Step::PrecombatMain);
    assert_eq!(s.st.turn.active, B);
    while s.who() != A {
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!s.can_cast(spell));
}

// D-1463. CR 508.4, 508.6. Count live destinations separately from declarations.
const LIVE: &str = r#"Name:Test Marching Drum
ManaCost:2
Types:Enchantment
T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Raise | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Raise:DB$ Token | TokenAmount$ X | TokenScript$ test_beat | TokenOwner$ You
SVar:X:PlayerCountPropertyYou$OpponentsAttackedThisCombat
Oracle:Whenever you attack, create a token for each player being attacked."#;
const RUSH: &str = "Name:Test Quick March\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ g_1_1_test_march | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const MARCHER: &str =
    "Name:Test Marcher\nManaCost:no cost\nColors:green\nTypes:Creature Bear\nPT:1/1\nOracle:";
const SPELL_NOW: &str = "Test Cleared Trail";

fn live_scene(n: usize, src: &str) -> (Script, Vec<ObjectId>, ObjectId) {
    let discount = REDUCTION
        .replace("OpponentsAttackedThisTurn", "OpponentsAttackedThisCombat")
        .replace(
            "opponent you attacked this turn",
            "opponent you're attacking",
        );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[src, BEAR, WALKER, KILL, &discount, RUSH],
            &[("test_beat", TOKEN), ("g_1_1_test_march", MARCHER)],
        ),
        1463,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Marching Drum");
    sc.cards(A, Hand, &["Test Quick March", "Test Stay Back", SPELL_NOW]);
    sc.cards(B, Hand, &[SPELL_NOW, "Test Stay Back"]);
    let pw = sc.card(C, Battlefield, "Test Bold Guide");
    sc.counters(pw, CounterKind::LOYALTY, 5);
    let attackers = (0..n)
        .map(|_| sc.card(A, Battlefield, "Test Brave Bear"))
        .collect();
    let mut s = Script::new(sc.build());
    begin(&mut s);
    (s, attackers, pw)
}

#[test]
fn removal_changes_live_discounts_and_the_pending_trigger() {
    for (phrase, expected) in [
        ("player being attacked", 1),
        ("opponent you attacked this combat", 2),
    ] {
        let src = LIVE.replace("player being attacked", phrase);
        let (mut s, a, _) = live_scene(3, &src);
        attack(&mut s, a[0], B);
        attack(&mut s, a[1], B);
        attack(&mut s, a[2], C);
        assert!(s.can_cast(SPELL_NOW));
        s.pass();
        assert_eq!(s.who(), B);
        assert!(!s.can_cast(SPELL_NOW));
        s.cast("Test Stay Back").target_object(a[2]).pass_all();
        assert!(!s.can_cast(SPELL_NOW));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(tokens(g), expected);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_creature_entering_attacking_changes_the_live_count_but_a_walker_does_not() {
    for rush in [false, true] {
        let (mut s, a, pw) = live_scene(2, LIVE);
        attack(&mut s, a[0], B);
        s.pick("walker", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker: a[1],
                planeswalker: pw,
            }
        });
        assert!(!s.can_cast(SPELL_NOW));
        if rush {
            s.cast("Test Quick March").pass_all();
            s.pick("new player", |_, o| {
                matches!(o, OptionDesc::Attack { defender: C, .. })
            });
            assert!(s.can_cast(SPELL_NOW));
        }
        s.pass_all();
        assert_eq!(tokens(&s), if rush { 3 } else { 1 });
    }
}

#[test]
fn require_a_clear_choice_between_live_and_historical_counts() {
    for text in [
        "affected player",
        "player being attacked or opponent you attacked this combat",
    ] {
        let bad = LIVE.replace("player being attacked", text);
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
