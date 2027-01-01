//! D-169. CR 101.4 and 400.2. A public choice on resolution
//! may cover one player's cards, or a single pool across players.
use engine_core::client::Seat;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, seat_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CRAB: &str = "Name:Test Pale Crab\nManaCost:U\nTypes:Creature Crab\nPT:2/2\nOracle:";
const TOAD: &str = "Name:Test Pale Toad\nManaCost:U\nTypes:Creature Frog\nPT:1/1\nOracle:";
// No targets. The initial decision happens after all three seats pass.
fn spell(fields: &str, oracle: &str) -> String {
    format!(
        "Name:Test Gather\nManaCost:U\nTypes:Instant\nA:SP$ ChangeZone | Hidden$ True | {fields} | SpellDescription$ Text.\nOracle:{oracle}"
    )
}

fn scene(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[text, CRAB, TOAD], &[]),
        169,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Zone::Battlefield, "Island");
    sc.card(A, Zone::Hand, "Test Gather");
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn cast(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Gather").pay().pass_all();
    s
}

fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::Card { card: id })
}

fn pick(s: &mut Script, id: ObjectId) {
    s.pick("chosen card", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_101_4b_graveyard_choices_are_public_before_simultaneous_returns() {
    let text = spell(
        "Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature | DefinedPlayer$ Player | Mandatory$ True",
        "Each player puts a creature card from their graveyard onto the battlefield.",
    );
    let mut sc = scene(&text);
    let a = sc.cards(A, Zone::Graveyard, &["Test Pale Crab", "Test Pale Toad"]);
    let b = sc.cards(B, Zone::Graveyard, &["Test Pale Crab", "Test Pale Toad"]);
    let c = sc.card(C, Zone::Graveyard, "Test Pale Crab");
    let mut s = cast(sc);
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert!(offered(&s, a[0]) && !offered(&s, b[0]));
    pick(&mut s, a[0]);
    assert_eq!(s.who(), B);
    assert!(!offered(&s, a[1]) && offered(&s, b[0]));
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert_eq!(v.public_choices, [(A, vec![a[0]])]);
        assert!(v.revealed.is_empty());
        assert_eq!(v.decision.is_some(), seat == Seat::Player(B));
    }
    assert_eq!(s.st.object(a[0]).zone, Zone::Graveyard);
    assert_eq!(s.st.object(c).zone, Zone::Graveyard);
    pick(&mut s, b[1]);
    // The only qualifying card in C's graveyard is forced.
    for (owner, card) in [
        (A, "Test Pale Crab"),
        (B, "Test Pale Toad"),
        (C, "Test Pale Crab"),
    ] {
        let id = s.find(owner, Zone::Battlefield, card).unwrap();
        assert_eq!(chars(&s.st, id).controller, owner);
    }
    assert!(seat_view(&s.st, Seat::Spectator).public_choices.is_empty());
}

#[test]
fn cr_101_4a_previous_hand_selections_stay_hidden() {
    let text = spell(
        "Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature | DefinedPlayer$ Player | Mandatory$ True",
        "Each player puts a creature card from their hand onto the battlefield.",
    );
    let mut sc = scene(&text);
    let a = sc.cards(A, Zone::Hand, &["Test Pale Crab", "Test Pale Toad"]);
    sc.cards(B, Zone::Hand, &["Test Pale Crab", "Test Pale Toad"]);
    let mut s = cast(sc);
    pick(&mut s, a[0]);
    assert_eq!(s.who(), B);
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert!(v.public_choices.is_empty());
        assert!(!v.revealed.iter().any(|o| o.id == a[0]));
    }
}

#[test]
fn cr_110_2a_one_pool_returns_under_the_spell_controllers_control() {
    let text = spell(
        "Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature | GainControl$ True | Tapped$ True | Mandatory$ True",
        "Put a creature card from a graveyard onto the battlefield tapped under your control.",
    );
    let mut sc = scene(&text);
    let a = sc.card(A, Zone::Graveyard, "Test Pale Crab");
    let b = sc.card(B, Zone::Graveyard, "Test Pale Crab");
    let c = sc.card(C, Zone::Graveyard, "Test Pale Toad");
    let land = sc.card(C, Zone::Graveyard, "Forest");
    let mut s = cast(sc);
    assert_eq!(s.who(), A);
    assert!(offered(&s, a) && offered(&s, b) && offered(&s, c) && !offered(&s, land));
    pick(&mut s, c);
    let id = s.find(C, Zone::Battlefield, "Test Pale Toad").unwrap();
    assert!(s.st.object(id).tapped);
    assert_eq!(chars(&s.st, id).controller, A);
    assert_eq!(s.st.object(a).zone, Zone::Graveyard);
    assert_eq!(s.st.object(b).zone, Zone::Graveyard);
}

