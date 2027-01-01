//! Named exercises for specific casting permissions, costs and choices.
//! Every assertion uses a cached card, including all helpers.
use super::{A, B, Scenario, Script, pay};
use card_model::ManaType::Blue;
use engine_core::{ChoiceKind, Event, OptionDesc, Response, layers::chars, zones::Zone::*};

const ROCK: &str = "Manalith";

pub(super) fn global_color(mut s: Scenario, key: &str) -> Script {
    use card_model::Color;
    s.card(A, Hand, key);
    let bear = s.card(B, Battlefield, "Grizzly Bears");
    let hand = s.card(B, Hand, "Shock");
    let other = s.card(A, Exile, ROCK);
    s.st.players[B.index()]
        .mana_pool
        .add(card_model::ManaType::Red, 1);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    game.pick("blue", |_, o| {
        *o == OptionDesc::Color { color: Color::Blue }
    });
    for id in [bear, hand, other, game.st.zones.libraries[0][0]] {
        assert!(chars(&game.st, id).colors.contains(&Color::Blue));
    }
    game.pass().cast("Shock").target_player(A);
    pay(&mut game);
    let id = game.find(B, Stack, "Shock").expect("opponent's spell");
    assert_eq!(chars(&game.st, id).colors, [Color::Blue, Color::Red]);
    game.pass_all();
    let grave = game.find(B, Graveyard, "Shock").expect("spell resolved");
    assert_eq!(chars(&game.st, grave).colors, [Color::Blue, Color::Red]);
    assert_eq!(game.st.player(A).life, 38);
    game
}

pub(super) fn life_rounds(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    for (seat, paid, price) in [
        (A, 0, 0),
        (B, 0, 2),
        (A, 0, 1),
        (B, 2, 0),
        (A, 1, 0),
        (B, 2, 0),
    ] {
        assert_eq!(game.who(), seat);
        assert_eq!(game.kind(), ChoiceKind::PayLifeForTokens { paid });
        assert!(game.st.zones.battlefield.is_empty());
        game.respond(Response::Number(price));
    }
    for (player, n) in [(A, 1), (B, 2)] {
        assert_eq!(game.st.player(player).life, 40 - n);
        assert_eq!(
            game.st
                .zones
                .battlefield
                .iter()
                .filter(|&&id| {
                    let o = game.st.object(id);
                    o.owner == player
                        && o.controller == player
                        && o.is_token
                        && chars(&game.st, id).has_subtype("Rat")
                })
                .count(),
            n as usize
        );
    }
    game
}

pub(super) fn first_turn_limit(mut s: Scenario, key: &str) -> Script {
    // Advance actual turns separately from the constructed replay
    // position. Two Islands keep the normal cost payable throughout.
    s.turn(A, engine_core::turn::Step::PrecombatMain);
    s.card(A, Hand, key);
    s.cards(A, Battlefield, &["Island"; 2]);
    let mut g = Script::new(s.build());
    for turn in 1..=4 {
        for _ in 0..110 {
            if g.st.turn.active == A
                && g.st.player(A).turns_started == turn
                && g.st.turn.step == engine_core::turn::Step::PrecombatMain
            {
                break;
            }
            g.pass();
        }
        assert_eq!(g.st.turn.active, A);
        assert_eq!(g.st.player(A).turns_started, turn);
        assert_eq!(g.st.turn.step, engine_core::turn::Step::PrecombatMain);
        assert_eq!(g.can_cast(key), turn == 4);
    }
    pay(g.cast(key)).pass_all();
    let id = g
        .find(A, Battlefield, key)
        .expect("fourth-turn cast resolved");
    assert_eq!(
        g.st.object(id)
            .counters_of(card_model::CounterKind::LOYALTY),
        3
    );
    g
}

pub(super) fn search_return_cast(mut s: Scenario, key: &str) -> Script {
    const BEAR: &str = "Grizzly Bears";
    const CORPSE: &str = "Walking Corpse";
    const PUMP: &str = "Glorious Anthem";
    s.card(A, Hand, key);
    s.cards(A, Library, &[BEAR, CORPSE, PUMP]);
    s.card(A, Exile, "Shock");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    let pick = |g: &mut Script, name: &str| {
        g.pick(
            name,
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
        );
    };
    for name in [BEAR, CORPSE, PUMP] {
        assert_eq!(game.kind(), ChoiceKind::SearchLibrary);
        pick(&mut game, name);
    }
    assert_eq!(game.who(), B);
    assert_eq!(game.options().len(), 3);
    pick(&mut game, CORPSE);
    assert!(game.find(A, Library, CORPSE).is_some());
    let mana = game.st.player(A).mana_pool;
    for name in [BEAR, PUMP] {
        assert_eq!(game.who(), A);
        assert!(matches!(
            game.kind(),
            ChoiceKind::PlayNow { free: true, .. }
        ));
        pick(&mut game, name);
        pay(&mut game);
    }
    assert_eq!(game.st.player(A).mana_pool, mana);
    assert_eq!(game.st.stack.len(), 2);
    assert!(game.find(A, Exile, key).is_some());
    assert_eq!(
        game.count(|e| matches!(e, Event::Shuffled { player: A })),
        1
    );
    game.pass_all().pass_all();
    for name in [BEAR, PUMP] {
        assert!(game.find(A, Battlefield, name).is_some());
    }
    game
}

pub(super) fn empower(mut s: Scenario, key: &str) -> Script {
    use card_model::CounterKind;
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    let token = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| game.st.object(id).is_token && chars(&game.st, id).has_subtype("Jace"))
        .expect("empowered token");
    let loyalty = |g: &Script| g.st.object(token).counters_of(CounterKind::LOYALTY);
    assert_eq!(loyalty(&game), 1);
    let mut spent = Script::new(game.st.clone());
    spent.pick("surveil with the last loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==token && !ability.granted)).pass_all();
    assert_eq!(spent.kind(), ChoiceKind::SurveilGraveyard);
    spent.respond(Response::Pick(vec![0]));
    assert_eq!(spent.kind(), ChoiceKind::Priority);
    assert_eq!(spent.st.zones.list(Graveyard, A).len(), 1);
    assert_eq!(loyalty(&spent), 0);
    assert_eq!(spent.st.object(token).zone, Battlefield);
    spent.st.check_invariants().unwrap();

    game.pick("activate granted loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==token && ability.granted)).pass_all();
    assert_eq!(loyalty(&game), 3);
    assert_eq!(game.st.player(A).life, 41);
    assert_eq!(game.st.player(B).life, 39);
    assert!(!game.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==token)));
    game
}

pub(super) fn shuffle_owned(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(A, Battlefield, ROCK);
    s.card(A, Battlefield, "Glorious Anthem");
    let stolen = s.card(B, Battlefield, "Grizzly Bears");
    s.st.objects.get_mut(&stolen).unwrap().controller = A;
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    assert!(!game.st.objects.contains_key(&stolen));
    assert_eq!(game.st.zones.battlefield.len(), 3);
    for (p, n) in [(A, 2), (B, 1)] {
        assert_eq!(
            game.count(|e| matches!(e,Event::Shuffled{player} if *player==p)),
            1
        );
        assert_eq!(
            game.count(|e| matches!(e,Event::Revealed{player,cards} if *player==p&&cards.len()==n)),
            1
        );
        assert_eq!(game.st.zones.list(Library, p).len(), 8);
        assert_eq!(
            game.st
                .zones
                .battlefield
                .iter()
                .filter(|&&id| {
                    let o = game.st.object(id);
                    o.owner == p && o.controller == p
                })
                .count(),
            n
        );
    }
    game
}

