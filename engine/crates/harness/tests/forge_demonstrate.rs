//! D-1243. See docs/rules-notes/d1243-demonstrate.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Zigzag Lesson";
const LESSON: &str = r#"Name:Test Zigzag Lesson
ManaCost:0
Types:Sorcery
K:Demonstrate
A:SP$ Shuffle | SubAbility$ Reveal | SpellDescription$ Text.
SVar:Reveal:DB$ DigUntil | Defined$ You | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True | RememberFound$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | Defined$ Remembered | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | SubAbility$ Stop
SVar:Stop:DB$ Cleanup | ClearRemembered$ True
Oracle:Demonstrate (Reminder.)\nShuffle your library, then reveal cards. You may cast the found card."#;
const BEAM: &str = "Name:Test Cobalt Beam\nManaCost:0\nTypes:Instant\nK:Demonstrate\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Demonstrate\\nText.";
const STOP: &str = "Name:Test Cloud Freeze\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target spell.";
const GIFT: &str = "Name:Test Lotus Gift\nManaCost:6 B B\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const PRISM: &str = r#"Name:Test Mica Prism
ManaCost:3
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ Amount | VarValue$ PlusOne
SVar:PlusOne:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy."#;

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LESSON, BEAM, STOP, GIFT, PRISM], &[]),
        1243,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc
}
fn offer(s: &mut Script, yes: bool) {
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::MayCopySpell { .. }));
    let answer = if yes {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("copy?", |_, o| *o == answer);
}
fn opponent(s: &mut Script) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChoosePlayer));
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Player { player: A }));
    s.pick("choose opponent", |_, o| {
        *o == OptionDesc::Player { player: C }
    });
}

#[test]
fn opponent_copies_the_original_even_if_it_was_countered() {
    for counter in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Cobalt Beam");
        sc.card(B, Hand, "Test Cloud Freeze");
        let mut s = Script::new(sc.build());
        s.cast("Test Cobalt Beam").target_player(B);
        let original = s.st.stack[0].id;
        if counter {
            s.pass()
                .cast("Test Cloud Freeze")
                .target_object(original)
                .pass_all();
        }
        s.pass_all();
        offer(&mut s, true);
        assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
        assert_eq!(s.who(), A);
        s.target_player(C);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            opponent(g);
            assert!(matches!(g.kind(), ChoiceKind::NewTarget { .. }));
            assert_eq!(g.who(), C);
            // Keep the original target, even though A picked a new one.
            g.respond(Response::Pick(vec![0]));
            assert_eq!(g.st.stack.len(), if counter { 2 } else { 3 });
            assert_eq!(g.st.stack.last().unwrap().controller, C);
            g.pass_all();
            assert_eq!(g.st.player(B).life, 39);
            assert_eq!(g.st.player(C).life, 40);
            g.pass_all();
            assert_eq!(g.st.player(C).life, 39);
            if !counter {
                g.pass_all();
                assert_eq!(g.st.player(B).life, 38);
            }
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(
            s.count(|e| matches!(e,Event::CopiedOnStack{original:id,..} if *id==original)),
            2
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::SpellCast { .. })),
            if counter { 2 } else { 1 }
        );
    }
}

#[test]
fn declining_the_first_copy_skips_choosing_an_opponent() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Cobalt Beam");
    let mut s = Script::new(sc.build());
    s.cast("Test Cobalt Beam").target_player(B).pass_all();
    offer(&mut s, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
}

