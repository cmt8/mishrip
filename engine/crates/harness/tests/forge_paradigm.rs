//! D-754. See docs/rules-notes/d754-paradigm.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    replacement::{MoveCause, Proposed},
    testing::{Scenario, perform_batch},
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tower Lecture";
const LESSON: &str = "Name:Test Tower Lecture\nManaCost:1\nTypes:Sorcery Lesson\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nK:Paradigm\nOracle:You gain 2 life.\\nParadigm";
const STOP: &str = "Name:Test Tower Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";
const COPY: &str = "Name:Test Tower Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, STOP, COPY], &[]),
        754,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc
}
fn next_main(s: &mut Script, player: PlayerId) {
    let old = s.st.turn.turn_number;
    for _ in 0..120 {
        if s.st.turn.turn_number != old
            && s.st.turn.active == player
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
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
    panic!("never reached next main");
}
fn resolve_delay(s: &mut Script) -> ObjectId {
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("{:?}", s.options());
    };
    assert_eq!(s.st.object(*card).zone, Exile);
    assert!(s.st.object(*card).spell_copy);
    *card
}
#[test]
fn after_the_original_leaves_exile_create_a_fresh_copy_each_main_even_after_declining() {
    let mut sc = setup(LESSON);
    let printed = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(printed)).join(" ");
    assert!(
        text.contains("Paradigm") && text.contains("precombat main"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    let original = s.find(A, Exile, NAME).unwrap();
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.delayed[0].every_time);
    assert_eq!(player_view(&s.st, B).delayed.len(), 1);
    perform_batch(
        &mut s.st,
        vec![Proposed::moving(original, Graveyard, MoveCause::Rule)],
    );
    assert!(s.find(A, Graveyard, NAME).is_some());
    next_main(&mut s, B);
    assert!(s.st.stack.is_empty());
    next_main(&mut s, A);
    let copy = resolve_delay(&mut s);
    s.respond(Response::Pick(vec![]));
    assert!(!s.st.still_there(copy));
    assert_eq!(s.st.delayed.len(), 1);
    next_main(&mut s, A);
    let start = s.st.clone();
    let mark = s.events.len();
    let next = resolve_delay(&mut s);
    assert_ne!(copy, next);
    let public = EventView::new(&start, Seat::Spectator).redact(&s.events[mark..]);
    assert!(
        public
            .iter()
            .any(|e| matches!(e,Event::CopiedInExile{copy,..} if *copy==next))
    );
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Exile);
        assert!(g.st.object(spell).spell_copy);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 44);
        assert_eq!(g.st.delayed.len(), 1);
        next_main(g, A);
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
}
#[test]
fn a_copy_counts_as_a_resolution_for_its_controller_only() {
    for p in [A, B] {
        let mut sc = setup(LESSON);
        sc.cards(A, Hand, &[NAME, NAME]);
        sc.card(p, Hand, "Test Tower Mirror");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay();
        let spell = s.st.stack[0].id;
        if p == B {
            s.pass();
        }
        s.cast("Test Tower Mirror")
            .target_object(spell)
            .pay()
            .pass_all();
        let copy = s.st.stack.last().unwrap().id;
        s.pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        assert_eq!(s.st.delayed[0].controller, p);
        assert_eq!(s.st.delayed[0].source, copy);
        assert!(s.find(p, Exile, NAME).is_none());
        s.pass_all();
        s.cast(NAME).pay().pass_all();
        assert_eq!(s.st.delayed.len(), if p == A { 1 } else { 2 });
        assert_eq!(s.st.zones.exile.len(), 2);
    }
}
#[test]
fn countered_spells_do_not_count_and_new_casts_choose_their_own_targets() {
    let text = LESSON
        .replace("LifeAmount$ 2", "LifeAmount$ 2 | ValidTgts$ Player")
        .replace("You gain", "Target player gains");
    let mut sc = setup(&text);
    sc.cards(A, Hand, &[NAME, NAME, "Test Tower Hush"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_player(B).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Tower Hush")
        .target_object(spell)
        .pay()
        .pass_all();
    assert!(s.st.delayed.is_empty());
    s.cast(NAME).target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 42);
    next_main(&mut s, A);
    resolve_delay(&mut s);
    s.respond(Response::Pick(vec![0]))
        .target_player(A)
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.delayed.len(), 1);
}
#[test]
fn reject_permanents_and_duplicate_keywords() {
    for text in [
        LESSON.replace("K:Paradigm", "K:Paradigm:1"),
        LESSON.replace("K:Paradigm", "K:Paradigm\nK:Paradigm"),
        "Name:Test Silent Globe\nManaCost:2\nTypes:Artifact\nK:Paradigm\nOracle:Paradigm".into(),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