pub(super) fn lich(mut s: Scenario, key: &str) -> Script {
    const DONOR: &str = "Prodigal Sorcerer";
    let source = s.card(A, Battlefield, key);
    let card = s.card(B, Graveyard, DONOR);
    let other = s.card(A, Graveyard, DONOR);
    let mut game = Script::new(s.build());
    pay(game.activate(key).target_object(card)).pass_all();
    assert!(!game.has(|_, o| matches!(o, OptionDesc::ZoneCast { card, .. } if *card == other)));
    pay(game.pick(
        "cast the remembered card",
        |_, o| matches!(o, OptionDesc::ZoneCast { card: id, .. } if *id == card),
    ));
    assert_eq!(game.st.stack.len(), 2);
    let activate = |_: &Script, o: &OptionDesc| {
        matches!(o, OptionDesc::ActivateAbility { source: id, ability }
        if *id == source && ability.gained_from.is_some())
    };
    assert!(!game.has(activate));
    game.pass_all()
        .pick("borrow the tap ability", activate)
        .target_player(B)
        .pass_all();
    assert!(game.st.object(source).tapped);
    assert_eq!(game.st.player(B).life, 39);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    let body = game.find(B, Battlefield, DONOR).unwrap();
    assert_eq!(chars(&game.st, body).controller, A);
    assert!(!game.st.object(body).tapped);
    game
}

pub(super) fn vadrik(mut s: Scenario, key: &str) -> Script {
    let wizard = s.card(A, Battlefield, key);
    s.card(A, Battlefield, "Glorious Anthem");
    s.card(A, Hand, "Divination");
    let mut game = Script::new(s.build());
    assert_eq!(chars(&game.st, wizard).power, Some(2));
    let before = game.st.player(A).mana_pool;
    pay(game.cast("Divination")).pass_all();
    let after = game.st.player(A).mana_pool;
    assert_eq!(after.total(), before.total() - 1);
    assert_eq!(
        after.amounts[Blue.index()],
        before.amounts[Blue.index()] - 1
    );
    assert_eq!(game.st.zones.hands[A.index()].len(), 2);
    game
}

pub(super) fn defiler(mut s: Scenario, key: &str) -> Script {
    let land = s.card(B, Battlefield, "Forest");
    let artifact = s.card(B, Battlefield, ROCK);
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    assert_eq!(game.options(), [OptionDesc::Card { card: artifact }]);
    game.respond(Response::Pick(vec![0]));
    assert!(game.events.contains(&Event::RandomPermanentChosen {
        player: A,
        nominees: vec![artifact],
        selected: Some(artifact)
    }));
    assert!(game.find(B, Graveyard, ROCK).is_some());
    assert_eq!(game.find(B, Battlefield, "Forest"), Some(land));
    game
}

pub(super) fn whim(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let artifact = s.card(B, Battlefield, ROCK);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    assert_eq!(game.kind(), ChoiceKind::ChooseFriends);
    game.pick("name the active player as friend", |_, o| {
        *o == OptionDesc::Player { player: A }
    });
    assert_eq!((game.who(), game.kind()), (A, ChoiceKind::SearchLibrary));
    let land = game.find(A, Library, "Forest").unwrap();
    game.pick("fetch", |_, o| *o == OptionDesc::Card { card: land });
    let fetched = game.find(A, Battlefield, "Forest").unwrap();
    assert!(game.st.object(fetched).tapped);
    assert_eq!((game.who(), game.kind()), (B, ChoiceKind::Sacrifice));
    game.pick("give up artifact", |_, o| {
        *o == OptionDesc::Card { card: artifact }
    });
    assert!(game.find(B, Graveyard, ROCK).is_some());
    game
}

pub(super) fn frillback(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let artifact = s.card(B, Battlefield, ROCK);
    s.card(B, Graveyard, "Forest");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    pay(game.respond(Response::Number(3)));
    assert_eq!(game.kind(), ChoiceKind::ChooseModes);
    game.respond(Response::Pick(vec![2, 1, 0]))
        .target_object(artifact)
        .target_player(B);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert!(game.find(B, Exile, "Forest").is_some());
    assert!(game.find(B, Exile, ROCK).is_some());
    assert_eq!(game.st.player(A).life, 44);
    game
}

pub(super) fn hatchery(mut s: Scenario, key: &str) -> Script {
    const SLIVER: &str = "Galerider Sliver";
    s.card(A, Battlefield, key);
    s.card(A, Hand, SLIVER);
    let mut game = Script::new(s.build());
    game.cast(SLIVER);
    let before = game.st.player(A).mana_pool;
    pay(game.respond(Response::Number(2)));
    assert_eq!(
        game.st.player(A).mana_pool.amounts[Blue.index()],
        before.amounts[Blue.index()] - 3
    );
    assert_eq!(game.st.stack.len(), 2);
    game.pass_all();
    assert_eq!(game.st.stack.len(), 3);
    game.pass_all().pass_all().pass_all();
    let slivers: Vec<_> = game
        .st
        .zones
        .battlefield
        .iter()
        .filter(|&&id| game.name(id) == SLIVER)
        .collect();
    assert_eq!(slivers.len(), 3);
    assert_eq!(
        slivers
            .iter()
            .filter(|&&&id| game.st.object(id).is_token)
            .count(),
        2
    );
    game
}

pub(super) fn diary(mut s: Scenario, key: &str) -> Script {
    s.card(A, Battlefield, key);
    s.card(A, Hand, "Shock");
    let mut game = Script::new(s.build());
    pay(game.cast("Shock").target_player(B)).pass_all();
    assert_eq!(game.st.player(B).life, 40);
    assert!(game.find(A, Exile, "Shock").is_none());
    game.pass_all();
    assert_eq!(game.st.player(B).life, 38);
    assert!(game.find(A, Exile, "Shock").is_some());
    game
}

fn after_shock(mut s: Scenario, key: &str) -> Script {
    s.cards(A, Hand, &[key, "Shock"]);
    let mut game = Script::new(s.build());
    pay(game.cast("Shock").target_player(B)).pass_all();
    assert_eq!(game.st.player(B).life, 38);
    game
}

pub(super) fn load(s: Scenario, key: &str) -> Script {
    let mut game = after_shock(s, key);
    pay(game.cast(key)).pass_all();
    assert_eq!(game.st.zones.hands[A.index()].len(), 2);
    assert!(game.find(A, Graveyard, key).is_some());
    game
}

pub(super) fn needle(s: Scenario, key: &str) -> Script {
    let mut game = after_shock(s, key);
    game.cast(key);
    assert_eq!(game.options().len(), 1);
    pay(game.target_player(B)).pass_all();
    assert_eq!(game.st.player(B).life, 37);
    assert_eq!(game.st.zones.hands[A.index()].len(), 1);
    game
}

const BEAR: &str = "Grizzly Bears";

pub(super) fn kaya(mut s: Scenario, key: &str) -> Script {
    let walker = s.card(A, Battlefield, key);
    s.counters(walker, card_model::CounterKind::LOYALTY, 5);
    let bear = s.card(A, Battlefield, BEAR);
    s.card(A, Hand, "Shock");
    let mut game = Script::new(s.build());
    game.activate(key).target_object(bear).pass_all();
    assert_eq!(
        game.st
            .object(walker)
            .counters_of(card_model::CounterKind::LOYALTY),
        6
    );
    pay(game.cast("Shock").target_object(bear)).pass_all();
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert!(game.find(A, Hand, BEAR).is_some());
    let spirits: Vec<_> = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| game.st.object(id).is_token)
        .collect();
    assert_eq!(spirits.len(), 1);
    let spirit = chars(&game.st, spirits[0]);
    assert!(spirit.has_subtype("Spirit") && spirit.keywords.contains(&card_model::Keyword::Flying));
    assert_eq!((spirit.power, spirit.toughness), (Some(1), Some(1)));
    game
}