#[test]
fn cr_400_3_one_pool_can_return_a_card_to_someone_elses_hand_or_none() {
    let text = spell(
        "Origin$ Graveyard | Destination$ Hand | ChangeType$ Creature",
        "You may put a creature card from a graveyard into its owner's hand.",
    );
    for decline in [false, true] {
        let mut sc = scene(&text);
        sc.card(A, Zone::Graveyard, "Test Pale Crab");
        let id = sc.card(B, Zone::Graveyard, "Test Pale Toad");
        let mut s = cast(sc);
        assert!(offered(&s, id));
        if decline {
            s.respond(Response::Pick(vec![]));
        } else {
            pick(&mut s, id);
        }
        assert_eq!(s.find(B, Zone::Hand, "Test Pale Toad").is_some(), !decline);
        assert!(s.find(A, Zone::Hand, "Test Pale Toad").is_none());
    }
}

#[test]
fn cr_101_4a_player_without_a_valid_choice_cant_select_an_opponents_permanent() {
    let text = spell(
        "Origin$ Battlefield | Destination$ Hand | ChangeType$ Creature | Mandatory$ True | DefinedPlayer$ Player",
        "Each player returns a creature they control to its owner's hand.",
    );
    let mut sc = scene(&text);
    let a = sc.card(A, Zone::Battlefield, "Test Pale Crab");
    let b = sc.cards(B, Zone::Battlefield, &["Test Pale Crab", "Test Pale Toad"]);
    let mut s = cast(sc);
    assert_eq!(s.who(), B);
    assert!(offered(&s, b[1]) && !offered(&s, a));
    assert_eq!(
        seat_view(&s.st, Seat::Player(B)).public_choices,
        [(A, vec![a])]
    );
    pick(&mut s, b[1]);
    assert!(s.find(A, Zone::Hand, "Test Pale Crab").is_some());
    assert!(s.find(B, Zone::Hand, "Test Pale Toad").is_some());
    assert_eq!(s.st.object(b[0]).zone, Zone::Battlefield);
}

#[test]
fn one_player_chooses_once_per_opponent_not_once_across_all_graveyards() {
    let text = spell(
        "Origin$ Graveyard | Destination$ Exile | ChangeType$ Creature | DefinedPlayer$ Opponent | Chooser$ You",
        "You may exile a creature card from each opponent's graveyard.",
    );
    let mut sc = scene(&text);
    let a = sc.card(A, Zone::Graveyard, "Test Pale Crab");
    let b = sc.card(B, Zone::Graveyard, "Test Pale Crab");
    let c = sc.card(C, Zone::Graveyard, "Test Pale Toad");
    let mut s = cast(sc);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: B,
            zone: Zone::Graveyard
        }
    );
    assert_eq!(s.who(), A);
    assert!(!offered(&s, a) && offered(&s, b) && !offered(&s, c));
    pick(&mut s, b);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: C,
            zone: Zone::Graveyard
        }
    );
    assert_eq!(s.who(), A);
    assert_eq!(s.st.object(b).zone, Zone::Graveyard);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(B, Zone::Exile, "Test Pale Crab").is_some());
    assert_eq!(s.st.object(a).zone, Zone::Graveyard);
    assert_eq!(s.st.object(c).zone, Zone::Graveyard);
}

#[test]
fn cr_400_3_battlefield_without_a_defined_player_can_choose_from_any_controller() {
    let text = spell(
        "Origin$ Battlefield | Destination$ Hand | ChangeType$ Creature | Mandatory$ True",
        "Return a creature to its owner's hand.",
    );
    let mut sc = scene(&text);
    let a = sc.card(A, Zone::Battlefield, "Test Pale Crab");
    let b = sc.card(B, Zone::Battlefield, "Test Pale Toad");
    let mut s = cast(sc);
    assert!(offered(&s, a) && offered(&s, b));
    pick(&mut s, b);
    assert!(s.find(B, Zone::Hand, "Test Pale Toad").is_some());
}

