//! D-382. See docs/rules-notes/d382-library-search-triggers.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Library Sentinel\nManaCost:3\nTypes:Creature Fox\nPT:2/1\n\
 T:Mode$ SearchedLibrary | SearchOwnLibrary$ True | ValidPlayer$ Player.Opponent | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 2 | SubAbility$ Draw\nSVar:Draw:DB$ Draw\nOracle:Text.";
const LOOK: &str = "Name:Test Scout\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature | ChangeNum$ 2 | SpellDescription$ Text.\nOracle:Search your library for up to two creature cards, reveal them, put them into your hand, then shuffle.";
const EITHER: &str = "Name:Test Scout\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Hand | ChangeType$ Creature.YouOwn+cmcLE4 | SpellDescription$ Text.\nOracle:Search your library and/or graveyard for a creature card with mana value 4 or less, reveal it, and put it into your hand. If you search your library this way, shuffle.";
const THEM: &str = "Name:Test Scout\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.\nOracle:Search target opponent's library for a creature card and exile it. Then that player shuffles.";
const MIX: &str = "Name:Test Scout\nManaCost:0\nTypes:Instant\nA:SP$ Shuffle | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Target player shuffles their library.";
const EVERY: &str = "Name:Test Scout\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic | DefinedPlayer$ Player | Optional$ True | SpellDescription$ Text.\nOracle:Each player may search their library for a basic land card, put it onto the battlefield, then shuffle.";

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, spell], &[]),
        382,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Scout");
    sc.card(B, Battlefield, "Test Library Sentinel");
    sc
}

#[test]
fn the_search_triggers_once_before_finding_even_on_a_miss() {
    for (in_library, found) in [(0, 0), (2, 0), (2, 2)] {
        let mut sc = setup(LOOK);
        for _ in 0..in_library {
            sc.card(A, Library, "Test Library Sentinel");
        }
        let mut s = Script::new(sc.build());
        let id = s.find(B, Battlefield, "Test Library Sentinel").unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("an opponent searches their library"),
            "{words}"
        );
        s.cast("Test Scout").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.st.pending_triggers.len(), 1);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id)),
            1
        );
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert!(player_view(&s.st, B).decision.is_none());
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick((0..found).collect()));
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].facts.player, Some(A));
            assert_eq!(g.st.stack[0].controller, B);
            assert_eq!(g.st.player(A).life, 40);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 38);
            assert_eq!(g.st.zones.list(Hand, B).len(), 1);
            assert_eq!(g.st.zones.list(Hand, A).len(), found);
        }
        assert_eq!(s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn only_chosen_library_zones_count_even_if_the_graveyard_supplies_the_card() {
    for library in [true, false] {
        let mut sc = setup(EITHER);
        let grave = sc.card(A, Graveyard, "Test Library Sentinel");
        let mut s = Script::new(sc.build());
        s.cast("Test Scout").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchZones);
        assert!(s.st.pending_triggers.is_empty());
        s.respond(Response::Pick(if library { vec![0, 1] } else { vec![1] }));
        if library {
            assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
            s.pick("graveyard", |_, o| *o == OptionDesc::Card { card: grave });
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            usize::from(library)
        );
        assert_eq!(s.st.stack.len(), usize::from(library));
        assert!(s.find(A, Hand, "Test Library Sentinel").is_some());
    }
}