pub(super) fn fury(mut s: Scenario, key: &str) -> Script {
    use engine_core::turn::Step;
    s.turn(A, Step::BeginningOfCombat);
    let dealer = s.card(A, Battlefield, BEAR);
    let host = s.card(A, Battlefield, "Walking Corpse");
    let aura = s.card(A, Battlefield, key);
    s.tapped(host);
    s.attach(aura, dealer);
    let mut game = Script::new(s.build());
    game.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: dealer,
                defender: B,
            }
        })
        .pass_all()
        .pass_all();
    assert_eq!(game.st.player(B).life, 38);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    if game.kind() == ChoiceKind::AuraHost {
        game.pick("reattach", |_, o| *o == OptionDesc::Card { card: host });
    }
    assert!(game.find(A, Graveyard, BEAR).is_some());
    assert_eq!(game.st.object(aura).attached_to, Some(host));
    assert!(!game.st.object(host).tapped);
    game.pass_all().pass_all();
    assert_eq!(game.st.turn.step, Step::BeginningOfCombat);
    assert_eq!(game.st.turn.active, A);
    game
}

pub(super) fn clash(mut s: Scenario, key: &str) -> Script {
    s.turn(A, engine_core::turn::Step::BeginningOfCombat);
    let attacker = s.card(A, Battlefield, key);
    let revealed = s.card(A, Library, ROCK);
    let mut game = Script::new(s.build());
    game.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    for player in [A, B] {
        assert!(matches!(game.kind(), ChoiceKind::ClashBottom { .. }));
        assert_eq!(game.who(), player);
        let view = engine_core::player_view(&game.st, B);
        assert_eq!(view.revealed.len(), 2);
        assert!(view.revealed.iter().any(|v| v.id == revealed));
        game.pick("keep on top", |_, o| *o == OptionDesc::Decline);
    }
    assert!(engine_core::player_view(&game.st, B).revealed.is_empty());
    assert_eq!(
        game.count(|e| matches!(
            e,
            Event::Clashed {
                winner: Some(A),
                ..
            }
        )),
        1
    );
    assert!(game.find(A, Hand, ROCK).is_none());
    game.pass_all();
    assert!(matches!(
        game.kind(),
        ChoiceKind::PlayNow { free: true, .. }
    ));
    let card = game.find(A, Hand, ROCK).unwrap();
    game.pick("cast the drawn artifact", |_, o| {
        *o == OptionDesc::Card { card }
    });
    game.pass_all();
    assert!(game.find(A, Battlefield, ROCK).is_some());
    game
}

pub(super) fn wave(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let own = s.card(A, Battlefield, BEAR);
    s.card(B, Battlefield, BEAR);
    let mut game = Script::new(s.build());
    pay(game.cast(key).x(3)).pass_all();
    assert_eq!(game.kind(), ChoiceKind::PayLifeToKeep { life: 3 });
    game.pick("keep", |_, o| *o == OptionDesc::Card { card: own });
    assert_eq!(game.who(), B);
    game.respond(Response::Pick(Vec::new()));
    assert_eq!(game.find(A, Battlefield, BEAR), Some(own));
    assert!(game.find(B, Graveyard, BEAR).is_some());
    assert_eq!((game.st.player(A).life, game.st.player(B).life), (37, 40));
    game
}

pub(super) fn valki(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(B, Hand, BEAR);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    let id = game.find(A, Battlefield, key).unwrap();
    assert!(game.find(B, Exile, BEAR).is_some());
    pay(game.activate(key).x(2)).pass_all();
    let copy = chars(&game.st, id);
    assert_eq!(copy.name, BEAR);
    assert_eq!((copy.power, copy.toughness), (Some(2), Some(2)));
    game
}

pub(super) fn gambit(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let target = s.card(B, Battlefield, BEAR);
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(target)).pass_all();
    // Same seed, two calls. Only one player choice can win the flip.
    assert_eq!(game.kind(), ChoiceKind::CallCoin);
    let mut other = Script::new(game.st.clone());
    game.pick("call heads", |_, o| *o == OptionDesc::Heads);
    other.pick("call tails", |_, o| *o == OptionDesc::Tails);
    let (mut game, lost) = if game.kind() == ChoiceKind::Priority {
        (other, game)
    } else {
        (game, other)
    };
    assert!(lost.st.stack.is_empty());
    assert_eq!(lost.st.object(target).damage_marked, 0);
    assert_eq!(lost.st.player(B).life, 40);
    lost.st.check_invariants().unwrap();
    assert_eq!(
        game.kind(),
        ChoiceKind::ContinueFlipping {
            wins: 1,
            rewards: 3
        }
    );
    game.pick("stop", |_, o| *o == OptionDesc::Decline);
    assert!(game.find(B, Graveyard, BEAR).is_some());
    assert_eq!(game.st.player(B).life, 40);
    assert!(game.st.zones.hands[A.index()].is_empty());
    game
}

pub(super) fn retribution(mut s: Scenario, key: &str) -> Script {
    use card_model::CounterKind::PlusOne;
    s.card(A, Battlefield, key);
    let a = s.card(A, Battlefield, BEAR);
    let b = s.card(A, Battlefield, "Walking Corpse");
    s.counters(a, PlusOne, 2);
    s.counters(b, PlusOne, 2);
    let target = s.card(B, Battlefield, BEAR);
    let mut game = Script::new(s.build());
    pay(game.activate(key).x(2).target_object(target));
    assert_eq!(game.kind(), ChoiceKind::RemoveCounters);
    game.respond(Response::Allocate(vec![1, 1]));
    assert_eq!(game.st.object(a).counters_of(PlusOne), 1);
    assert_eq!(game.st.object(b).counters_of(PlusOne), 1);
    assert_eq!(chars(&game.st, target).toughness, Some(2));
    game.pass_all();
    assert!(game.find(B, Graveyard, BEAR).is_some());
    game
}

pub(super) fn craft(mut s: Scenario, key: &str) -> Script {
    const BACK: &str = "Locus of Enlightenment";
    const DONOR: &str = "Prodigal Sorcerer";
    s.card(A, Battlefield, key);
    s.card(A, Battlefield, ROCK);
    s.cards(A, Graveyard, &[DONOR; 4]);
    s.card(A, Graveyard, "Forest");
    let mut game = Script::new(s.build());
    // The front also has a mana ability. Choose the craft activation.
    pay(game.activate(key));
    assert_eq!(game.kind(), ChoiceKind::CraftMaterials);
    assert_eq!(
        game.decision().prim,
        engine_core::Primitive::PickN { min: 4, max: 5 }
    );
    game.respond(Response::Pick(vec![0, 1, 2, 3, 4])).pass_all();
    let array = game.find(A, Battlefield, BACK).unwrap();
    let grants: std::collections::BTreeSet<_> = chars(&game.st, array)
        .abilities
        .iter()
        .filter_map(|a| a.gained_from)
        .collect();
    assert_eq!(grants.len(), 5);
    assert_eq!(game.st.zones.exile.len(), 5);
    game.activate(BACK).target_player(B).pass_all();
    assert!(matches!(game.kind(), ChoiceKind::NewTarget { .. }));
    game.target_player(A).pass_all().pass_all();
    assert_eq!((game.st.player(A).life, game.st.player(B).life), (39, 39));
    assert!(game.st.object(array).tapped);
    game
}

pub(super) fn badge(mut s: Scenario, key: &str) -> Script {
    let gear = s.card(A, Battlefield, key);
    let bear = s.card(A, Battlefield, "Grizzly Bears");
    let corpse = s.card(A, Battlefield, "Walking Corpse");
    let mut game = Script::new(s.build());
    for (host, name, kind) in [
        (bear, "Walking Corpse", "Snake"),
        (corpse, "Grizzly Bears", "Fox"),
    ] {
        pay(game.activate(key).target_object(host)).pass_all();
        game.pick(
            "creature name",
            |_, o| matches!(o, OptionDesc::CardName{ name:n } if n == name),
        )
        .pick(
            "independent creature type",
            |_, o| matches!(o, OptionDesc::CreatureType{ name:t } if t.name() == kind),
        );
        let c = chars(&game.st, host);
        assert_eq!(game.st.object(gear).attached_to, Some(host));
        assert_eq!(c.name, name);
        assert!(c.has_subtype(kind) && !c.has_subtype("Bear") && !c.has_subtype("Zombie"));
        assert!(c.abilities.iter().any(|&a| matches!(
            game.st.catalog.ability(a),
            card_model::AbilityDef::Triggered {
                when: card_model::Trigger::Ward,
                ..
            }
        )));
    }
    let restored = chars(&game.st, bear);
    assert_eq!(restored.name, "Grizzly Bears");
    assert!(restored.has_subtype("Bear") && !restored.has_subtype("Snake"));
    game
}

