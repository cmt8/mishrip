//! D-441. Invented games. See docs/rules-notes/d441-extra-turn-skips.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    client::Seat,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Silent Chime\nManaCost:0\nTypes:Artifact\n\
 R:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.\n\
 T:Mode$ AttackersDeclared | ValidAttackers$ Creature.attackingYou | ValidAttackersAmount$ GE2 | AttackingPlayer$ Opponent | AttackedTarget$ You | Execute$ Ring | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | ActivatorThisTurnCast$ EQ2 | TriggerZones$ Battlefield | Execute$ Ring | Secondary$ True | TriggerDescription$ Text.\n\
 T:Mode$ Drawn | ValidPlayer$ Opponent | Number$ 2 | TriggerZones$ Battlefield | Secondary$ True | Execute$ Ring | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const PAIR: &str = "Name:Test Borrowed Days\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SINGLE: &str = "Name:Test Borrowed Day\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Hollow Day\nManaCost:0\nTypes:Instant\n\
 A:SP$ AddTurn | NumTurns$ 1 | ExtraTurnDelayedTrigger$ End | ExtraTurnDelayedTriggerExecute$ Loss | SpellDescription$ Text.\n\
 SVar:End:ThisTurn$ True | Mode$ Phase | Phase$ End of Turn | TriggerDescription$ Text.\n\
 SVar:Loss:DB$ LosesGame | Defined$ You\nOracle:Text.";
const REMOVE: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Quiet Map\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Silent Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const PW: &str = "Name:Test Chime Keeper\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RUSH: &str = "Name:Test Quiet Reinforcement\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_1_1_quiet | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "w_1_1_quiet",
    "Name:Test Quiet Token\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nOracle:",
);

fn setup(watch: &str, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[watch, PAIR, SINGLE, LIMIT, REMOVE, DRAW, FOX, PW, RUSH],
            &[TOKEN],
        ),
        441,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
    }
    sc
}

#[test]
fn the_grant_stays_public_until_that_turn_would_begin() {
    let mut sc = setup(WATCH, Step::End);
    let src = sc.card(A, Battlefield, "Test Silent Chime");
    sc.cards(A, Hand, &["Test Borrowed Days", "Test Borrowed Day"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("If an opponent would begin an extra turn"),
        "{text}"
    );
    s.cast("Test Borrowed Day").target_player(A).pass_all();
    s.cast("Test Borrowed Days").target_player(C).pass_all();
    let public = seat_view(&s.st, Seat::Spectator);
    assert_eq!(public.extra_turns[0].player, C);
    assert_eq!(public.extra_turns[0].count, 2);
    assert_eq!(public.extra_turns[1].player, A);
    let n = s.st.turn.turn_number;
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==src)),
        2
    );
    assert_eq!(s.count(|e| matches!(e, Event::TurnBegan { .. })), 1);
    assert_eq!(s.st.turn.active, A);
    assert_eq!(s.st.turn.turn_number, n + 1);
    assert_eq!(s.st.turn.resume_after, Some(A));
    assert!(s.st.turn.extra_turns.is_empty());
    for _ in 0..80 {
        if s.st.turn.turn_number > n + 1 {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.turn.turn_number, n + 2);
    assert!(s.st.turn.resume_after.is_none());
}

