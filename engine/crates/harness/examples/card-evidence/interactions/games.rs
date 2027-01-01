//! Cached-card exercises that need choices or multiple stack objects.
use super::{A, B, Scenario, Script, pay};
use card_model::{CounterKind::PlusOne, ManaType::Blue};
use engine_core::{
    ChoiceKind, Event, OptionDesc, Response,
    client::{EventView, HIDDEN, Seat},
    turn::TimeOfDay::{Day, Night},
    zones::Zone::*,
};

const BEAR: &str = "Grizzly Bears";
const DIAL: &str = "The Celestus";

fn cast(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    game
}

fn accept(game: &mut Script) {
    game.pick("accept", |_, o| *o == OptionDesc::Accept);
}

fn sunset(game: &mut Script) {
    assert_eq!(game.st.time_of_day, Some(Day));
    assert!(game.st.stack.is_empty());
    pay(game.activate(DIAL)).pass_all();
    assert_eq!(game.st.time_of_day, Some(Night));
}

pub(super) fn celestus(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, BEAR);
    let mut game = cast(s, key);
    sunset(&mut game);
    game.pass_all();
    assert_eq!(game.st.player(A).life, 41);
    assert_eq!(game.kind(), ChoiceKind::MayAbility);
    accept(&mut game);
    assert_eq!(game.kind(), ChoiceKind::Discard);
    assert_eq!(game.st.zones.list(Hand, A).len(), 2);
    game.respond(Response::Pick(vec![0]));
    assert_eq!(game.st.zones.list(Hand, A).len(), 1);
    assert_eq!(game.st.zones.list(Graveyard, A).len(), 1);
    game
}

// The untap check sees zero spells on the preceding turn. The
// designation changes before either player gets upkeep priority.
fn upkeep_at_night(mut s: Scenario, key: &str, zone: engine_core::zones::Zone) -> Script {
    s.st.time_of_day = Some(Day);
    s.card(A, zone, key);
    s.turn(A, engine_core::turn::Step::End);
    let mut game = Script::new(s.build());
    for _ in 0..10 {
        if game.st.turn.active == B {
            break;
        }
        game.pass();
    }
    assert_eq!(game.st.turn.step, engine_core::turn::Step::Upkeep);
    assert_eq!(game.st.time_of_day, Some(Night));
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    game
}

pub(super) fn phoenix(mut s: Scenario, key: &str) -> Script {
    s.cards(A, Battlefield, &["Mountain", "Island"]);
    let mut game = upkeep_at_night(s, key, Graveyard);
    assert_eq!(game.who(), A);
    assert_eq!(game.kind(), ChoiceKind::PayUnlessCost);
    accept(&mut game);
    pay(&mut game);
    let bird = game.find(A, Battlefield, key).unwrap();
    assert!(game.st.object(bird).tapped);
    assert!(game.find(A, Graveyard, key).is_none());
    game
}

pub(super) fn vandal(s: Scenario, key: &str) -> Script {
    let game = upkeep_at_night(s, key, Battlefield);
    assert_eq!((game.st.player(A).life, game.st.player(B).life), (40, 39));
    game
}

pub(super) fn sage(s: Scenario, key: &str) -> Script {
    let game = upkeep_at_night(s, key, Battlefield);
    assert_eq!(game.st.zones.list(Hand, A).len(), 1);
    assert_eq!(game.st.zones.list(Library, A).len(), 7);
    game
}

pub(super) fn vow(mut s: Scenario, key: &str) -> Script {
    const LEGEND: &str = "Isamaru, Hound of Konda";
    s.card(A, Hand, key);
    s.card(A, Battlefield, "Torsten, Founder of Benalia");
    let looked = s.cards(A, Library, &[BEAR, LEGEND, "Walking Corpse", "Forest"]);
    let initial = s.build();
    let mut spectator = EventView::new(&initial, Seat::Spectator);
    let mut game = Script::new(initial);
    pay(game.cast(key).x(4)).pass_all();
    assert_eq!(game.kind(), ChoiceKind::ChooseCards);
    assert_eq!(game.options().len(), 2);
    let public = spectator.redact(&game.events);
    // The count is public. All four identities stay private until movement.
    assert!(public.contains(&Event::LookedAt {
        player: A,
        cards: vec![HIDDEN; 4],
    }));
    assert!(!public.iter().any(|e| match e {
        Event::Revealed { .. } => true,
        Event::Identified { object, .. } => looked.contains(object),
        _ => false,
    }));
    game.respond(Response::Pick(vec![0, 1]));
    assert_eq!(game.kind(), ChoiceKind::OrderGraveyard);
    game.respond(Response::Order(vec![1, 0]));
    for name in [LEGEND, "Forest"] {
        assert!(game.find(A, Battlefield, name).is_some());
    }
    for name in [BEAR, "Walking Corpse", key] {
        assert!(game.find(A, Graveyard, name).is_some());
    }
    game
}