/// Use a real sheet from the supplied library. Count the letters
/// separately from the engine and pick a slot with enough vowels
/// to distinguish choosing one card and ordering the rest.
fn sticker(mut s: Scenario, key: &str) -> (Script, engine_core::ObjectId, u32, u32) {
    use card_model::ManaType::Red;
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    let id = game.find(A, Battlefield, key).unwrap();
    assert_eq!(game.st.stack.len(), 1);
    let mana = game.st.player(A).mana_pool.amounts[Red.index()];
    game.pass_all();
    assert_eq!(game.kind(), ChoiceKind::ChooseNameSticker { object: id });
    let (idx, n, slot, word) = game
        .options()
        .iter()
        .enumerate()
        .filter_map(|(idx, o)| {
            let OptionDesc::NameSticker { word, id } = o else {
                return None;
            };
            let vowels: std::collections::BTreeSet<_> = word
                .to_uppercase()
                .chars()
                .filter(|c| "AEIOUY".contains(*c))
                .collect();
            Some((idx, vowels.len() as u32, *id, word.clone()))
        })
        .max_by_key(|x| x.1)
        .unwrap();
    assert!(n >= 3);
    game.respond(Response::Pick(vec![idx]));
    assert_eq!(
        game.kind(),
        ChoiceKind::ChooseStickerPosition {
            object: id,
            id: slot
        }
    );
    game.respond(Response::Pick(vec![0]));
    assert!(chars(&game.st, id).name.starts_with(&word));
    assert_eq!(game.st.object(id).name_stickers[0].id, slot);
    assert_eq!(engine_core::stickers::available(&game.st, A).len(), 8);
    (game, id, n, mana)
}

pub(super) fn sticker_mana(s: Scenario, key: &str) -> Script {
    let (game, _, n, before) = sticker(s, key);
    assert_eq!(
        game.st.player(A).mana_pool.amounts[card_model::ManaType::Red.index()],
        before + n
    );
    game
}
pub(super) fn sticker_life(s: Scenario, key: &str) -> Script {
    let (game, _, n, _) = sticker(s, key);
    assert_eq!(game.st.player(A).life, 40 + n as i32);
    game
}
pub(super) fn sticker_counters(s: Scenario, key: &str) -> Script {
    let (game, id, n, _) = sticker(s, key);
    assert_eq!(
        game.st
            .object(id)
            .counters_of(card_model::CounterKind::PlusOne),
        n
    );
    game
}
pub(super) fn sticker_look(s: Scenario, key: &str) -> Script {
    let (mut game, _, n, _) = sticker(s, key);
    assert_eq!(game.options().len(), n as usize);
    game.respond(Response::Pick(vec![0]));
    assert_eq!(game.kind(), ChoiceKind::OrderBottom);
    game.respond(Response::Order((0..n as usize - 1).rev().collect()));
    assert_eq!(game.st.zones.hands[A.index()].len(), 1);
    assert_eq!(game.st.zones.libraries[A.index()].len(), 7);
    game
}

/// D-2448. CR 608.2e, 614.16. Both replacements belong to the
/// player who controls the enchantment, including the later counters.
pub(super) fn power_tokens(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(A, Battlefield, "Doubling Season");
    s.card(A, Battlefield, "Grizzly Bears");
    s.card(B, Battlefield, "Centaur Courser");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    for (p, number, counters) in [(A, 2, 4), (B, 1, 3)] {
        let tokens: Vec<_> = game
            .st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let o = game.st.object(id);
                o.is_token && o.owner == p
            })
            .collect();
        assert_eq!(tokens.len(), number);
        for id in tokens {
            let c = chars(&game.st, id);
            assert!(c.has_subtype("Fractal"));
            assert_eq!(
                game.st
                    .object(id)
                    .counters_of(card_model::CounterKind::PlusOne),
                counters
            );
        }
    }
    game
}

pub(super) fn loyalty_aura(mut s: Scenario, key: &str) -> Script {
    let host = s.card(A, Battlefield, "Karn Liberated");
    s.counters(host, card_model::CounterKind::LOYALTY, 8);
    s.card(A, Hand, key);
    s.card(A, Graveyard, BEAR);
    s.card(B, Graveyard, "Walking Corpse");
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(host)).pass_all();
    game.pick("granted loyalty", |_, o| {
        matches!(o,
            OptionDesc::ActivateAbility { source, ability } if *source==host && ability.granted
        )
    })
    .pass_all();
    assert!(game.find(A, Graveyard, "Karn Liberated").is_some());
    assert!(game.find(A, Graveyard, key).is_some());
    assert!(game.find(A, Battlefield, BEAR).is_some());
    let returned = game.find(B, Battlefield, "Walking Corpse").unwrap();
    assert_eq!(chars(&game.st, returned).controller, A);
    game
}

pub(super) fn restart(mut s: Scenario, key: &str) -> Script {
    use engine_core::turn::Step;
    let leader = "Isamaru, Hound of Konda";
    let commander = s.commander(B, Battlefield, leader);
    s.commander_damage(A, commander, 18);
    s.life(A, 3);
    let source = s.card(A, Battlefield, key);
    s.counters(source, card_model::CounterKind::LOYALTY, 17);
    let mut game = Script::new(s.build());
    game.pick("exile a permanent",|_,o| matches!(o,OptionDesc::ActivateAbility{source:id,ability} if *id==source&&ability.index==2))
        .target_object(commander).pass_all();
    assert_eq!(game.kind(), ChoiceKind::CommanderToCommandZone);
    game.pick("leave in exile", |_, o| *o == OptionDesc::Decline);
    for _ in 0..100 {
        if game.st.turn.active == A
            && game.st.turn.turn_number > 1
            && game.st.turn.step == Step::PrecombatMain
        {
            break;
        }
        match game.kind() {
            ChoiceKind::Priority => game.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                game.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    game.pick("restart",|s,o| matches!(o,OptionDesc::ActivateAbility{source:id,ability} if *id==source&&s.st.catalog.ability(*ability).restarts_game()));
    assert!(game.find(A, Graveyard, key).is_some());
    game.pass_all();
    for player in [A, B] {
        assert_eq!((game.kind(), game.who()), (ChoiceKind::Mulligan, player));
        assert!(game.find(B, Exile, leader).is_some());
        game.pick("keep", |_, o| *o == OptionDesc::Keep);
    }
    assert_eq!(
        (game.st.turn.turn_number, game.st.turn.step),
        (1, Step::Upkeep)
    );
    assert_eq!(game.st.player(A).life, 40);
    assert!(game.st.player(A).commander_damage.is_empty());
    assert_eq!(game.st.player(A).mana_pool.total(), 0);
    let id = game.find(B, Battlefield, leader).unwrap();
    assert_eq!(chars(&game.st, id).controller, A);
    assert!(game.st.is_commander(id));
    assert!(!game.st.object(id).summoning_sick);
    game
}

pub(super) fn goad_and_grow(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(A, Battlefield, "Doubling Season");
    let bear = s.card(B, Battlefield, "Grizzly Bears");
    let mut game = Script::new(s.build());
    pay(game.cast(key))
        .pass_all()
        .target_object(bear)
        .pass_all();
    let source = game.find(A, Battlefield, key).unwrap();
    assert_eq!(game.st.object(bear).goaded, [A]);
    assert_eq!(
        game.st
            .object(source)
            .counters_of(card_model::CounterKind::PlusOne),
        4
    );
    game
}

pub(super) fn damage_and_play(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(A, Library, ROCK);
    let source = s.card(A, Battlefield, "Centaur Courser");
    s.card(A, Battlefield, "Grizzly Bears");
    s.card(B, Battlefield, "Walking Corpse");
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(source)).pass_all();
    assert!(game.find(A, Graveyard, "Grizzly Bears").is_some());
    assert!(game.find(B, Graveyard, "Walking Corpse").is_some());
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert!(game.find(A, Exile, ROCK).is_some());
    pay(game.cast(ROCK)).pass_all();
    assert!(game.find(A, Battlefield, ROCK).is_some());
    game
}

pub(super) fn graveyard_knights(mut s: Scenario, key: &str) -> Script {
    // Two casts of the legend, one other Knight and a removal spell.
    s.st.players[A.index()]
        .mana_pool
        .add(card_model::ManaType::Black, 4);
    let hand = s.card(A, Hand, key);
    let lord = s.card(A, Graveyard, key);
    let knight = s.card(A, Graveyard, "Black Knight");
    s.card(A, Hand, "Murder");
    let mut game = Script::new(s.build());
    let cast = |id| move |_: &Script, option: &OptionDesc| matches!(option, OptionDesc::CastSpell { card } | OptionDesc::ZoneCast { card, .. } if *card == id);
    assert!(!game.has(cast(hand)));
    assert!(!game.has(cast(knight)));
    pay(game.pick("cast from the graveyard", cast(lord))).pass_all();
    let leader = game.find(A, Battlefield, key).unwrap();
    pay(game.pick("cast a Knight", cast(knight))).pass_all();
    assert!(game.find(A, Battlefield, "Black Knight").is_some());
    pay(game.cast("Murder").target_object(leader))
        .pass_all()
        .pass_all();
    assert_eq!(game.st.player(A).life, 38);
    let again = game.find(A, Graveyard, key).unwrap();
    assert!(!game.has(cast(hand)));
    pay(game.pick("cast the returned card", cast(again))).pass_all();
    assert!(game.find(A, Battlefield, key).is_some());
    game
}

pub(super) fn double_stakes(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_player(B)).pass_all();
    for (next, response) in [(2, 0), (4, 1)] {
        assert_eq!(game.kind(), ChoiceKind::CallCoin);
        assert_eq!(game.who(), A);
        let before = game.st.player(A).life;
        game.respond(Response::Pick(vec![0]));
        let swing = game.st.player(A).life - before;
        assert_eq!(swing.unsigned_abs(), next / 2);
        assert_eq!(game.st.player(A).life + game.st.player(B).life, 80);
        assert_eq!(game.who(), if swing > 0 { A } else { B });
        assert_eq!(game.kind(), ChoiceKind::DoubleStakes { next });
        game.respond(Response::Pick(vec![response]));
    }
    assert_eq!(game.count(|e| matches!(e, Event::CoinFlipped { .. })), 2);
    game
}

