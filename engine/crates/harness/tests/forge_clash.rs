//! D-2546. CR 101.4, 701.30. See docs/rules-notes/d2546-clash.md.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, step,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CONTEST: &str = "Name:Test Debate
ManaCost:0
Types:Instant
A:SP$ Clash | WinSubAbility$ Win | OtherwiseSubAbility$ Miss | SpellDescription$ Text.
SVar:Win:DB$ GainLife | Defined$ You | LifeAmount$ 3
SVar:Miss:DB$ GainLife | Defined$ You | LifeAmount$ 1
Oracle:Text.";
const WATCH: &str = "Name:Test Scorekeeper
ManaCost:1
Types:Enchantment
T:Mode$ Clashed | ValidPlayer$ You | Won$ True | TriggerZones$ Battlefield | Execute$ Win | TriggerDescription$ Text.
SVar:Win:DB$ GainLife | Defined$ You | LifeAmount$ 5
Oracle:Text.";
const RAIDER: &str = "Name:Test Surveyor
ManaCost:2
Types:Creature Bird
PT:1/2
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Compare | TriggerDescription$ Text.
SVar:Compare:DB$ Clash | Defined$ TriggeredDefendingPlayer
T:Mode$ Clashed | ValidPlayer$ You | Won$ True | TriggerZones$ Battlefield | Execute$ Win | TriggerDescription$ Text.
SVar:Win:DB$ Draw | SubAbility$ Cast
SVar:Cast:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Optional$ True
Oracle:Text.";
const SMALL: &str = "Name:Test Small
ManaCost:2
Types:Creature Fox
PT:2/1
Oracle:Text.";
const LARGE: &str = "Name:Test Large
ManaCost:3
Types:Creature Bear
PT:3/2
Oracle:Text.";

fn scene(players: u8) -> Scenario {
    let mut s = Scenario::new(
        if players == 2 {
            GameConfig::constructed_1v1()
        } else {
            GameConfig::commander(players)
        },
        forge_test_catalog(&[CONTEST, WATCH, RAIDER, SMALL, LARGE], &[]),
        2546,
    );
    s.turn(A, Step::PrecombatMain);
    s
}

fn place(s: &mut Script, player: PlayerId, bottom: bool) {
    assert!(matches!(s.kind(), ChoiceKind::ClashBottom { .. }));
    assert_eq!(s.who(), player);
    s.pick("clash position", |_, o| {
        *o == if bottom {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn decisions_are_public_in_apnap_order_but_both_moves_wait() {
    let mut sc = scene(3);
    sc.card(B, Hand, "Test Debate");
    sc.card(A, Battlefield, "Test Scorekeeper");
    sc.card(B, Battlefield, "Test Scorekeeper");
    let a = sc.cards(A, Library, &["Forest", "Test Large"]);
    let b = sc.cards(B, Library, &["Test Large", "Test Small"]);
    sc.card(C, Library, "Test Large");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Debate").pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, B));
    assert!(player_view(&s.st, C).revealed.is_empty());
    assert_eq!(s.options().len(), 2);
    s.pick("choose an opponent", |_, o| {
        *o == OptionDesc::Player { player: A }
    });
    for who in [A, B, C] {
        let view = player_view(&s.st, who);
        assert_eq!(
            view.revealed.iter().map(|v| v.id).collect::<Vec<_>>(),
            vec![a[1], b[1]]
        );
    }
    let seat = engine_core::client::Seat::Spectator;
    let mut observer = knowledge::Model::new(&s.st, seat);
    for event in &s.events {
        if matches!(event, Event::Revealed { .. }) {
            observer.apply(event);
        }
    }
    observer.check_view(&s.st, &engine_core::seat_view(&s.st, seat));
    let before = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![9])).is_err());
    assert_eq!(before, s.st.state_hash());
    place(&mut s, A, true);
    assert_eq!(s.st.zones.list(Library, A), &a);
    assert_eq!(s.st.zones.list(Library, B), &b);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ClashPositionChosen {
                player: A,
                bottom: true
            }
        )),
        1
    );
    assert_eq!(player_view(&s.st, C).revealed.len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for game in [&mut s, &mut saved] {
        assert_eq!(
            game.kind(),
            ChoiceKind::ClashBottom {
                earlier_bottom: Some(true)
            }
        );
        place(game, B, true);
        assert!(player_view(&game.st, C).revealed.is_empty());
        assert_eq!(game.st.zones.list(Library, A), &[a[1], a[0]]);
        assert_eq!(game.st.zones.list(Library, B), &[b[1], b[0]]);
        assert_eq!(game.st.player(B).life, 41);
        assert_eq!(game.st.stack.len(), 1);
        assert_eq!(game.st.stack[0].controller, A);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 45);
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Clashed {
                player: B,
                opponent: A,
                winner: Some(A)
            }
        )),
        1
    );
}

