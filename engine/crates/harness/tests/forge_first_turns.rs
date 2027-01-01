//! D-457. See docs/rules-notes/d457-first-turns.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, m0_game, save_json, script::Script,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Crescent Shoal\nManaCost:no cost\nTypes:Land\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Arrive | ReplacementResult$ Updated | Description$ Text.\n\
 SVar:Arrive:DB$ Tap | Defined$ Self | ETB$ True | ConditionCheckSVar$ When | ConditionSVarCompare$ GT3\n\
 SVar:When:Count$Compare Now GE1.Days.4\n\
 SVar:Now:PlayerCountPropertyYou$HasPropertyActive\n\
 SVar:Days:Count$YourTurns\n\
 Oracle:This land enters tapped unless it's your first, second, or third turn of the game.";
const EXTRA: &str = "Name:Test Warm Days\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Stiff Wind\nManaCost:0\nTypes:Artifact\nR:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.\nOracle:Text.";
const PUT: &str = "Name:Test Warm Shoal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAND, EXTRA, SKIP, PUT], &[]),
        457,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc
}

fn main_phase(s: &mut Script, turn: u32) {
    for _ in 0..120 {
        if s.st.turn.turn_number == turn && s.st.turn.step == Step::PrecombatMain {
            return;
        }
        s.pass();
    }
    panic!("missed turn {turn} main phase");
}

fn play(s: &mut Script, who: PlayerId, tapped: bool) {
    assert_eq!(s.who(), who);
    let id = s.find(who, Hand, "Test Crescent Shoal").unwrap();
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: id });
    let land = s.find(who, Battlefield, "Test Crescent Shoal").unwrap();
    assert_eq!(s.st.object(land).tapped, tapped);
}

#[test]
fn real_opener_counts_after_keep_even_in_a_duel() {
    let mut s = Script::new(m0_game(457));
    assert!(s.st.players.iter().all(|p| p.turns_started == 0));
    s.pick("second seat starts", |_, o| {
        *o == OptionDesc::Player { player: B }
    });
    for _ in 0..2 {
        assert_eq!(s.kind(), ChoiceKind::Mulligan);
        s.pick("keep", |_, o| *o == OptionDesc::Keep);
    }
    main_phase(&mut s, 1);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(
        (s.st.player(A).turns_started, s.st.player(B).turns_started),
        (0, 1)
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::StepBegan { step: Step::Draw })),
        0
    );
}

#[test]
fn individual_turns_include_consecutive_extra_turns_but_exclude_skipped_ones() {
    for skip in [false, true] {
        let mut sc = setup();
        if skip {
            sc.card(A, Battlefield, "Test Stiff Wind");
        }
        sc.cards(A, Hand, &["Test Warm Days", "Test Crescent Shoal"]);
        sc.card(B, Hand, "Test Crescent Shoal");
        let mut s = Script::new(sc.build());
        let land = s.find(A, Hand, "Test Crescent Shoal").unwrap();
        let text = rules_text(s.st.card_def(land)).join(" ");
        assert!(
            text.contains("unless it's your first, second, or third turn of the game"),
            "{text}"
        );
        play(&mut s, A, false);
        s.cast("Test Warm Days").target_player(B).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            main_phase(game, if skip { 2 } else { 5 });
            assert_eq!(game.st.turn.active, B);
            assert_eq!(game.st.player(A).turns_started, 1);
            assert_eq!(game.st.player(B).turns_started, if skip { 1 } else { 4 });
            let view = engine_core::player_view(&game.st, A);
            assert_eq!(
                view.players[B.index()].turns_started,
                if skip { 1 } else { 4 }
            );
            play(game, B, !skip);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn third_turn_is_inclusive_in_normal_rotation_and_an_opponents_turn_never_qualifies() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Crescent Shoal");
    sc.cards(B, Hand, &["Test Crescent Shoal", "Test Warm Shoal"]);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Warm Shoal").pay().pass_all();
    let id = s.find(B, Hand, "Test Crescent Shoal").unwrap();
    s.pick("put land", |_, o| *o == OptionDesc::Card { card: id });
    let land = s.find(B, Battlefield, "Test Crescent Shoal").unwrap();
    assert!(s.st.object(land).tapped);
    main_phase(&mut s, 5);
    assert_eq!(s.st.player(A).turns_started, 3);
    play(&mut s, A, false);
}

#[test]
fn reject_different_counts_other_players_and_unsupported_combinations() {
    for bad in [
        LAND.replace("YourTurns", "Turns"),
        LAND.replace("PropertyYou", "PropertyOpponent"),
        LAND.replace("GE1.Days.4", "GE1.Days.3"),
        LAND.replace("GT3", "LT3"),
        LAND.replace("GT3", "GT3 | UnlessCost$ PayLife<1> | UnlessPayer$ You"),
        LAND.replace("GT3", "GT3 | ConditionPresent$ Land.YouCtrl"),
        LAND.replace("GT3", "GT3 | PlayerTurn$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