pub(super) fn verdict(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let ours = s.card(A, Battlefield, BEAR);
    s.card(B, Battlefield, BEAR);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    for (voter, player) in [(A, B), (B, A)] {
        assert_eq!(game.count(|e| matches!(e, Event::Voted { .. })), 0);
        assert_eq!(game.who(), voter);
        game.pick("other player", |_, o| *o == OptionDesc::Player { player });
    }
    assert_eq!(game.count(|e| matches!(e, Event::Voted { .. })), 2);
    assert_eq!(game.st.player(B).life, 38);
    assert_eq!(game.st.object(ours).damage_marked, 0);
    assert!(game.find(B, Graveyard, BEAR).is_some());
    assert_eq!(game.st.zones.list(Hand, A).len(), 1);
    game
}

pub(super) fn split_vote(mut s: Scenario, key: &str) -> Script {
    use engine_core::decision::VoteWord::{Denial, Duplication};
    s.card(A, Hand, "Shock");
    s.card(B, Hand, key);
    s.st.players[B.index()].mana_pool.add(Blue, 2);
    let mut game = Script::new(s.build());
    pay(game.cast("Shock").target_player(B)).pass();
    pay(game.cast(key).target("Shock")).pass_all();
    for (voter, word) in [(B, Duplication), (A, Denial)] {
        assert_eq!(game.who(), voter);
        game.pick("vote", |_, o| *o == OptionDesc::Vote { word });
    }
    assert_eq!(game.who(), B);
    game.target_player(A).pass_all();
    assert_eq!((game.st.player(A).life, game.st.player(B).life), (38, 40));
    game.pass_all();
    assert_eq!(game.st.player(B).life, 38);
    game
}

pub(super) fn library_group(mut s: Scenario, key: &str) -> Script {
    let source = s.card(A, Battlefield, key);
    s.counters(source, card_model::CounterKind::LOYALTY, 8);
    let bear = s.card(A, Library, BEAR);
    let rock = s.card(B, Library, ROCK);
    let mut game = Script::new(s.build());
    game.pick("search each library",|_,o|matches!(o,OptionDesc::ActivateAbility{source:id,ability} if *id==source && ability.index==3)).pass_all();
    assert!(game.find(A, Graveyard, key).is_some());
    assert_eq!(game.kind(), ChoiceKind::SearchLibrary);
    let view = engine_core::player_view(&game.st, A);
    for id in [bear, rock] {
        assert!(view.revealed.iter().any(|o| o.id == id));
    }
    assert!(engine_core::player_view(&game.st, B).revealed.is_empty());
    game.pick("own find", |_, o| *o == OptionDesc::Card { card: bear });
    assert!(game.st.zones.exile.is_empty());
    game.pick("other find", |_, o| *o == OptionDesc::Card { card: rock });
    assert_eq!(game.count(|e| matches!(e, Event::Shuffled { .. })), 2);
    for name in [ROCK, BEAR] {
        assert!(matches!(
            game.kind(),
            ChoiceKind::PlayNow { free: true, .. }
        ));
        pay(game.pick(
            "cast",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
        ));
    }
    assert_eq!(game.st.stack.len(), 2);
    assert!(game.st.stack.iter().all(|o| o.controller == A));
    game.pass_all().pass_all();
    let taken = game.find(B, Battlefield, ROCK).unwrap();
    assert_eq!(chars(&game.st, taken).controller, A);
    assert!(game.find(A, Battlefield, BEAR).is_some());
    game
}

pub(super) fn split_on_entry(mut s: Scenario, key: &str) -> Script {
    let bear = s.card(A, Library, BEAR);
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    let count = game.options().len();
    assert_eq!((game.who(), game.kind()), (B, ChoiceKind::SeparatePiles));
    assert_eq!(count, 5);
    game.pick("one card pile", |_, o| {
        *o == OptionDesc::Card { card: bear }
    });
    assert_eq!((game.who(), game.kind()), (A, ChoiceKind::TakePile));
    game.respond(Response::Pick(vec![0])).keep_graveyard_order();
    assert!(game.find(A, Hand, BEAR).is_some());
    assert_eq!(game.st.zones.list(Graveyard, A).len(), 4);
    game
}

pub(super) fn protect_host(mut s: Scenario, key: &str) -> Script {
    let bear = s.card(A, Battlefield, BEAR);
    s.card(A, Hand, key);
    s.card(B, Hand, "Shock");
    s.st.players[B.index()]
        .mana_pool
        .add(card_model::ManaType::Red, 1);
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(bear)).pass_all().pass();
    pay(game.cast("Shock").target_object(bear)).pass_all();
    assert!(game.find(A, Graveyard, key).is_some());
    assert_eq!(game.find(A, Battlefield, BEAR), Some(bear));
    assert_eq!(game.st.object(bear).damage_marked, 0);
    game
}

