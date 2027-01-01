//! D-2237. See docs/rules-notes/d2237-die-exile-turn.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::move_object,
    players::may_play_face,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fortune Runner";
const HOST:&str="Name:Test Fortune Runner
ManaCost:2 R
Types:Creature Elf
PT:2/2
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Roll
SVar:Roll:DB$ RollDice | Sides$ 6 | ResultSubAbilities$ 1-2:Small,3-4:Medium,5-6:Large
SVar:Small:DB$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Use
SVar:Medium:DB$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Use
SVar:Large:DB$ Dig | Defined$ You | DigNum$ 3 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Use
SVar:Use:DB$ Effect | StaticAbilities$ Permit | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Clear
SVar:Permit:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlay$ True
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const QUICK: &str = "Name:Test Last Radish\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SLOW: &str = "Name:Test Late Sprout\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const STOP: &str = "Name:Test Last Winter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
fn start(seed: u64, top: &[&str], host: &str) -> (Script, ObjectId, ObjectId) {
    assert_eq!(forge_test_blockers(host), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[host, QUICK, SLOW, STOP], &[]),
        seed,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let runner = sc.card(A, Battlefield, NAME);
    let old = sc.card(A, Exile, "Test Late Sprout");
    sc.card(A, Hand, "Test Last Winter");
    sc.library(B, "Forest", 6);
    sc.cards(A, Library, top);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.st.stack.len(), 1);
    (s, runner, old)
}
fn advance(s: &mut Script, turn: PlayerId, step: Step) {
    for _ in 0..100 {
        if (s.st.turn.active, s.st.turn.step) == (turn, step) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("did not reach step")
}
#[test]
fn replayed_roll_grants_only_the_selected_number_of_public_cards() {
    let mut seen = [false; 3];
    for seed in 0..30 {
        let (mut s, host, old) = start(
            seed,
            &["Forest", "Test Late Sprout", "Test Last Radish"],
            HOST,
        );
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(
            text.contains("this turn") && text.contains("play"),
            "{text}"
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        replay.pass_all();
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        let result = s
            .events
            .iter()
            .find_map(|e| match e {
                Event::DiceRolled { natural, .. } => Some(natural[0]),
                _ => None,
            })
            .unwrap();
        let expected = result.div_ceil(2) as usize;
        seen[expected - 1] = true;
        assert_eq!(s.st.zones.exile.len(), expected + 1);
        for &id in &s.st.zones.exile {
            assert!(s.st.object(id).face_down.is_none());
            assert_eq!(may_play_face(&s.st, A, id, 0), id != old);
            assert!(!may_play_face(&s.st, B, id, 0));
        }
        if seen.iter().all(|&v| v) {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}

fn three() -> String {
    HOST.replace("DigNum$ 1", "DigNum$ 3")
        .replace("DigNum$ 2", "DigNum$ 3")
}

#[test]
fn departing_attacker_still_gives_ordinary_timing_costs_and_land_limit() {
    let (mut s, host, old) = start(
        12,
        &["Forest", "Test Late Sprout", "Test Last Radish"],
        &three(),
    );
    s.cast("Test Last Winter")
        .target_object(host)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 4);
    assert!(!s.can_cast("Test Late Sprout"));
    assert!(!s.can_cast("Test Last Radish"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    advance(&mut s, A, Step::PostcombatMain);
    assert!(s.can_cast("Test Late Sprout"));
    assert!(!s.can_cast("Test Last Radish"));
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.cast("Test Last Radish").pay().pass_all();
        game.cast("Test Late Sprout").pass_all();
        assert_eq!(game.st.player(A).life, 48);
        assert_eq!(game.st.zones.exile, [old]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn permission_ends_at_cleanup_and_leaving_exile_makes_a_new_object() {
    let (mut s, _, old) = start(21, &["Forest", "Forest", "Test Last Radish"], &three());
    s.pass_all();
    advance(&mut s, A, Step::PostcombatMain);
    let radish = s.find(A, Exile, "Test Last Radish").unwrap();
    assert!(may_play_face(&s.st, A, radish, 0));
    let moved = move_object(&mut s.st, radish, Graveyard, LibraryPosition::Top, None);
    let again = move_object(&mut s.st, moved, Exile, LibraryPosition::Top, None);
    assert!(!may_play_face(&s.st, A, again, 0));
    s.pick("first land", |_, o| {
        matches!(o, OptionDesc::PlayLand { .. })
    });
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    let forest = s.find(A, Exile, "Forest").unwrap();
    assert!(may_play_face(&s.st, A, forest, 0));
    advance(&mut s, B, Step::PrecombatMain);
    for id in [old, forest, again] {
        assert!(!may_play_face(&s.st, A, id, 0));
        assert_eq!(s.st.object(id).zone, Exile);
    }
}

#[test]
fn short_library_grants_only_the_cards_actually_exiled() {
    for top in [&[][..], &["Test Late Sprout"][..]] {
        let (mut s, _, old) = start(6, top, &three());
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), top.len() + 1);
        for &card in &s.st.zones.exile {
            assert_eq!(may_play_face(&s.st, A, card, 0), card != old);
        }
    }
}
#[test]
fn unsupported_destinations_memory_and_grants_remain_blocked() {
    for (from, to) in [
        ("Defined$ You", "Defined$ Opponent"),
        ("DestinationZone$ Exile", "DestinationZone$ Hand"),
        ("DigNum$ 3", "DigNum$ 0"),
        ("ChangeNum$ All", "ChangeNum$ 1"),
        ("RememberObjects$ Remembered", "RememberObjects$ ChosenCard"),
        (
            "ForgetOnMoved$ Exile",
            "ForgetOnMoved$ Exile | Duration$ Permanent",
        ),
        (
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&HOST.replace(from, to)).is_empty(),
            "{from} => {to}"
        );
    }
}
