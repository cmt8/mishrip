//! D-1324. The number of lands sacrificed may differ from X.
use card_model::{PlayerRule, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, players,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Shifting Shores";
const SHORES:&str="Name:Test Shifting Shores
ManaCost:X
Types:Sorcery
A:SP$ Sacrifice | SacValid$ Land | Amount$ X | RememberSacrificed$ True | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | NumCards$ Counted | SubAbility$ Rest
SVar:Rest:DB$ Effect | SetChosenNumber$ X | StaticAbilities$ More | ReplacementEffects$ Sleep | SubAbility$ Clear
SVar:More:Mode$ Continuous | Affected$ You | AdjustLandPlays$ Chosen | Description$ Text.
SVar:Sleep:Event$ Moved | ValidCard$ Land.YouCtrl | Destination$ Battlefield | ReplaceWith$ TapIt | ReplacementResult$ Updated | Description$ Text.
SVar:TapIt:DB$ Tap | ETB$ True | Defined$ ReplacedCard
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
SVar:Counted:Count$RememberedSize
SVar:Chosen:Count$ChosenNumber
Oracle:Text.";
const WELL: &str = "Name:Test Shore Well\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Rocky Road\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AdjustLandPlays$ 1 | Description$ Text.\nOracle:Text.";
const PUT: &str = "Name:Test Beach Gate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHORES, WELL, EXTRA, PUT], &[]),
        1324,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Hand, &["Test Beach Gate", "Mountain"]);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Test Shore Well"; 3]);
    sc
}
fn play(s: &mut Script) {
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
}
#[test]
fn fewer_lands_than_x_changes_only_the_draw_count() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Island"; 5]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    for part in [
        "sacrifice x lands",
        "draw",
        "x additional lands",
        "for each land sacrificed this way",
        "each land you control enters tapped",
        "until end of turn",
    ] {
        assert!(text.contains(part), "{text}");
    }
    s.cast(NAME).x(3).pay().pass_all();
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
    assert_eq!(players::land_plays(&s.st, A), Some(4));
    assert_eq!(players::land_plays(&s.st, B), Some(1));
    assert!(
        player_view(&s.st, B).players[0]
            .rules
            .contains(&PlayerRule::AdditionalLandPlays(3))
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for _ in 0..4 {
            play(g);
            let id = *g.st.zones.battlefield.last().unwrap();
            assert!(g.st.object(id).tapped);
        }
        assert!(!g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn x_zero_still_taps_lands_put_onto_the_battlefield_but_not_opponents_lands() {
    let mut s = Script::new(scene().build());
    s.cast(NAME).x(0).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    assert_eq!(players::land_plays(&s.st, A), Some(1));
    for p in [A, B] {
        if p == B {
            s.pass();
        }
        let land = s.find(p, Hand, "Mountain").unwrap();
        s.cast("Test Beach Gate")
            .pay()
            .pass_all()
            .pick("land", |_, o| *o == OptionDesc::Card { card: land });
        let live = s.find(p, Battlefield, "Mountain").unwrap();
        assert_eq!(s.st.object(live).tapped, p == A);
        assert_eq!(s.st.player(p).lands_played_this_turn, 0);
    }
}
#[test]
fn existing_bonuses_and_lands_already_played_are_counted_and_cleanup_expires_both_rules() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Rocky Road");
    sc.cards(A, Hand, &["Island", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    play(&mut s);
    s.cast(NAME).x(1).pay().pass_all();
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(players::land_plays(&s.st, A), Some(3));
    for _ in 0..2 {
        play(&mut s);
    }
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    for _ in 0..48 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(players::land_plays(&s.st, A), Some(2));
    assert!(s.st.lasting.is_empty());
}
#[test]
fn reject_changes_to_count_scope_or_entry_replacement() {
    for (before, after) in [
        ("Count$RememberedSize", "Count$YourLifeTotal"),
        ("ValidCard$ Land.YouCtrl", "ValidCard$ Land"),
        ("Count$ChosenNumber", "Count$RememberedSize"),
        ("Defined$ ReplacedCard", "Defined$ Self"),
        ("Affected$ You", "Affected$ Opponent"),
    ] {
        assert!(
            !forge_test_blockers(&SHORES.replace(before, after)).is_empty(),
            "{before}"
        );
    }
}