pub(super) fn attach_when_attacking(mut s: Scenario, key: &str) -> Script {
    s.turn(A, engine_core::turn::Step::BeginningOfCombat);
    let flyer = s.card(A, Battlefield, key);
    let bear = s.card(B, Battlefield, BEAR);
    let mut game = Script::new(s.build());
    game.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: flyer,
            defender: B,
        }
    });
    game.target_object(bear).pass_all();
    assert!(game.st.zones.battlefield.iter().any(|&id| {
        let aura = game.st.object(id);
        aura.is_token && aura.attached_to == Some(bear) && chars(&game.st, id).controller == A
    }));
    for _ in 0..50 {
        match game.kind() {
            ChoiceKind::DeclareAttackers => break,
            ChoiceKind::Priority => game.pass(),
            ChoiceKind::DeclareBlockers => game.respond(Response::Pick(vec![])),
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_eq!((game.kind(), game.who()), (ChoiceKind::DeclareAttackers, B));
    let before = game.st.player(B).life;
    game.pick("attack the Aura controller", |_, o| {
        *o == OptionDesc::Attack {
            attacker: bear,
            defender: A,
        }
    })
    .pass_all();
    assert_eq!(game.st.player(B).life, before - 2);
    assert_eq!(chars(&game.st, bear).power, Some(2));
    game
}

pub(super) fn choose_last_chapter(mut s: Scenario, key: &str) -> Script {
    use card_model::CounterKind;
    let saga = "The Birth of Meletis";
    s.card(A, Battlefield, key);
    s.card(A, Hand, saga);
    let mut game = Script::new(s.build());
    pay(game.cast(saga)).pass_all();
    assert!(matches!(game.kind(), ChoiceKind::AsEnters { .. }));
    game.pick("third chapter", |_, o| {
        *o == OptionDesc::ChosenNumber { value: 3 }
    });
    let id = game.find(A, Battlefield, saga).unwrap();
    assert_eq!(game.st.object(id).counters_of(CounterKind::LORE), 3);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert_eq!(game.st.player(A).life, 42);
    assert!(game.find(A, Graveyard, saga).is_some());
    game
}

pub(super) fn take_revealed_creature(mut s: Scenario, key: &str) -> Script {
    let aura = s.card(A, Battlefield, key);
    s.attach_to_player(aura, B);
    s.turn(A, engine_core::turn::Step::End);
    s.cards(B, Library, &["Grizzly Bears", ROCK, "Shock"]);
    let mut game = Script::new(s.build());
    game.pass_all().pass_all();
    assert_eq!((game.who(), game.kind()), (B, ChoiceKind::OrderGraveyard));
    let bear = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| game.name(id) == "Grizzly Bears")
        .unwrap();
    assert_eq!(game.st.object(bear).owner, B);
    assert_eq!(chars(&game.st, bear).controller, A);
    assert!(!game.st.object(bear).tapped);
    game.respond(Response::Order(vec![1, 0]));
    assert!(game.find(B, Graveyard, ROCK).is_some());
    assert!(game.find(B, Graveyard, "Shock").is_some());
    assert_eq!(game.st.zones.libraries[B.index()].len(), 8);
    game
}

pub(super) fn move_curse(mut s: Scenario, key: &str) -> Script {
    s.card(A, Battlefield, key);
    let aura = s.card(A, Battlefield, "Curse of Unbinding");
    s.attach_to_player(aura, A);
    let stamp = s.st.object(aura).timestamp;
    let mut game = Script::new(s.build());
    game.pass_all().target_player(B).pass_all();
    assert_eq!(
        (game.who(), game.kind()),
        (A, ChoiceKind::ChoosePlayerAuras { player: B })
    );
    game.pick("move the Curse", |_, opt| {
        *opt == OptionDesc::Card { card: aura }
    });
    assert_eq!(game.st.object(aura).attached_player, Some(B));
    assert!(game.st.object(aura).timestamp > stamp);
    assert_eq!(chars(&game.st, aura).controller, A);
    game
}

pub(super) fn prepare_from_hand(mut s: Scenario, key: &str) -> Script {
    let mage = s.card(A, Battlefield, key);
    s.card(A, Hand, "Braingeyser");
    let mut game = Script::new(s.build());
    pay(game.cast("Braingeyser").x(3).target_player(A));
    assert_eq!(game.st.stack.len(), 2);
    game.pass_all();
    let copy = game.st.prepared[&mage].unwrap();
    assert!(game.st.object(copy).spell_copy);
    assert_eq!(game.name(copy), "Braingeyser");
    game.pass_all();
    assert_eq!(game.st.zones.hands[A.index()].len(), 3);
    pay(game.cast("Braingeyser").x(3).target_player(B));
    assert!(!game.st.prepared.contains_key(&mage));
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert_eq!(game.st.zones.hands[B.index()].len(), 3);
    game
}

pub(super) fn empty_upkeep(mut s: Scenario, key: &str) -> Script {
    s.turn(A, engine_core::turn::Step::End);
    s.card(A, Battlefield, key);
    s.card(A, Hand, ROCK);
    let mut game = Script::new(s.build());
    game.pass_all().pass_all();
    assert_eq!(game.st.turn.active, B);
    assert_eq!(game.st.turn.step, engine_core::turn::Step::Upkeep);
    assert_eq!(game.st.zones.hands[A.index()].len(), 2);
    assert!(game.st.zones.hands[B.index()].is_empty());
    assert_eq!(game.st.player(A).life, 39);
    game
}

pub(super) fn hand_after_draw(mut s: Scenario, key: &str) -> Script {
    s.turn(B, engine_core::turn::Step::PostcombatMain);
    s.card(A, Battlefield, key);
    s.cards(B, Hand, &["Forest", ROCK, "Shock"]);
    let mut game = Script::new(s.build());
    game.pass_all().pass_all();
    assert_eq!(game.st.zones.hands[B.index()].len(), 4);
    assert_eq!(game.st.player(B).life, 38);
    game
}

pub(super) fn furnace_return(mut s: Scenario, key: &str) -> Script {
    use engine_core::turn::Step;
    let source = s.card(A, Battlefield, key);
    let original = s.card(A, Battlefield, ROCK);
    let mut game = Script::new(s.build());
    game.activate(key).target_player(B);
    if game.kind() == ChoiceKind::Sacrifice {
        game.pick("sacrifice Manalith", |_, o| {
            *o == OptionDesc::Card { card: original }
        });
    }
    game.pass_all();
    assert_eq!((game.st.player(A).life, game.st.player(B).life), (43, 37));
    let gy = game.find(A, Graveyard, ROCK).unwrap();
    game.activate(key).pick(
        "pay life",
        |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==2),
    );
    pay(&mut game).pass_all();
    assert_eq!(game.st.player(A).life, 41);
    assert_eq!(chars(&game.st, source).power, Some(4));
    game.pass_all().target_object(gy).pass_all();
    let returned = game.find(A, Battlefield, ROCK).unwrap();
    assert_ne!(original, returned);
    assert!(chars(&game.st, returned).has(card_model::Keyword::Haste));
    for _ in 0..36 {
        if game.st.turn.step == Step::End {
            break;
        }
        match game.kind() {
            ChoiceKind::Priority => game.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                game.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_eq!((game.st.turn.step, game.st.stack.len()), (Step::End, 1));
    game.pass_all();
    assert!(game.find(A, Exile, ROCK).is_some());
    game
}

pub(super) fn treasure_creature(mut s: Scenario, key: &str) -> Script {
    s.card(A, Battlefield, key);
    s.card(A, Hand, ROCK);
    let mut game = Script::new(s.build());
    pay(game.cast(ROCK)).pass_all();
    let token = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| game.st.object(id).is_token)
        .unwrap();
    let c = chars(&game.st, token);
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    assert!(c.has(card_model::Keyword::Vigilance));
    assert!(!game.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==token)));
    game.pass_all();
    assert!(game.find(A, Battlefield, ROCK).is_some());
    game
}