#[test]
fn shuffling_and_searching_someone_elses_library_are_not_own_searches() {
    for spell in [MIX, THEM] {
        let mut sc = setup(spell);
        sc.card(C, Battlefield, "Test Library Sentinel");
        let mut s = Script::new(sc.build());
        s.cast("Test Scout").target_player(B).pay().pass_all();
        if spell == THEM {
            assert_eq!(
                s.kind(),
                ChoiceKind::ChooseFrom {
                    owner: B,
                    zone: Library
                }
            );
            s.respond(Response::Pick(vec![]));
            assert_eq!(
                s.count(|e| matches!(
                    e,
                    Event::SearchedLibraryOf {
                        player: A,
                        owner: B
                    }
                )),
                1
            );
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
    }
}

#[test]
fn only_opponents_who_accept_get_counted() {
    let mut s = Script::new(setup(EVERY).build());
    s.cast("Test Scout").pay().pass_all();
    for p in [A, B, C] {
        assert_eq!((s.who(), s.kind()), (p, ChoiceKind::MayAbility));
        s.pick("may", |_, o| {
            *o == if p == A {
                OptionDesc::Decline
            } else {
                OptionDesc::Accept
            }
        });
        if p != A {
            assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.player, Some(C));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(C).life, 38);
}

#[test]
fn other_libraries_and_no_single_searcher_remain_blocked() {
    for bad in [
        WATCH.replace("SearchOwnLibrary$ True | ", ""),
        WATCH.replace("SearchOwnLibrary$ True", "SearchOwnLibrary$ False"),
        WATCH.replace("Player.Opponent", "Player.Active"),
        WATCH.replace("TriggeredPlayer", "TriggeredCardController"),
        WATCH.replace(
            "SearchOwnLibrary$ True",
            "SearchOwnLibrary$ True | FirstTime$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1483. See docs/rules-notes/d1483-search-history.md.
const TRAP: &str = "Name:Test Archive Ambush\nManaCost:5 U\nTypes:Instant Trap\n\
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | CheckSVar$ Searched | Description$ Text.\n\
A:SP$ Mill | NumCards$ 2 | ValidTgts$ Opponent | SpellDescription$ Text.\n\
SVar:Searched:Count$SearchedLibrary.Opponent\nOracle:Text.";

fn ambush(spell: &str, step: Step) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, TRAP], &[]),
        1483,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.card(p, Hand, "Test Archive Ambush");
    }
    sc.card(A, Hand, "Test Scout");
    Script::new(sc.build())
}

#[test]
fn on_a_failed_find_an_opponent_can_trap_a_different_player() {
    let mut s = ambush(LOOK, Step::PrecombatMain);
    assert!(!s.can_cast_with("Test Archive Ambush"));
    s.cast("Test Scout").pay().pass_all();
    assert!(player_view(&s.st, B).players[A.index()].searched_own_library_this_turn);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.who(), A);
    assert!(!s.can_cast_with("Test Archive Ambush"));
    s.pass();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut copy] {
        assert_eq!(g.who(), B);
        assert!(g.can_cast_with("Test Archive Ambush"));
        g.cast_with("Test Archive Ambush")
            .target_player(C)
            .pay()
            .pass_all();
        assert_eq!(g.st.zones.list(Graveyard, C).len(), 2);
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 1);
    }
    assert_eq!(s.events[mark..], copy.events);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn a_shuffle_or_another_players_library_never_enables_the_trap() {
    for spell in [THEM, MIX] {
        let mut s = ambush(spell, Step::PrecombatMain);
        s.cast("Test Scout").target_player(B).pay().pass_all();
        if spell == THEM {
            s.respond(Response::Pick(vec![]));
        }
        for p in [A, B, C] {
            assert!(!s.st.player(p).searched_own_library_this_turn);
            assert_eq!(s.who(), p);
            assert!(!s.can_cast_with("Test Archive Ambush"));
            s.pass();
        }
    }
}

#[test]
fn a_search_during_the_end_step_does_not_enable_a_trap_next_turn() {
    let mut s = ambush(&LOOK.replace("Types:Sorcery", "Types:Instant"), Step::End);
    s.cast("Test Scout")
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![]));
    s.pass();
    assert!(s.can_cast_with("Test Archive Ambush"));
    s.pass().pass(); // A already passed priority in this step.
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.who(), B);
    assert!(!s.st.player(A).searched_own_library_this_turn);
    assert!(!s.can_cast_with("Test Archive Ambush"));
}

#[test]
fn search_conditions_with_other_counts_or_searchers_stay_blocked() {
    for bad in [
        TRAP.replace(
            "CheckSVar$ Searched",
            "CheckSVar$ Searched | SVarCompare$ GE2",
        ),
        TRAP.replace("SearchedLibrary.Opponent", "SearchedLibrary.You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

#[test]
fn declined_searches_do_not_count_and_a_departed_opponents_search_still_does() {
    let finish = "Name:Test Final Notice\nManaCost:0\nTypes:Instant\n\
    A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 40 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[EVERY, TRAP, finish], &[]),
        1483,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(
        A,
        Hand,
        &["Test Final Notice", "Test Scout", "Test Archive Ambush"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Scout").pay().pass_all();
    for p in [A, B, C] {
        let choice = if p == B {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("may", |_, o| *o == choice);
        if p == B {
            s.respond(Response::Pick(vec![]));
        }
    }
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).searched_own_library_this_turn, p == B);
    }
    s.cast("Test Final Notice")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.players_in_game(), 2);
    assert!(s.can_cast_with("Test Archive Ambush"));
}