#[test]
fn the_replacement_uses_current_abilities_after_the_grant() {
    for removed in [false, true] {
        let mut sc = setup(WATCH, Step::PrecombatMain);
        sc.card(A, Hand, "Test Borrowed Day");
        if removed {
            sc.card(A, Battlefield, "Test Silent Chime");
            sc.card(A, Hand, "Test Hush");
        } else {
            sc.card(A, Hand, "Test Silent Chime");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Borrowed Day").target_player(C).pass_all();
        if removed {
            s.cast("Test Hush").target("Test Silent Chime").pass_all();
        } else {
            s.cast("Test Silent Chime").pay().pass_all();
        }
        let n = s.st.turn.turn_number;
        for _ in 0..80 {
            if s.st.turn.turn_number > n {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.active, if removed { C } else { B });
    }
}

#[test]
fn skipped_extra_turn_does_not_install_its_delayed_loss() {
    let mut sc = setup(
        &WATCH.replace("ValidPlayer$ Opponent | ExtraTurn", "ExtraTurn"),
        Step::End,
    );
    sc.card(A, Battlefield, "Test Silent Chime");
    sc.card(A, Hand, "Test Hollow Day");
    let mut s = Script::new(sc.build());
    s.cast("Test Hollow Day").pay().pass_all();
    assert!(seat_view(&s.st, Seat::Spectator).extra_turns[0].lose_at_end);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.turn.extra_turns.is_empty());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn the_player_who_would_take_the_extra_turn_chooses_between_skips() {
    let mut sc = setup(WATCH, Step::End);
    let chosen = sc.card(A, Battlefield, "Test Silent Chime");
    sc.card(B, Battlefield, "Test Silent Chime");
    sc.card(A, Hand, "Test Borrowed Day");
    let mut s = Script::new(sc.build());
    s.cast("Test Borrowed Day")
        .target_player(C)
        .pass_all()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, C));
    assert_eq!(s.options().len(), 2);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut restored] {
        g.pick(
            "skip",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==chosen),
        );
        assert_eq!(g.st.turn.active, B);
        assert!(g.st.turn.extra_turns.is_empty());
        assert_eq!(
            g.count(|e| matches!(e,Event::Replaced{source} if *source==chosen)),
            1
        );
    }
    assert_eq!(&s.events[mark..], restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn count_only_declared_attackers_directed_at_you() {
    for direct in 1..=3 {
        let mut sc = setup(WATCH, Step::BeginningOfCombat);
        let src = sc.card(B, Battlefield, "Test Silent Chime");
        let pw = sc.card(B, Battlefield, "Test Chime Keeper");
        sc.counters(pw, card_model::CounterKind::LOYALTY, 4);
        sc.cards(A, Battlefield, &["Test Silent Fox"; 4]);
        sc.card(A, Hand, "Test Quiet Reinforcement");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("an opponent attacks you with two or more creatures"),
            "{text}"
        );
        assert!(
            text.contains("casts their second spell each turn"),
            "{text}"
        );
        assert!(text.contains("draws their second card each turn"), "{text}");
        s.cast("Test Quiet Reinforcement")
            .pass_all()
            .pick("join", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            });
        s.pass_all();
        for _ in 0..direct {
            s.pick("direct", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            });
        }
        for _ in direct..3 {
            s.pick("other", |_, o| {
                matches!(o, OptionDesc::Attack { defender: C, .. })
            });
        }
        s.pick(
            "walker",
            |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==pw),
        );
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 5);
        assert_eq!(s.st.stack.len(), usize::from(direct >= 2));
        if direct >= 2 {
            assert_eq!(s.st.stack[0].facts.amount, direct);
            s.pass_all();
            assert_eq!(s.st.player(B).life, 43);
        }
    }
}

#[test]
fn a_shared_ability_still_sees_off_turn_casts_and_draws() {
    let mut sc = setup(WATCH, Step::PrecombatMain);
    let src = sc.card(C, Battlefield, "Test Silent Chime");
    sc.cards(B, Hand, &["Test Quiet Map", "Test Quiet Map"]);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Quiet Map").pay().pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 43);
    s.pass().cast("Test Quiet Map").pay().pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 46);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..}if *source==src)),
        2
    );
}

#[test]
fn different_turn_replacements_and_attack_filters_remain_blocked() {
    for bad in [
        WATCH.replace("ExtraTurn$ True", "ExtraTurn$ False"),
        WATCH.replace("Skip$ True", "Skip$ True | Optional$ True"),
        WATCH.replace("ActiveZones$ Battlefield", "ActiveZones$ Exile"),
        WATCH.replace(
            "ValidPlayer$ Opponent | ExtraTurn",
            "ValidPlayer$ Player.Active | ExtraTurn",
        ),
        WATCH.replace("GE2", "EQ2"),
        WATCH.replace("GE2", "GE0"),
        WATCH.replace("Creature.attackingYou", "Creature.attackingYouOrYourPW"),
        WATCH.replace("AttackedTarget$ You", "AttackedTarget$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
