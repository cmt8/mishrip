//! D-440. Invented games. See docs/rules-notes/d440-active-ordinals.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId,
    client::Seat,
    testing::Scenario,
    turn::Step,
    view::seat_view,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Horizon Dial\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Drawn | ValidPlayer$ Player.Active | Number$ 2 | TriggerZones$ Battlefield | Execute$ Light | TriggerDescription$ Text.\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ Player.Active | ActivatorThisTurnCast$ EQ2 | TriggerZones$ Battlefield | Execute$ Shade | TriggerDescription$ Text.\n\
 SVar:Light:DB$ GainLife | Defined$ TriggeredPlayer | LifeAmount$ 3\n\
 SVar:Shade:DB$ GainLife | Defined$ You | LifeAmount$ 7\nOracle:Text.";
const DRAW: &str = "Name:Test Horizon Map\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Horizon Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Horizon Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";

fn setup(watcher: &str, owner: PlayerId) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watcher, DRAW, SPELL, COPY], &[]),
        440,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B, C] {
        sc.library(player, "Forest", 12);
        sc.cards(
            player,
            Hand,
            &[
                "Test Horizon Map",
                "Test Horizon Gift",
                "Test Horizon Gift",
                "Test Horizon Echo",
            ],
        );
    }
    let source = sc.card(owner, Battlefield, "Test Horizon Dial");
    (sc, source)
}

fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id))
}

#[test]
fn the_actor_can_be_the_controller_or_an_opponent() {
    for owner in [A, C] {
        let (sc, source) = setup(WATCH, owner);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("draws their second card during their turn"),
            "{text}"
        );
        assert!(
            text.contains("casts their second spell during their turn"),
            "{text}"
        );
        s.cast("Test Horizon Map").target_player(A).pass_all();
        assert_eq!(hits(&s, source), 1);
        assert_eq!(s.st.stack[0].controller, owner);
        assert_eq!(s.st.stack[0].facts.player, Some(A));
        assert_eq!(
            seat_view(&s.st, Seat::Spectator).players[0].drawn_this_turn,
            3
        );
        s.pass_all();
        assert_eq!(s.st.player(A).life, 43);
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.cast("Test Horizon Gift").pay();
            assert_eq!(g.st.stack.len(), 2);
            assert_eq!(g.st.stack[1].controller, owner);
            assert_eq!(g.st.stack[1].facts.player, Some(A));
            assert_eq!(g.st.stack[1].subject, Some(g.st.stack[0].id));
            g.pass_all()
                .pass_all()
                .cast("Test Horizon Gift")
                .pay()
                .pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.player(owner).life, if owner == A { 52 } else { 47 });
        }
        assert_eq!(hits(&s, source), 2);
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn a_second_opponent_acting_on_the_active_players_turn_does_not_qualify() {
    let (sc, source) = setup(WATCH, C);
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Horizon Map")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 3);
    s.pass().cast("Test Horizon Gift").pay().pass_all();
    assert_eq!(s.st.player(B).life, 41);
    assert_eq!(hits(&s, source), 0);
}

#[test]
fn the_turn_based_draw_counts_and_histories_start_over() {
    let (mut sc, source) = setup(WATCH, A);
    sc.turn(A, Step::End);
    let mut s = Script::new(sc.build());
    s.cast("Test Horizon Gift").pay().pass_all();
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.player(B).drawn_this_turn, 1);
    s.cast("Test Horizon Map").target_player(B).pass_all();
    assert_eq!(hits(&s, source), 1);
    assert_eq!(s.st.stack[0].facts.player, Some(B));
    s.pass_all();
    assert_eq!(s.st.player(B).life, 43);
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn a_spell_copy_put_onto_the_stack_is_not_the_third_cast() {
    let (sc, source) = setup(&WATCH.replace("EQ2", "EQ3"), C);
    let mut s = Script::new(sc.build());
    s.cast("Test Horizon Gift").pay();
    let original = s.st.stack[0].id;
    s.cast("Test Horizon Echo")
        .target_object(original)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(hits(&s, source), 0);
    s.cast("Test Horizon Gift").pay();
    assert_eq!(hits(&s, source), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 47);
}

#[test]
fn unsupported_actor_restrictions_and_bad_ordinals_remain_blocked() {
    for bad in [
        WATCH.replace("Player.Active", "Player.Active+Opponent"),
        WATCH.replace("EQ2", "GE2"),
        WATCH.replace("Number$ 2", "Number$ 0"),
        WATCH.replace("Number$ 2", "Number$ 2 | FirstCardInDrawStep$ False"),
        WATCH.replace("SpellCast |", "SpellCastOrCopy |"),
        WATCH.replace("EQ2", "EQ2 | TargetsValid$ Player"),
        WATCH.replace("EQ2", "EQ2 | ValidCard$ Creature"),
        WATCH.replace("Number$ 2", "Number$ 2 | ValidCard$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

// D-1344. The combat phase of any turn.
const RALLY: &str = "Name:Test Horizon Dial\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Phase$ BeginCombat->EndCombat | Execute$ Earn | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Earn:DB$ PutCounter | Defined$ You | CounterType$ Experience | CounterNum$ 1\nOracle:Text.";
#[test]
fn only_controller_casts_during_combat_count_including_an_opponents_turn() {
    for (step, combat) in [
        (Step::PrecombatMain, false),
        (Step::BeginningOfCombat, true),
        (Step::EndOfCombat, true),
        (Step::PostcombatMain, false),
    ] {
        for active in [A, C] {
            let (mut sc, id) = setup(RALLY, A);
            sc.turn(active, step);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("cast a spell during combat") && text.contains("experience counter"),
                "{text}"
            );
            if active == C {
                s.pass();
            }
            s.cast("Test Horizon Gift").pay();
            assert_eq!(hits(&s, id), usize::from(combat));
            s.st = load_json(&save_json(&s.st)).unwrap();
            if combat {
                s.pass_all();
            }
            assert_eq!(
                s.st.player(A)
                    .counters_of(card_model::CounterKind::EXPERIENCE),
                u32::from(combat)
            );
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
#[test]
fn copying_an_opponents_combat_spell_counts_the_copying_spell_only() {
    let (mut sc, id) = setup(RALLY, B);
    sc.turn(A, Step::BeginningOfCombat);
    let mut s = Script::new(sc.build());
    s.cast("Test Horizon Gift").pay().pass();
    assert_eq!(hits(&s, id), 0);
    let original = s.st.stack[0].id;
    s.cast("Test Horizon Echo")
        .target_object(original)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(
        s.st.player(B)
            .counters_of(card_model::CounterKind::EXPERIENCE),
        1
    );
    assert_eq!(hits(&s, id), 1);
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn reject_other_phase_ranges_or_spell_filters() {
    for (a, b) in [
        ("BeginCombat->EndCombat", "BeginCombat->DeclareAttackers"),
        ("ValidCard$ Card", "ValidCard$ Creature"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        ("TriggerZones$ Battlefield", "TriggerZones$ Hand"),
    ] {
        assert!(!forge_test_blockers(&RALLY.replace(a, b)).is_empty(), "{b}");
    }
}
