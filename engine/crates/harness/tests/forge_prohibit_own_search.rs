//! D-1110. Match a searcher, library owner, and effect controller.
use card_model::{CardZone, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Silent Archive";
const ARCHIVE:&str="Name:Test Silent Archive
ManaCost:4
Types:Artifact
S:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.
A:AB$ Mill | Cost$ T | NumCards$ 2 | ValidTgts$ Player | SubAbility$ Empty | SpellDescription$ Text.
SVar:Empty:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | Defined$ Opponent | ChangeType$ Card
Oracle:Text.";
const SEARCH: &str = "Test Distant Map";
const FIND: &str = "Name:Test Distant Map\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.\nOracle:Search your library for a card, put it into your hand, then shuffle.";
const MAY: &str = "Name:Test Distant Map\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature | Optional$ True | SpellDescription$ Text.\nOracle:You may search your library for a creature card, reveal it, put it into your hand, then shuffle.";
const OTHER: &str = "Name:Test Distant Map\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.\nOracle:Search target opponent's library for a creature card and exile it. Then that player shuffles.";
const EACH: &str = "Name:Test Distant Map\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic | DefinedPlayer$ Player | Optional$ True | SpellDescription$ Text.\nOracle:Each player may search their library for a basic land card, put it onto the battlefield, then shuffle.";
const BOTH: &str = "Name:Test Distant Map\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Hand | ChangeType$ Creature.YouOwn+cmcLE2 | SpellDescription$ Text.\nOracle:Search your library and/or graveyard for a creature card with mana value 2 or less, reveal it, and put it into your hand. If you search your library this way, shuffle.";
const FOX: &str = "Name:Test Reed Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const MASK: &str = "Name:Test Archive Seal\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Archive Fire\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Book Worm\nManaCost:3\nTypes:Creature Wurm\nPT:2/3\n\
 T:Mode$ SearchedLibrary | SearchOwnLibrary$ True | ValidPlayer$ Player.Opponent | TriggerZones$ Battlefield | Execute$ Pay | TriggerDescription$ Text.\n\
 SVar:Pay:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 2\nOracle:Text.";
fn scene(spell: &str, active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ARCHIVE, spell, MASK, BREAK, WATCH, FOX], &[]),
        1110,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
        sc.card(p, Library, "Test Reed Fox");
        sc.card(p, Graveyard, "Test Reed Fox");
    }
    sc.card(B, Battlefield, NAME);
    sc.card(active, Hand, SEARCH);
    sc
}
#[test]
fn mandatory_shuffle_only_no_search_trigger_library_view_or_find() {
    for (spell, shuffles) in [(FIND, 1), (MAY, 0)] {
        let mut sc = scene(spell, A);
        sc.card(B, Battlefield, "Test Book Worm");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("their controller to search their library")
                && text.contains("all opponents' graveyards"),
            "{text}"
        );
        s.cast(SEARCH).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert!(s.st.zones.list(Hand, A).is_empty());
        for p in [A, B, C] {
            assert!(player_view(&s.st, p).revealed.is_empty());
            assert!(!s.st.player(p).searched_own_library_this_turn);
        }
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::SearchedLibrary { .. } | Event::SearchFound { .. } | Event::Revealed { .. }
            )),
            0
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            shuffles
        );
    }
}
#[test]
fn current_rules_apply_at_resolution_and_the_source_controller_is_exempt() {
    for p in [A, B] {
        let mut sc = scene(FIND, p);
        sc.card(p, Hand, "Test Archive Fire");
        let mut s = Script::new(sc.build());
        s.cast(SEARCH);
        if p == A {
            let source = s.find(B, Battlefield, NAME).unwrap();
            s.cast("Test Archive Fire").target_object(source).pass_all();
        }
        s.pass_all();
        assert_eq!((s.who(), s.kind()), (p, ChoiceKind::SearchLibrary));
        s.respond(Response::Pick(vec![0]));
        assert_eq!(
            s.count(|e| matches!(e,Event::SearchedLibrary{player} if *player==p)),
            1
        );
    }
}
#[test]
fn other_opponents_may_make_each_other_search() {
    for (caster, other) in [(A, C), (C, A)] {
        let mut s = Script::new(scene(EACH, caster).build());
        s.cast(SEARCH).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            for _ in 0..2 {
                assert_eq!(g.kind(), ChoiceKind::MayAbility);
                let player = g.who();
                assert_ne!(player, caster);
                if player == other {
                    g.pick("search", |_, o| *o == OptionDesc::Accept);
                    assert_eq!((g.who(), g.kind()), (other, ChoiceKind::SearchLibrary));
                    g.respond(Response::Pick(vec![0]));
                } else {
                    g.pick("decline", |_, o| *o == OptionDesc::Decline);
                }
            }
            assert_eq!(g.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
            assert_eq!(
                g.count(|e| matches!(e,Event::Shuffled{player} if *player==other)),
                1
            );
            assert!(g.find(other, Battlefield, "Forest").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn opponents_may_still_search_another_library_and_their_own_graveyard() {
    let mut s = Script::new(scene(OTHER, A).build());
    s.cast(SEARCH).target_player(C).pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(C, Exile, "Test Reed Fox").is_some());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::SearchedLibraryOf {
                player: A,
                owner: C
            }
        )),
        1
    );
    let mut s = Script::new(scene(BOTH, A).build());
    s.cast(SEARCH).pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::SearchZone {
            zone: CardZone::Graveyard
        }]
    );
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, "Test Reed Fox").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Shuffled { .. } | Event::SearchedLibrary { .. })),
        0
    );
}
#[test]
fn first_mill_any_legal_target_then_exile_every_opponents_graveyard() {
    for (target, mask) in [(B, false), (C, false), (C, true)] {
        let mut sc = scene(FIND, B);
        sc.card(C, Hand, "Test Archive Seal");
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_player(target).pay();
        if mask {
            s.pass().cast("Test Archive Seal").pay().pass_all();
        }
        s.pass_all().keep_graveyard_order();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(mask)
        );
        assert_eq!(
            s.st.zones.list(Graveyard, B).len(),
            if target == B { 3 } else { 1 }
        );
        for p in [A, C] {
            assert_eq!(s.st.zones.list(Graveyard, p).len(), usize::from(mask));
        }
        assert_eq!(
            s.st.zones.exile.len(),
            if mask {
                0
            } else if target == B {
                2
            } else {
                4
            }
        );
    }
}
#[test]
fn unsupported_scopes_and_zone_params_are_rejected() {
    for bad in [
        ARCHIVE.replace("Affected$ Opponent", "Affected$ You"),
        ARCHIVE.replace(
            "Opponent | ChangeType",
            "Opponent | Tapped$ True | ChangeType",
        ),
        ARCHIVE.replace("abilities you control", "abilities your team controls"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2359. Searcher and library owner can differ. A second player
// controlling a search cannot override a prohibition either.
const LOCK:&str="Name:Test Silent Archive
ManaCost:4
Types:Artifact
S:Mode$ Continuous | Affected$ Opponent | AddKeyword$ CantSearchLibrary | Description$ Text.
R:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.
Oracle:Text.";
const TURN: &str = "Name:Test Extra Day\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";

fn locked(spell: &str, active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LOCK, spell, FOX, WATCH, BREAK, TURN], &[]),
        2359,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
        sc.card(p, Library, "Test Reed Fox");
        sc.card(p, Graveyard, "Test Reed Fox");
    }
    sc.card(B, Battlefield, NAME);
    sc.card(active, Hand, SEARCH);
    sc
}