pub(super) fn paid_copy(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(A, Graveyard, "Grizzly Bears");
    s.card(B, Graveyard, "Llanowar Elves");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    assert!(matches!(game.kind(), ChoiceKind::AsEnters { .. }));
    game.pick("exile the two cards", |_, o| *o == OptionDesc::Accept);
    assert_eq!(game.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(game.options().len(), 2);
    game.respond(Response::Pick(vec![0, 1]));
    assert_eq!(game.kind(), ChoiceKind::ChooseCopyModel);
    let elf = game.find(B, Exile, "Llanowar Elves").unwrap();
    assert!(game.find(A, Exile, "Grizzly Bears").is_some());
    game.pick("copy the elf", |_, o| *o == OptionDesc::Card { card: elf });
    let id = game.find(A, Battlefield, key).unwrap();
    let c = chars(&game.st, id);
    assert_eq!(c.name, "Llanowar Elves");
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    assert_eq!(
        game.st
            .object(id)
            .counters_of(card_model::CounterKind::PlusOne),
        2
    );
    game
}

pub(super) fn all_auras(mut s: Scenario, key: &str) -> Script {
    let host = s.card(A, Battlefield, "Grizzly Bears");
    let prior = s.card(B, Battlefield, "Pacifism");
    s.attach(prior, host);
    s.card(A, Hand, "Pacifism");
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    assert!(game.can_cast("Pacifism"));
    pay(game.cast(key).target_object(host)).pass_all();
    let ward = game.find(A, Battlefield, key).unwrap();
    for id in [ward, prior] {
        assert_eq!(game.st.object(id).attached_to, Some(host));
    }
    let c = chars(&game.st, host);
    assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
    for color in card_model::Color::ALL {
        assert!(
            c.has(card_model::Keyword::Protection(card_model::Quality::Color(
                color
            )))
        );
    }
    assert!(!game.can_cast("Pacifism"));
    game
}

pub(super) fn aura_colors(mut s: Scenario, key: &str) -> Script {
    use card_model::{Color, Keyword, Quality};
    let host = s.card(B, Battlefield, "Grizzly Bears");
    let prior = s.card(B, Battlefield, "Pacifism");
    s.attach(prior, host);
    s.card(A, Battlefield, "Walking Corpse");
    s.card(A, Hand, key);
    let mut game = Script::new(s.build());
    pay(game.cast(key).target_object(host)).pass_all();
    let ward = game.find(A, Battlefield, key).unwrap();
    assert_eq!(game.st.object(ward).attached_to, Some(host));
    assert!(game.find(B, Graveyard, "Pacifism").is_some());
    let c = chars(&game.st, host);
    for color in Color::ALL {
        assert_eq!(
            c.has(Keyword::Protection(Quality::Color(color))),
            matches!(color, Color::White | Color::Black)
        );
    }
    game
}

pub(super) fn devouring_token(mut s: Scenario, key: &str) -> Script {
    s.turn(A, engine_core::turn::Step::End);
    s.card(A, Battlefield, key);
    let food = s.card(A, Battlefield, "Grizzly Bears");
    s.card(B, Battlefield, "Walking Corpse");
    let mut game = Script::new(s.build());
    game.pass_all();
    assert_eq!(game.st.turn.active, B);
    assert_eq!(game.st.turn.step, engine_core::turn::Step::Upkeep);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert_eq!(game.who(), A);
    assert!(matches!(
        game.kind(),
        ChoiceKind::AsEnters {
            object: engine_core::copy::ENTERING_TOKEN,
            ..
        }
    ));
    game.pick("devour the bear", |_, o| {
        *o == OptionDesc::Card { card: food }
    });
    assert!(game.find(A, Graveyard, "Grizzly Bears").is_some());
    let token = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| game.st.object(id).is_token)
        .unwrap();
    let c = chars(&game.st, token);
    assert_eq!((c.controller, c.power, c.toughness), (A, Some(3), Some(3)));
    assert!(c.has_subtype("Dragon") && c.has(card_model::Keyword::Flying));
    assert_eq!(
        game.st
            .object(token)
            .counters_of(card_model::CounterKind::PlusOne),
        2
    );
    game
}

pub(super) fn vanishing_token(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    s.card(A, Hand, "Shock");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    let token = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| game.st.object(id).is_token)
        .unwrap();
    assert!(chars(&game.st, token).has_subtype("Noble"));
    assert_eq!(
        game.st
            .object(token)
            .counters_of(card_model::CounterKind::TIME),
        3
    );
    pay(game.cast("Shock").target_object(token)).pass_all();
    assert_eq!(game.st.object(token).damage_marked, 0);
    game
}