#[test]
fn copy_replacements_apply_separately_to_the_two_copy_events() {
    for owner in [A, C] {
        let mut sc = scene();
        sc.card(owner, Battlefield, "Test Mica Prism");
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        offer(&mut s, true);
        opponent(&mut s);
        for p in [A, C] {
            assert_eq!(
                s.count(|e| matches!(e,Event::CopiedOnStack{controller,..} if *controller==p)),
                if p == owner { 2 } else { 1 }
            );
        }
        for _ in 0..4 {
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 4);
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==7)),
            4
        );
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn independent_reveals_and_cast_choices_for_the_three_resolving_spells() {
    let mut sc = scene();
    sc.library(A, "Test Lotus Gift", 2);
    sc.library(C, "Test Lotus Gift", 1);
    let card = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Demonstrate")
            && text.contains("choose an opponent")
            && text.contains("random order")
            && text.contains("cast the exiled card without paying"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    offer(&mut s, true);
    opponent(&mut s);
    for (player, cast) in [(C, true), (A, false), (A, true)] {
        s.pass_all();
        assert_eq!(s.who(), player);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 1);
        if cast {
            s.respond(Response::Pick(vec![0])).pay();
            assert_eq!(s.st.stack.last().unwrap().controller, player);
            s.pass_all();
            assert_eq!(s.st.player(player).life, 43);
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: C })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 3);
    assert_eq!(s.st.zones.libraries[B.index()].len(), 7);
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_unsupported_library_and_memory_fields() {
    for bad in [
        LESSON.replace("Shuffle your library,", "Shuffle another library,"),
        LESSON.replace("RememberFound$ True", "RememberFound$ False"),
        LESSON.replace("RememberFound$ True", "RememberRevealed$ True"),
        LESSON.replace("FoundDestination$ Exile", "FoundDestination$ Hand"),
        LESSON.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        LESSON.replace("K:Demonstrate", "K:Demonstrate:2"),
        LESSON.replace("Types:Sorcery", "Types:Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2707. The grant and the watcher have separate source lifetimes.
const TUTOR: &str = "Test Chalk Tutor";
const DEMO: &str = "Name:Test Chalk Tutor\nManaCost:0\nTypes:Creature Wizard\nPT:2/3\n\
S:Mode$ Continuous | Affected$ Card.YouCtrl+!wasCastFromYourHand | AffectedZone$ Stack | CheckSVar$ Earlier | SVarCompare$ EQ0 | AddKeyword$ Demonstrate | Description$ Text.\n\
SVar:Earlier:Count$ThisTurnCast_Card.YouCtrl+!wasCastFromYourHand\n\
T:Mode$ SpellCopy | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Count | TriggerDescription$ Text.\n\
SVar:Count:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const SPELL: &str = "Test Chalk Echo";
const ECHO: &str = "Name:Test Chalk Echo\nManaCost:1\nTypes:Instant\nK:Flashback:1\n\
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.\\nFlashback {1}";
const TOLL: &str = "Name:Test Chalk Toll\nManaCost:1\nTypes:Instant\nK:Flashback:1\n\
A:SP$ GainLife | Cost$ 1 Sac<1/Creature> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.\\nFlashback {1}";
const BREAK: &str = "Name:Test Chalk Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn classroom() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DEMO, ECHO, TOLL, STOP, BREAK, BEAM, PRISM], &[]),
        2707,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
        sc.cards(p, Battlefield, &["Island"; 4]);
    }
    sc.cards(A, Graveyard, &[SPELL; 2]);
    sc
}

fn instances(s: &Script, i: usize) -> usize {
    engine_core::layers::chars(&s.st, s.st.stack[i].id)
        .abilities
        .iter()
        .filter(|&&a| *s.st.catalog.ability(a) == card_model::demonstrate())
        .count()
}

#[test]
fn first_nonhand_cast_keeps_the_grant_through_a_second_cast_and_can_decline() {
    let mut sc = classroom();
    let tutor = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, SPELL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(tutor)).join(" ");
    assert!(
        text.contains("anywhere other than your hand")
            && text.contains("Whenever you copy a spell"),
        "{text}"
    );
    s.cast(SPELL).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(instances(&s, 0), 0);
    s.pass_all().cast_with(SPELL).pay().cast_with(SPELL).pay();
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!((instances(&s, 0), instances(&s, 2)), (1, 0));
    s.pass_all().pass_all();
    offer(&mut s, false);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(engine_core::layers::chars(&s.st, tutor).power, Some(2));
}

