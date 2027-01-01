//! D-1539. CR 103.6b and 603.7. The kept card stays in the hand.
//! Each reveal creates its own delayed trigger and no other hand is public.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    new_game, player_view, seat_view,
    turn::Step,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Distant Witness";
const REVEAL: &str = "Name:Test Distant Witness\nManaCost:7\nTypes:Creature Spirit\nPT:5/5\n\
K:MayEffectFromOpeningHand:Show\n\
SVar:Show:DB$ Reveal | RevealDefined$ Self | SubAbility$ Wait | SpellDescription$ Text.\n\
SVar:Wait:DB$ Effect | Triggers$ First | Duration$ Permanent\n\
SVar:First:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Look | OneOff$ True | TriggerDescription$ Text.\n\
SVar:Look:DB$ Dig | DigNum$ 4 | DestinationZone$ Library | DestinationZone2$ Exile | ChangeNum$ 1 | LibraryPosition$ 0 | Optional$ True\nOracle:You may reveal this card from your opening hand. If you do, look at the top cards of your library.";

fn change(body: &str, own: bool) -> String {
    let mut s = format!(
        "{}SVar:Look:DB$ {body}\nOracle:You may reveal this card from your opening hand. If you do, look at the top cards of your library.",
        REVEAL.split("SVar:Look:").next().unwrap()
    );
    if !own {
        s = s
            .replace(" | Duration$ Permanent", "")
            .replace(" | ValidPlayer$ You", "");
    }
    s
}

fn setup(card: &str, seat: PlayerId, hand: u32, n: usize) -> Script {
    let cat = forge_test_catalog(&[card], &[]);
    let cfg = GameConfig {
        starting_hand_size: hand,
        ..GameConfig::constructed_1v1()
    };
    let decks = [A, B].map(|p| vec![cat.find(if p == seat { NAME } else { "Forest" }).unwrap(); n]);
    let mut s = Script::new(new_game(cfg, cat, &decks, 1539).unwrap());
    s.pick("first", |_, o| *o == OptionDesc::Player { player: A });
    while s.kind() == ChoiceKind::Mulligan {
        s.pick("keep", |_, o| *o == OptionDesc::Keep);
    }
    assert_eq!(s.kind(), ChoiceKind::OpeningHand);
    s
}
fn done(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::OpeningHand);
    s.pick("done", |_, o| *o == OptionDesc::Decline);
}
fn show(s: &mut Script) {
    s.pick("reveal", |_, o| matches!(o, OptionDesc::Card { .. }));
}

#[test]
fn each_copy_only_once_until_the_first_turn_then_independent_private_looks() {
    let mut s = setup(REVEAL, A, 2, 12);
    let text = card_model::describe::rules_text(s.st.catalog.get(s.st.catalog.find(NAME).unwrap()))
        .join(" ");
    assert!(
        text.contains("your first upkeep")
            && text.contains("opening hand")
            && text.contains("exile"),
        "{text}"
    );
    let mut view = EventView::new(&s.st, Seat::Spectator);
    let mut model = knowledge::Model::new(&s.st, Seat::Spectator);
    let first = s.events.len();
    let original = s.st.zones.hands[0].clone();
    show(&mut s);
    assert_eq!(s.options().len(), 2);
    let revealed = seat_view(&s.st, Seat::Spectator).revealed;
    assert_eq!(revealed.len(), 1);
    assert!(!s.options().contains(&OptionDesc::Card {
        card: revealed[0].id
    }));
    assert_eq!(original, s.st.zones.hands[0]);
    s = reload_opening(s);
    show(&mut s);
    assert_eq!(s.options(), [OptionDesc::Decline]);
    assert_eq!(s.st.delayed.len(), 2);
    done(&mut s);
    assert_eq!(s.who(), B);
    for e in &s.events[first..] {
        let out = view.redact(std::slice::from_ref(e));
        model.check(e, &out);
    }
    let public = seat_view(&s.st, Seat::Spectator);
    model.check_view(&s.st, &public);
    assert_eq!(public.revealed.len(), 2);
    let start = s.events.len();
    done(&mut s);
    assert!(
        s.events[start..]
            .iter()
            .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.len()==2))
    );
    assert!(player_view(&s.st, B).revealed.is_empty());
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 4);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, B).revealed.is_empty());
    let OptionDesc::Card { card } = s.options()[2] else {
        unreachable!()
    };
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.respond(Response::Pick(vec![2]));
        assert_eq!(g.st.zones.exile.len(), 3);
        assert_eq!(g.st.zones.libraries[0].last(), Some(&card));
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::ChooseCards);
        assert!(g.options().contains(&OptionDesc::Card { card }));
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.st.zones.exile.len(), 7);
        assert_eq!(g.st.zones.libraries[0].len(), 3);
        assert_eq!(g.st.zones.hands[0], original);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
fn reload_opening(mut s: Script) -> Script {
    let replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(replay.options(), s.options());
    s.st = replay.st;
    s
}