pub(super) fn first_power_attack(mut s: Scenario, key: &str) -> Script {
    s.turn(A, engine_core::turn::Step::BeginningOfCombat);
    let worm = s.card(A, Battlefield, key);
    s.cards(A, Battlefield, &["Mountain"; 6]);
    let mut game = Script::new(s.build());
    assert_eq!(chars(&game.st, worm).power, Some(12));
    let attack = OptionDesc::Attack {
        attacker: worm,
        defender: B,
    };
    game.pass_all()
        .pick("attack with the Worm", |_, o| *o == attack);
    assert_eq!(game.st.stack.len(), 1);
    assert!(game.st.object(worm).tapped);
    game.pass_all();
    assert!(!game.st.object(worm).tapped);
    for _ in 0..25 {
        match game.kind() {
            ChoiceKind::DeclareAttackers => break,
            ChoiceKind::Priority => game.pass_all(),
            ChoiceKind::DeclareBlockers => game.respond(Response::Pick(vec![])),
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_eq!((game.kind(), game.who()), (ChoiceKind::DeclareAttackers, A));
    assert_eq!(game.st.player(B).life, 28);
    game.pick("attack again this turn", |_, o| *o == attack);
    assert!(game.st.stack.is_empty());
    assert!(game.st.object(worm).tapped);
    game
}

pub(super) fn printed_craft(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let bear = s.card(A, Battlefield, BEAR);
    s.counters(bear, card_model::CounterKind::PlusOne, 1);
    s.card(A, Battlefield, "Serra Angel");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    game.pick("accept", |_, o| *o == OptionDesc::Accept)
        .pick("sacrifice the 3/3", |_, o| {
            *o == OptionDesc::Card { card: bear }
        })
        .keep_graveyard_order();
    assert_eq!(game.st.zones.hands[A.index()].len(), 3);
    assert_eq!(game.st.zones.libraries[A.index()].len(), 2);
    assert_eq!(game.st.zones.graveyards[A.index()].len(), 4);
    pay(game.activate(key));
    assert_eq!(game.kind(), ChoiceKind::CraftMaterials);
    assert_eq!(
        game.decision().prim,
        engine_core::Primitive::PickN { min: 1, max: 2 }
    );
    game.respond(Response::Pick(vec![0, 1])).pass_all();
    let back = game.find(A, Battlefield, "Wretched Bonemass").unwrap();
    // The bear in exile has lost the counter that counted for drawing and milling.
    let c = chars(&game.st, back);
    assert_eq!((c.power, c.toughness), (Some(6), Some(6)));
    assert!(c.has(card_model::Keyword::Flying) && c.has(card_model::Keyword::Vigilance));
    assert_eq!(game.st.zones.exile.len(), 2);
    game
}

pub(super) fn equip_for_combat(mut s: Scenario, key: &str) -> Script {
    s.turn(A, engine_core::turn::Step::PrecombatMain);
    s.card(A, Battlefield, key);
    let bear = s.card(A, Battlefield, BEAR);
    let gear = s.card(A, Battlefield, "Bonesplitter");
    s.st.players[A.index()].mana_pool = Default::default();
    let mut game = Script::new(s.build());
    game.activate("Bonesplitter").target_object(bear).pass_all();
    assert_eq!(game.st.object(gear).attached_to, Some(bear));
    game.pass_all().target_object(bear).pass_all();
    assert_eq!(
        game.st.turn.step,
        engine_core::turn::Step::BeginningOfCombat
    );
    let c = chars(&game.st, bear);
    assert_eq!(c.power, Some(4));
    assert!(c.has(card_model::Keyword::FirstStrike) && c.has(card_model::Keyword::Vigilance));
    game
}

pub(super) fn tally_target(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let wall = s.card(B, Battlefield, "Wall of Frost");
    let mut game = Script::new(s.build());
    pay(game.cast(key).x(3).target_object(wall)).pass_all();
    let faces = game
        .events
        .iter()
        .find_map(|e| match e {
            engine_core::Event::DiceRolled { natural, .. } => Some(natural),
            _ => None,
        })
        .unwrap();
    assert_eq!(faces.len(), 3);
    let odd = faces.iter().filter(|&&n| n % 2 == 1).count();
    assert_eq!(
        game.st
            .object(wall)
            .counters_of(card_model::CounterKind::MinusOne),
        2 * (3 - odd as u32)
    );
    let birds: Vec<_> = game
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| game.st.object(id).is_token)
        .collect();
    assert_eq!(birds.len(), odd);
    for id in birds {
        let c = chars(&game.st, id);
        assert_eq!((c.controller, c.power, c.toughness), (A, Some(1), Some(2)));
        assert!(c.has_subtype("Bird") && c.has(card_model::Keyword::Flying));
    }
    game
}

pub(super) fn goaded_gift(mut s: Scenario, key: &str) -> Script {
    let third = engine_core::PlayerId(2);
    s.turn(A, engine_core::turn::Step::PostcombatMain);
    s.card(A, Battlefield, key);
    let bear = s.card(A, Battlefield, BEAR);
    let mut game = Script::new(s.build());
    game.pass_all()
        .target_player(B)
        .target_object(bear)
        .pass_all();
    let c = chars(&game.st, bear);
    assert_eq!((c.controller, c.power, c.toughness), (B, Some(4), Some(4)));
    assert!(game.st.object(bear).tapped);
    for _ in 0..20 {
        if game.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        game.pass_all();
    }
    assert_eq!((game.kind(), game.who()), (ChoiceKind::DeclareAttackers, B));
    assert!(!game.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
    game.pick("attack the third player", |_, o| {
        *o == OptionDesc::Attack {
            attacker: bear,
            defender: third,
        }
    });
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert_eq!(game.st.zones.hands[A.index()].len(), 1);
    game
}

pub(super) fn private_exile(mut s: Scenario, key: &str) -> Script {
    use engine_core::{client::Seat, player_view, seat_view};
    let third = engine_core::PlayerId(2);
    s.cards(A, Hand, &[key, "Unsummon"]);
    let forest = s.card(B, Hand, "Forest");
    s.card(B, Hand, BEAR);
    let shock = s.card(third, Hand, "Shock");
    s.card(third, Hand, "Walking Corpse");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all().pass_all();
    for (who, card) in [(B, forest), (third, shock)] {
        assert_eq!((game.who(), game.kind()), (who, ChoiceKind::ChooseCards));
        assert_eq!(game.st.object(forest).zone, Hand);
        let spectator = seat_view(&game.st, Seat::Spectator);
        assert!(
            spectator.decision.is_none()
                && spectator.revealed.is_empty()
                && spectator.exile.is_empty()
        );
        for p in [A, B, third] {
            let view = player_view(&game.st, p);
            assert_eq!(view.decision.is_some(), p == who);
            assert!(view.revealed.is_empty() && view.exile.is_empty());
        }
        game.pick("privately select a hand card", |_, o| {
            *o == OptionDesc::Card { card }
        });
    }
    assert_eq!(seat_view(&game.st, Seat::Spectator).exile.len(), 2);
    let forest = game.find(B, Exile, "Forest").unwrap();
    game.pick("play the exiled land", |_, o| {
        *o == OptionDesc::PlayLand { card: forest }
    });
    let host = game.find(A, Battlefield, key).unwrap();
    pay(game.cast("Unsummon").target_object(host)).pass_all();
    assert!(game.find(third, Hand, "Shock").is_some());
    let land = game.find(B, Battlefield, "Forest").unwrap();
    assert_eq!(chars(&game.st, land).controller, A);
    game
}

pub(super) fn copy_except_caster(mut s: Scenario, key: &str) -> Script {
    let third = engine_core::PlayerId(2);
    let fourth = engine_core::PlayerId(3);
    s.card(third, Battlefield, key);
    s.card(B, Hand, "Shock");
    s.st.players[B.index()]
        .mana_pool
        .add(card_model::ManaType::Red, 1);
    let mut game = Script::new(s.build());
    pay(game.pass().cast("Shock").target_player(A)).pass_all();
    for (copier, victim) in [(A, B), (third, fourth), (fourth, third)] {
        assert_eq!(game.who(), copier);
        assert!(matches!(game.kind(), ChoiceKind::NewTarget { .. }));
        game.target_player(victim);
    }
    assert_eq!(
        game.st
            .stack
            .iter()
            .map(|s| s.controller)
            .collect::<Vec<_>>(),
        [B, A, third, fourth]
    );
    for victim in [third, fourth, B, A] {
        assert_eq!(game.st.player(victim).life, 40);
        game.pass_all();
        assert_eq!(game.st.player(victim).life, 38);
    }
    game
}

pub(super) fn villainous_after_loss(mut s: Scenario, key: &str) -> Script {
    let third = engine_core::PlayerId(2);
    s.turn(A, engine_core::turn::Step::PostcombatMain);
    s.card(A, Battlefield, key);
    s.cards(A, Hand, &["Lightning Bolt", "Lightning Bolt"]);
    s.cards(third, Hand, &["Forest", "Shock"]);
    let mut game = Script::new(s.build());
    for player in [B, third] {
        pay(game.cast("Lightning Bolt").target_player(player)).pass_all();
    }
    game.pass_all().pass_all();
    let tokens = game
        .events
        .iter()
        .filter_map(|event| match event {
            Event::TokenCreated {
                controller: A,
                object,
                ..
            } => Some(*object),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 1);
    let dalek = tokens[0];
    assert!(
        game.st
            .card_def(dalek)
            .creature_types
            .iter()
            .any(|t| t == "Dalek")
    );
    let creature = chars(&game.st, dalek);
    assert_eq!((creature.power, creature.toughness), (Some(3), Some(3)));
    for (p, index) in [(B, 0), (third, 1)] {
        assert_eq!(game.who(), p);
        assert!(matches!(game.kind(), ChoiceKind::ChooseOne { .. }));
        game.pick(
            "villainous choice",
            |_, o| matches!(o,OptionDesc::Instruction{index:i,..} if *i==index),
        );
        assert_eq!(
            game.count(|e| matches!(e, Event::Drew { player: A, .. })),
            1
        );
    }
    assert_eq!(game.who(), third);
    assert_eq!(game.kind(), ChoiceKind::Discard);
    game.respond(Response::Pick(vec![0]));
    assert_eq!(game.st.zones.graveyards[third.index()].len(), 1);
    assert!(game.st.stack.is_empty());
    game
}

pub(super) fn sacrifice_roll(mut s: Scenario, key: &str) -> Script {
    s.card(A, Hand, key);
    let own = s.card(A, Battlefield, "Grizzly Bears");
    s.counters(own, card_model::CounterKind::PlusOne, 12);
    let other = s.card(B, Battlefield, "Grizzly Bears");
    let older = s.card(B, Graveyard, "Grizzly Bears");
    let mut game = Script::new(s.build());
    pay(game.cast(key)).pass_all();
    for (player, card) in [(A, own), (B, other)] {
        assert_eq!((game.who(), game.kind()), (player, ChoiceKind::Sacrifice));
        assert!(game.st.still_there(own));
        assert_eq!(game.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
        assert_eq!(game.options(), [OptionDesc::Card { card }]);
        game.respond(Response::Pick(vec![0]));
    }
    assert_eq!(
        game.count(|e| matches!(
            e,
            Event::DiceRolled {
                player: A,
                modifier: 14,
                sides: 20,
                ..
            }
        )),
        1
    );
    assert_eq!((game.who(), game.kind()), (A, ChoiceKind::ChooseCards));
    assert_eq!(game.options().len(), 2);
    assert!(!game.options().contains(&OptionDesc::Card { card: older }));
    assert_eq!(
        game.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 2 }
    );
    game.respond(Response::Pick(vec![0, 1]));
    for owner in [A, B] {
        let card = game
            .find(owner, Battlefield, "Grizzly Bears")
            .expect("returned bear");
        assert_eq!(chars(&game.st, card).controller, A);
    }
    assert!(game.st.still_there(older) && game.st.stack.is_empty());
    game
}