#[test]
fn reject_unsupported_shared_pool_combinations_and_ambiguous_choosers() {
    for fields in [
        "Origin$ Graveyard | Destination$ Exile | Chooser$ Opponent",
        "Origin$ Graveyard | Destination$ Hand | Mandatory$ False",
        "Origin$ Graveyard | Destination$ Library",
        "Origin$ Graveyard | Destination$ Battlefield | GainControl$ False",
        "Origin$ Graveyard | Destination$ Battlefield | Tapped$ False",
        "Origin$ Graveyard | Destination$ Exile | AtRandom$ True",
        "Origin$ Graveyard | Destination$ Exile | ShareLandType$ True",
        "Origin$ Battlefield | Destination$ Hand | DefinedPlayer$ Player | Chooser$ Player",
        "Origin$ Battlefield | Destination$ Exile | Optional$ True | DefinedPlayer$ Opponent | Chooser$ You",
    ] {
        assert!(
            !forge_test_blockers(&spell(fields, "Text.")).is_empty(),
            "{fields}"
        );
    }
}

#[test]
fn defending_player_chooses_among_their_own_permanents() {
    let creature = "Name:Test Gather\nManaCost:U\nTypes:Creature Eel\nPT:1/1\n\
        T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigExile | TriggerDescription$ Text.\n\
        SVar:TrigExile:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | DefinedPlayer$ TriggeredDefendingPlayer | Mandatory$ True | ChangeType$ Permanent | ChangeNum$ 2 | Chooser$ DefendingPlayer | Hidden$ True\nOracle:Text.";
    let mut sc = scene(creature);
    let eel = sc.card(A, Zone::Battlefield, "Test Gather");
    let other = sc.card(B, Zone::Battlefield, "Test Pale Toad");
    let targets = sc.cards(
        C,
        Zone::Battlefield,
        &["Forest", "Test Pale Crab", "Test Pale Toad"],
    );
    let mut s = Script::new(sc.build());
    for _ in 0..30 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        s.pass();
    }
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender} if *attacker==eel&&*defender==C),
    );
    s.pass_all();
    assert_eq!(s.who(), C);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert!(!offered(&s, other) && !offered(&s, eel));
    for id in &targets {
        assert!(offered(&s, *id));
    }
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.st.object(other).zone, Zone::Battlefield);
}

#[test]
fn cr_701_24d_shuffle_from_hand_once_even_when_zero_are_chosen() {
    use engine_core::events::Event;
    let spell = spell(
        "Origin$ Hand | Destination$ Library | ChangeType$ Card | ChangeNum$ 2 | Shuffle$ True",
        "Shuffle up to two cards from your hand into your library.",
    );
    for n in 0..=2 {
        let mut sc = scene(&spell);
        sc.cards(A, Zone::Hand, &["Test Pale Toad", "Test Pale Crab"]);
        let mut s = cast(sc);
        assert_eq!(s.who(), A);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        for seat in [Seat::Player(B), Seat::Spectator] {
            let v = seat_view(&s.st, seat);
            assert!(v.decision.is_none() && v.revealed.is_empty() && v.public_choices.is_empty());
        }
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.st.zones.libraries[0].len(), 8 + n);
        assert_eq!(
            s.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}

#[test]
fn cr_701_24_count_shuffled_cards_for_later_draws() {
    use engine_core::events::Event;
    let text = "Name:Test Gather\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Hand | Destination$ Library | ChangeType$ Card | ChangeNum$ X | Shuffle$ True | RememberChanged$ True | SubAbility$ DBDraw | SpellDescription$ Text.\n\
        SVar:X:Count$ValidHand Card.YouOwn\n\
        SVar:DBDraw:DB$ Draw | NumCards$ Y | SubAbility$ DBCleanup\n\
        SVar:Y:Remembered$Amount\n\
        SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
        Oracle:Shuffle any number of cards from your hand into your library, then draw that many cards.";
    let mut sc = scene(text);
    sc.cards(
        A,
        Zone::Hand,
        &["Test Pale Crab", "Test Pale Toad", "Island"],
    );
    let mut s = cast(sc);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.zones.hands[0].len(), 3);
    assert_eq!(
        s.count(|e| matches!(e,Event::Drew{player,..} if *player==A)),
        2
    );
    let shuffle = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Shuffled { .. }))
        .unwrap();
    let draw = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Drew { .. }))
        .unwrap();
    assert!(shuffle < draw);
}