fn reveal(game: &Script, n: usize) {
    assert_eq!(
        game.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==n)),
        1
    );
    assert_eq!(game.kind(), ChoiceKind::ChooseCards);
}

pub(super) fn hit_it(s: Scenario, key: &str) -> Script {
    let mut game = cast(s, key);
    game.pass_all();
    reveal(&game, 5);
    game.respond(Response::Pick(vec![1]));
    assert_eq!(game.kind(), ChoiceKind::OrderGraveyard);
    game.respond(Response::Order(vec![2, 0, 1, 3]));
    let land = game.find(A, Battlefield, "Forest").unwrap();
    assert!(game.st.object(land).tapped);
    assert_eq!(game.st.zones.list(Graveyard, A).len(), 4);
    game
}

pub(super) fn torsten(mut s: Scenario, key: &str) -> Script {
    let bear = s.card(A, Library, BEAR);
    let mut game = cast(s, key);
    game.pass_all();
    reveal(&game, 7);
    let i = game
        .options()
        .iter()
        .position(|o| *o == OptionDesc::Card { card: bear })
        .unwrap();
    game.respond(Response::Pick(vec![i, (i + 1) % 7]));
    assert!(game.find(A, Hand, BEAR).is_some());
    assert!(game.find(A, Hand, "Forest").is_some());
    assert_eq!(game.st.zones.list(Library, A).len(), 7);
    game
}

pub(super) fn ooze(mut s: Scenario, key: &str) -> Script {
    let rock = s.card(B, Battlefield, "Manalith");
    let bear = s.card(A, Battlefield, BEAR);
    s.counters(bear, PlusOne, 2);
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key).x(10)).pass_all();
    game.target_object(rock).target_object(bear).pass_all();
    assert!(game.find(B, Graveyard, "Manalith").is_some());
    let ooze = game.find(A, Battlefield, key).unwrap();
    assert_eq!(game.st.object(ooze).counters_of(PlusOne), 10);
    assert_eq!(game.st.object(bear).counters_of(PlusOne), 4);
    assert_eq!(game.st.zones.list(Hand, A).len(), 1);
    game
}

pub(super) fn clement(mut s: Scenario, key: &str) -> Script {
    let bear = s.card(A, Battlefield, BEAR);
    s.card(A, Battlefield, "Walking Corpse");
    let mut game = cast(s, key);
    game.target_object(bear).pass_all();
    assert!(game.find(A, Hand, BEAR).is_some());
    assert!(game.find(A, Battlefield, key).is_some());
    assert!(game.find(A, Battlefield, "Walking Corpse").is_some());
    game
}

pub(super) fn krile(mut s: Scenario, key: &str) -> Script {
    let elf = s.card(A, Graveyard, "Llanowar Elves");
    s.card(A, Graveyard, BEAR);
    s.card(A, Hand, "Shock");
    let mut game = cast(s, key);
    pay(game.cast("Shock").target_player(B))
        .target_object(elf)
        .pass_all();
    accept(&mut game);
    assert!(game.find(A, Hand, "Llanowar Elves").is_some());
    assert!(game.find(A, Graveyard, BEAR).is_some());
    assert_eq!(game.st.player(B).life, 40);
    game.pass_all();
    assert_eq!(game.st.player(B).life, 38);
    game
}

pub(super) fn partition(mut s: Scenario, key: &str) -> Script {
    const SAILOR: &str = "Spectral Sailor";
    s.card(A, Hand, key);
    let target = s.card(B, Battlefield, SAILOR);
    s.st.players[1].mana_pool.add(Blue, 3);
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(target)).pass_all();
    let id = game.find(B, Exile, SAILOR).unwrap();
    game.pass();
    assert_eq!(game.who(), B);
    game.pick(
        "cast from exile",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,alt:None,..} if *card==id),
    );
    pay(&mut game).pass_all();
    assert_eq!(game.st.player(B).mana_pool.total(), 0);
    assert!(game.find(B, Battlefield, SAILOR).is_some());
    game
}

pub(super) fn rebirth(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let bear = s.card(A, Graveyard, BEAR);
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(bear)).pass_all();
    game.pick("battlefield", |_, o| {
        matches!(o, OptionDesc::Instruction { index: 1, .. })
    });
    assert!(game.find(A, Battlefield, BEAR).is_some());
    assert_eq!(game.st.player(A).life, 43);
    game
}
