//! D-2330. See docs/rules-notes/d2330-random-opposing-permanent.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{ActionResult, GameAction, execute},
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const ENGINE:&str="Name:Test Cannon
ManaCost:0
Types:Artifact Creature Construct
PT:3/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gather | TriggerDescription$ Text.
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Gather | Secondary$ True | TriggerDescription$ Text.
SVar:Gather:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Nominate | SubAbility$ Select
SVar:Nominate:DB$ ChooseCard | Choices$ Permanent.nonLand+ControlledBy Remembered | Mandatory$ True | RememberChosen$ True
SVar:Select:DB$ ChooseCard | AtRandom$ True | Choices$ Card.IsRemembered+withoutIndestructible | Reveal$ True | SubAbility$ Break
SVar:Break:DB$ Destroy | Defined$ ChosenCard | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
Oracle:Text.";
const VEIL: &str = "Name:Test Veil\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Text.";
const ROCK: &str = "Name:Test Rock\nManaCost:1\nTypes:Artifact\nK:Indestructible\nOracle:Text.";
const KILL: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[ENGINE, VEIL, ROCK, KILL], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Island");
    }
    sc.cards(A, Hand, &["Test Cannon", "Test Fall"]);
    sc.card(A, Battlefield, "Test Veil");
    sc
}
fn game(seed: u64, shields: bool) -> (Script, [ObjectId; 4]) {
    let mut sc = scene(seed);
    let ids = [
        sc.card(B, Battlefield, "Test Veil"),
        sc.card(B, Battlefield, "Test Rock"),
        sc.card(C, Battlefield, "Test Veil"),
        sc.card(C, Battlefield, "Test Rock"),
    ];
    if shields {
        for id in [ids[0], ids[2]] {
            sc.counters(id, CounterKind::SHIELD, 1);
        }
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Cannon").pass_all().pass_all();
    (s, ids)
}

fn choose(s: &mut Script, opponent: PlayerId, id: ObjectId) {
    assert_eq!(
        (s.kind(), s.who()),
        (ChoiceKind::NominateForDestruction { opponent }, A)
    );
    assert_eq!(s.options().len(), 2);
    s.pick("nominate", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn select_only_from_the_destructible_nominees_and_keep_the_group_public_across_reload() {
    let (mut s, [_, rock, fox, _]) = game(1, false);
    let mut spectator = EventView::new(&s.st, Seat::Spectator);
    let mark = s.events.len();
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    choose(&mut s, B, rock);
    for p in [A, B, C, D] {
        let v = player_view(&s.st, p);
        assert_eq!(v.public_choices, [(A, vec![rock])]);
        assert_eq!(v.decision.is_some(), p == A);
    }
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let pending = s.events.len();
    for game in [&mut s, &mut replay] {
        choose(game, C, fox);
        assert!(game.st.stack.is_empty());
        assert!(!game.st.objects.contains_key(&fox));
        assert!(game.st.objects.contains_key(&rock));
        assert!(player_view(&game.st, A).public_choices.is_empty());
    }
    assert_eq!(&s.events[pending..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    let events = spectator.redact(&s.events[mark..]);
    assert!(events.contains(&Event::RandomPermanentChosen {
        player: A,
        nominees: vec![rock, fox],
        selected: Some(fox)
    }));
}

#[test]
fn an_indestructible_group_has_no_result_and_the_death_trigger_chooses_again() {
    let (mut s, [fox, b, _, c]) = game(4, false);
    choose(&mut s, B, b);
    choose(&mut s, C, c);
    assert!(s.st.stack.is_empty());
    assert!(s.events.contains(&Event::RandomPermanentChosen {
        player: A,
        nominees: vec![b, c],
        selected: None
    }));
    s.cast("Test Fall")
        .target("Test Cannon")
        .pass_all()
        .pass_all();
    choose(&mut s, B, fox);
    choose(&mut s, C, c);
    assert!(!s.st.objects.contains_key(&fox));
    assert!(s.st.objects.contains_key(&c));
    assert!(s.st.stack.is_empty());
}

#[test]
fn one_random_selection_and_one_replacement_even_when_every_nominee_has_a_shield() {
    let mut seen = [false; 2];
    for seed in 0..20 {
        let (mut s, [first, _, second, _]) = game(seed, true);
        choose(&mut s, B, first);
        let mut st = s.st.clone();
        let ActionResult::Random(i) = execute(&mut st, GameAction::Random { below: 2 }) else {
            unreachable!()
        };
        let nominees = [first, second];
        let selected = nominees[i as usize];
        choose(&mut s, C, second);
        seen[i as usize] = true;
        assert!(s.events.contains(&Event::RandomPermanentChosen {
            player: A,
            nominees: nominees.to_vec(),
            selected: Some(selected)
        }));
        for id in nominees {
            assert_eq!(
                s.st.object(id).counters_of(CounterKind::SHIELD),
                u32::from(id != selected)
            );
        }
        if seen == [true, true] {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn no_eligible_opponent_skips_the_choice_and_the_random_draw() {
    let mut s = Script::new(scene(4).build());
    s.cast("Test Cannon").pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::RandomPermanentChosen { .. })),
        0
    );
}

#[test]
fn reject_optional_nominations_wrong_controllers_and_missing_random_filter() {
    assert!(forge_test_blockers(ENGINE).is_empty());
    for bad in [
        ENGINE.replace("Mandatory$ True", "Mandatory$ False"),
        ENGINE.replace("ControlledBy Remembered", "YouCtrl"),
        ENGINE.replace("AtRandom$ True", "AtRandom$ False"),
        ENGINE.replace("+withoutIndestructible", ""),
        ENGINE.replace("Reveal$ True", "Reveal$ False"),
        ENGINE.replace("Defined$ ChosenCard", "Defined$ Remembered"),
        ENGINE.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