#[test]
fn equal_values_and_two_empty_libraries_tie_but_a_lone_land_wins() {
    for (mine, theirs, winner) in [
        (None, None, None),
        (Some("Forest"), None, Some(A)),
        (None, Some("Forest"), Some(B)),
        (Some("Test Large"), Some("Test Large"), None),
        (Some("Test Large"), Some("Test Small"), Some(A)),
    ] {
        let mut sc = scene(2);
        sc.card(A, Hand, "Test Debate");
        for (player, name) in [(A, mine), (B, theirs)] {
            if let Some(name) = name {
                sc.card(player, Library, name);
            }
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Debate").pass_all();
        for (player, name) in [(A, mine), (B, theirs)] {
            if name.is_some() {
                place(&mut s, player, false);
            }
        }
        assert_eq!(
            s.count(|e| matches!(e,Event::Clashed {winner:w,..} if *w==winner)),
            1
        );
        assert_eq!(s.st.player(A).life, if winner == Some(A) { 23 } else { 21 });
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. } | Event::Scried { .. })),
            0
        );
    }
}

#[test]
fn defending_player_is_fixed_then_the_winner_can_cast_the_new_draw() {
    let mut sc = scene(3);
    sc.turn(A, Step::BeginningOfCombat);
    let raider = sc.card(A, Battlefield, "Test Surveyor");
    sc.card(A, Hand, "Test Large");
    sc.cards(A, Library, &["Forest", "Test Small"]);
    sc.card(B, Library, "Test Large");
    sc.card(C, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: raider,
                defender: C,
            }
        })
        .pass_all();
    assert_eq!(
        (s.kind(), s.who()),
        (
            ChoiceKind::ClashBottom {
                earlier_bottom: None
            },
            A
        )
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        place(game, A, false);
        place(game, C, true);
        assert_eq!(game.st.stack.len(), 1);
        assert!(game.find(A, Hand, "Test Small").is_none());
        game.pass_all();
        assert!(matches!(
            game.kind(),
            ChoiceKind::PlayNow { free: true, .. }
        ));
        let big = game.find(A, Hand, "Test Large").unwrap();
        let card = game.find(A, Hand, "Test Small").unwrap();
        assert!(!game.options().contains(&OptionDesc::Card { card: big }));
        game.pick("cast the new draw", |_, o| *o == OptionDesc::Card { card });
        game.pass_all();
        assert!(game.find(A, Battlefield, "Test Small").is_some());
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn unsupported_participants_and_conditions_are_rejected() {
    for script in [
        CONTEST.replace("SP$ Clash", "SP$ Clash | Defined$ Player"),
        CONTEST.replace("SP$ Clash", "SP$ Clash | Defined$ TriggeredDefendingPlayer"),
        CONTEST.replace("SP$ Clash", "SP$ Clash | RememberClasher$ True"),
        WATCH.replace("Won$ True", "Won$ False"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

#[test]
fn branch_target_is_chosen_on_cast_and_is_not_the_clash_opponent() {
    const SPELL: &str = "Name:Test Contest
ManaCost:0
Types:Instant
A:SP$ Clash | ValidTgts$ Creature | WinSubAbility$ Win | SpellDescription$ Text.
SVar:Win:DB$ Tap | Defined$ Targeted
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, SMALL, LARGE], &[]),
        2546,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Contest");
    let target = sc.card(B, Battlefield, "Test Small");
    sc.card(A, Library, "Test Small");
    sc.card(B, Library, "Test Large");
    sc.card(C, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Contest").target_object(target).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    s.pick("clash with third player", |_, o| {
        *o == OptionDesc::Player { player: C }
    });
    place(&mut s, A, false);
    place(&mut s, C, false);
    assert!(s.st.object(target).tapped);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Clashed {
                player: A,
                opponent: C,
                winner: Some(A)
            }
        )),
        1
    );
}