#[test]
fn a_copy_watcher_sees_only_its_controllers_copies_and_copies_do_not_count_as_casts() {
    let mut sc = classroom();
    let a = sc.card(A, Battlefield, TUTOR);
    let c = sc.card(C, Battlefield, TUTOR);
    sc.card(C, Graveyard, SPELL);
    let mut s = Script::new(sc.build());
    s.cast_with(SPELL).pay().pass_all();
    offer(&mut s, true);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        opponent(game);
        // APNAP puts C's watcher on top of A's. C copied, B did nothing.
        assert_eq!(
            game.st
                .stack
                .iter()
                .map(|so| so.controller)
                .collect::<Vec<_>>(),
            [A, A, C, A, C]
        );
        game.pass_all();
        assert_eq!(engine_core::layers::chars(&game.st, c).power, Some(3));
        assert_eq!(engine_core::layers::chars(&game.st, a).power, Some(2));
        game.pass_all().pass_all().pass_all().pass_all();
        assert_eq!(engine_core::layers::chars(&game.st, a).power, Some(3));
        assert_eq!(game.st.player(A).life, 42);
        assert_eq!(game.st.player(C).life, 41);
        assert_eq!(game.st.player(A).cast_this_turn.len(), 1);
        assert!(game.st.player(C).cast_this_turn.is_empty());
        game.pass().pass().cast_with(SPELL).pay();
        assert_eq!(game.st.stack.len(), 2);
        assert_eq!(instances(game, 0), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_countered_cast_before_the_grant_arrives_counts_until_the_next_turn() {
    let mut sc = classroom();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, TUTOR);
    sc.card(A, Graveyard, SPELL);
    sc.card(B, Hand, "Test Cloud Freeze");
    let mut s = Script::new(sc.build());
    s.cast_with(SPELL).pay();
    let first = s.st.stack[0].id;
    s.pass()
        .cast("Test Cloud Freeze")
        .target_object(first)
        .pass_all();
    s.cast(TUTOR).pay().pass_all();
    s.cast_with(SPELL).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    s.pass().pass().cast_with(SPELL).pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(instances(&s, 0), 1);
}

#[test]
fn a_grantor_must_survive_payment_but_can_leave_before_the_trigger_resolves() {
    for during in [false, true] {
        let mut sc = classroom();
        let tutor = sc.card(A, Battlefield, TUTOR);
        sc.card(A, Graveyard, "Test Chalk Toll");
        sc.card(A, Hand, "Test Chalk Break");
        let mut s = Script::new(sc.build());
        if during {
            s.cast_with("Test Chalk Toll").pay();
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            s.pick("sacrifice the tutor", |_, o| {
                *o == OptionDesc::Card { card: tutor }
            })
            .pay();
            assert_eq!(s.st.stack.len(), 1);
            assert!(!s.st.still_there(tutor));
            assert_eq!(instances(&s, 0), 0);
        } else {
            s.cast_with(SPELL)
                .pay()
                .cast("Test Chalk Break")
                .target_object(tutor)
                .pass_all();
            assert_eq!(s.st.stack.len(), 2);
            assert_eq!(instances(&s, 0), 0);
            s.pass_all();
            offer(&mut s, true);
            opponent(&mut s);
            assert_eq!(s.st.stack.len(), 3);
        }
    }
}

#[test]
fn two_sources_grant_two_independent_cast_triggers() {
    let mut sc = classroom();
    sc.cards(A, Battlefield, &[TUTOR; 2]);
    let mut s = Script::new(sc.build());
    s.cast_with(SPELL).pay();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(instances(&s, 0), 2);
    s.pass_all();
    offer(&mut s, false);
    s.pass_all();
    offer(&mut s, false);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_unmatched_history_restricted_copy_and_unsupported_grant_parameters() {
    for bad in [
        DEMO.replace("EQ0", "EQ1"),
        DEMO.replace(
            "ThisTurnCast_Card.YouCtrl+!wasCastFromYourHand",
            "ThisTurnCast_Card.YouCtrl+wasCastFromExile",
        ),
        DEMO.replace("AffectedZone$ Stack", "AffectedZone$ Battlefield"),
        DEMO.replace(
            "AddKeyword$ Demonstrate",
            "AddKeyword$ Demonstrate | AffectedX$ 2",
        ),
        DEMO.replace("SpellCopy |", "SpellCopy | ValidCard$ Creature |"),
        DEMO.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