#[test]
fn own_first_upkeep_waits_until_the_revealing_players_turn() {
    let mut s = setup(REVEAL, B, 1, 3);
    done(&mut s);
    show(&mut s);
    done(&mut s);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.delayed.len(), 1);
    for _ in 0..40 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(Vec::new()));
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.delayed.is_empty());
}

#[test]
fn declining_never_reveals_or_registers_the_card() {
    let mut s = setup(REVEAL, A, 1, 6);
    let n = s.events.len();
    done(&mut s);
    done(&mut s);
    assert!(
        !s.events[n..]
            .iter()
            .any(|e| matches!(e, Event::Revealed { .. } | Event::DelayedCreated { .. }))
    );
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
}

#[test]
fn the_first_upkeep_of_the_game_can_belong_to_someone_else() {
    for (body, a, b) in [
        ("SetLife | Defined$ You | LifeAmount$ 26", 20, 26),
        (
            "LoseLife | Defined$ Player.Opponent | LifeAmount$ 3 | SubAbility$ Recover\nSVar:Recover:DB$ GainLife | Defined$ You | LifeAmount$ AFLifeLost",
            17,
            23,
        ),
        ("Mill | Defined$ Player.Opponent | NumCards$ 7", 20, 20),
    ] {
        let mut s = setup(&change(body, false), B, 1, 12);
        done(&mut s);
        show(&mut s);
        done(&mut s);
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!((s.st.player(A).life, s.st.player(B).life), (a, b));
        if body.starts_with("Mill") {
            assert_eq!(s.st.zones.graveyards[0].len(), 7);
        }
        assert!(s.st.delayed.is_empty());
    }
}

#[test]
fn scry_and_first_main_mana_use_their_own_step() {
    let mut s = setup(&change("Scry | ScryNum$ 3", true), A, 1, 10);
    show(&mut s);
    done(&mut s);
    done(&mut s);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert_eq!(s.options().len(), 3);
    let mut s = setup(
        &change("Mana | Produced$ G", true).replace("Phase$ Upkeep", "Phase$ Main1"),
        A,
        1,
        10,
    );
    show(&mut s);
    done(&mut s);
    done(&mut s);
    assert!(s.st.stack.is_empty());
    for _ in 0..12 {
        if s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
    assert!(s.st.delayed.is_empty());
}

#[test]
fn unsupported_reveals_are_rejected() {
    for (a, b) in [
        ("RevealDefined$ Self", "RevealDefined$ Card"),
        ("Hand:Show", "Hand:Show:!PlayFirst"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("OneOff$ True", "OneOff$ False"),
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ("Optional$ True", "Optional$ False"),
        ("LibraryPosition$ 0", "LibraryPosition$ -1"),
        ("DestinationZone2$ Exile", "DestinationZone2$ Graveyard"),
        ("Phase$ Upkeep", "Phase$ End of Turn"),
    ] {
        assert!(
            !forge_test_blockers(&REVEAL.replace(a, b)).is_empty(),
            "{a}"
        );
    }
}

#[test]
fn another_opening_action_can_move_the_source_without_cancelling_its_trigger() {
    let mine = "Name:Test Unlit Mine\nManaCost:no cost\nTypes:Land\nK:MayEffectFromOpeningHand:Start:!PlayFirst\n\
    SVar:Start:DB$ ChangeZone | Defined$ Self | Origin$ Hand | Destination$ Battlefield | SubAbility$ Add\n\
    SVar:Add:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Exile\n\
    SVar:Exile:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True\nOracle:Text.";
    let summon = change("Token | TokenOwner$ You | TokenScript$ test_fox", false);
    let fox =
        "Name:Test Early Fox\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:1/1\nOracle:";
    let cat = forge_test_catalog(&[mine, &summon], &[("test_fox", fox)]);
    let decks = [
        vec![cat.find("Forest").unwrap(); 2],
        vec![
            cat.find(NAME).unwrap(),
            cat.find("Test Unlit Mine").unwrap(),
        ],
    ];
    let cfg = GameConfig {
        starting_hand_size: 2,
        ..GameConfig::constructed_1v1()
    };
    let mut s = Script::new(new_game(cfg, cat, &decks, 1539).unwrap());
    s.pick("first", |_, o| *o == OptionDesc::Player { player: A });
    while s.kind() == ChoiceKind::Mulligan {
        s.pick("keep", |_, o| *o == OptionDesc::Keep);
    }
    done(&mut s);
    s.pick(
        "show witness",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==NAME),
    );
    assert_eq!(player_view(&s.st, A).revealed.len(), 1);
    s.pick(
        "begin with land",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Unlit Mine"),
    );
    assert_eq!(s.kind(), ChoiceKind::OpeningExile);
    s.respond(Response::Pick(vec![0]));
    assert!(player_view(&s.st, A).revealed.is_empty());
    assert_eq!(s.st.zones.exile.len(), 1);
    done(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(
        s.find(B, engine_core::zones::Zone::Battlefield, "Test Early Fox")
            .is_some()
    );
    assert!(s.st.delayed.is_empty());
}
