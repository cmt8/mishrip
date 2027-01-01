//! D-459. See docs/rules-notes/d459-unblocked-attacks.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::controller_of,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Window Bell\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ AttackerUnblockedOnce | ValidAttackingPlayer$ Player.Opponent | ValidDefenders$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
 SVar:See:DB$ Draw | Defined$ TriggeredAttackingPlayer | NumCards$ 2 | SubAbility$ Give\n\
 SVar:Give:DB$ GainControl | NewController$ TriggeredAttackingPlayer | Untap$ True\n\
 Oracle:Whenever one or more creatures an opponent controls attack you and aren't blocked, that player draws two cards and gains control of this artifact. Untap it.";
const FOX: &str = "Name:Test Window Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nOracle:";
const RETURN: &str = "Name:Test Window Fog\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PW: &str = "Name:Test Window Keeper\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RUSH: &str = "Name:Test Window Leap\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_1_1_window | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "w_1_1_window",
    "Name:Test Window Token\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nOracle:",
);

fn scene(n: usize, blocked: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, FOX, RETURN, PW, RUSH], &[TOKEN]),
        459,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    for _ in 0..n {
        sc.card(A, Battlefield, "Test Window Fox");
    }
    sc.cards(A, Hand, &["Test Window Fog", "Test Window Leap"]);
    if blocked {
        sc.card(B, Battlefield, "Test Window Fox");
    }
    let pw = sc.card(B, Battlefield, "Test Window Keeper");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let bell = sc.card(B, Battlefield, "Test Window Bell");
    sc.tapped(bell);
    (Script::new(sc.build()), bell, pw)
}
fn attack(s: &mut Script, who: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==who),
    );
}

#[test]
fn two_unblocked_attackers_generate_one_trigger_and_a_persistent_control_change() {
    let (mut s, bell, _) = scene(2, false);
    let text = rules_text(s.st.card_def(bell)).join(" ");
    assert!(text.contains("attack you and aren't blocked"), "{text}");
    assert!(text.contains("that player gains control"), "{text}");
    s.pass_all();
    attack(&mut s, B);
    attack(&mut s, B);
    assert!(s.st.stack.is_empty());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.player, Some(A));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        assert_eq!(controller_of(&g.st, bell), A);
        assert_eq!(g.st.object(bell).owner, B);
        assert!(!g.st.object(bell).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_blocked_attack_on_you_and_unblocked_attacks_elsewhere_do_not_count() {
    let (mut s, bell, pw) = scene(3, true);
    s.pass_all();
    attack(&mut s, B);
    attack(&mut s, C);
    s.pick(
        "walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==pw),
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    assert!(s.st.stack.is_empty());
    assert_eq!(controller_of(&s.st, bell), B);
}

#[test]
fn a_creature_that_enters_attacking_counts_and_the_draw_survives_source_removal() {
    let (mut s, bell, _) = scene(1, false);
    s.cast("Test Window Leap").pay().pass_all();
    attack(&mut s, B);
    s.pass_all();
    attack(&mut s, C);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Window Fog")
        .target_object(bell)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert!(s.find(B, Hand, "Test Window Bell").is_some());
}

#[test]
fn no_implicit_attacking_player_or_defender() {
    for bad in [
        WATCH.replace("Player.Opponent", "You"),
        WATCH.replace("ValidDefenders$ You", "ValidDefenders$ Opponent"),
        WATCH.replace(
            "NewController$ TriggeredAttackingPlayer",
            "NewController$ TriggeredDefendingPlayer",
        ),
        WATCH.replace("Untap$ True", "Untap$ True | LoseControl$ EOT"),
        WATCH.replace("Untap$ True", "Untap$ True | ValidTgts$ Creature"),
        WATCH.replace(
            "Defined$ TriggeredAttackingPlayer",
            "Defined$ TriggeredDefendingPlayer",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