#[test]
fn any_library_is_barred_to_opponents_but_an_independent_shuffle_still_happens() {
    for (spell, owner, shuffles) in [(FIND, A, 1), (MAY, A, 0), (OTHER, C, 1)] {
        let mut sc = locked(spell, A);
        sc.card(B, Battlefield, "Test Book Worm");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            words.contains("can't search libraries") && words.contains("begin an extra turn"),
            "{words}"
        );
        s.cast(SEARCH);
        if spell == OTHER {
            s.target_player(owner);
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e,Event::Shuffled{player} if *player==owner)),
            shuffles
        );
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::SearchedLibrary { .. }
                    | Event::SearchedLibraryOf { .. }
                    | Event::SearchFound { .. }
            )),
            0
        );
        for p in [A, B, C] {
            assert!(player_view(&s.st, p).revealed.is_empty());
        }
        assert!(s.find(owner, Library, "Test Reed Fox").is_some());
    }
}

#[test]
fn apply_the_prohibition_per_searcher_even_when_someone_else_controls_the_spell() {
    for caster in [A, B, C] {
        let mut s = Script::new(locked(EACH, caster).build());
        s.cast(SEARCH).pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
        s.pick("search", |_, o| *o == OptionDesc::Accept)
            .respond(Response::Pick(vec![0]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
    }
    let mut s = Script::new(locked(OTHER, B).build());
    s.cast(SEARCH)
        .target_player(C)
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert!(s.find(C, Exile, "Test Reed Fox").is_some());
}

#[test]
fn a_graveyard_alternative_remains_legal_and_extra_turn_replacements_check_live_sources() {
    for gone in [false, true] {
        let mut sc = locked(BOTH, A);
        sc.turn(A, Step::End);
        if gone {
            sc.card(A, Hand, "Test Archive Fire");
        }
        sc.card(A, Hand, "Test Extra Day");
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).pass_all();
        assert_eq!(
            s.options(),
            [OptionDesc::SearchZone {
                zone: CardZone::Graveyard
            }]
        );
        s.respond(Response::Pick(vec![0]));
        assert!(s.find(A, Hand, "Test Reed Fox").is_some());
        s.cast("Test Extra Day").target_player(C).pass_all();
        if gone {
            s.cast("Test Archive Fire").target(NAME).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.active, if gone { C } else { B });
    }
}

#[test]
fn reject_unvalidated_search_scopes() {
    for bad in [
        LOCK.replace("Affected$ Opponent", "Affected$ You"),
        LOCK.replace(
            "Affected$ Opponent",
            "Affected$ Opponent | IsPresent$ Card.Self+untapped",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
