//! Synthetic fixtures exercise the host boundary without card databases.
use super::*;
use card_model::{
    AbilityDef, CardDef, CardType, Cost, FaceDown, ManaCost, ManaProduce, ManaType, TurnUpKind,
};
use engine_core::{ChoiceKind, OptionDesc, client::HIDDEN};
use mishrip_core::{Card, Wrapper};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SEED: u64 = 34567;
const KEY: &str = "Test trinket";

fn product() -> Product {
    Product {
        id: "test-pack".into(),
        set: "Test".into(),
        kind: String::new(),
        released: String::new(),
        price: String::new(),
        contents: String::new(),
        wrapper: Wrapper {
            picture: String::new(),
            credit: String::new(),
        },
        notes: vec![],
        sources: vec![],
        sheets: vec![],
        slots: vec![],
        orders: vec![],
        omens: vec![],
        cards: vec![Card {
            image: ImageRef {
                id: "print-1".into(),
                version: 42,
                side: Side::Front,
                flaw: None,
            },
            name: "A different display name".into(),
            set: "test".into(),
            number: "1".into(),
            rarity: Rarity::Rare,
            artist: String::new(),
            treatment: String::new(),
            language: String::new(),
            double_faced: false,
            back: None,
            white_border: false,
            old_frame: false,
        }],
    }
}

fn pull(number: u32) -> Pull {
    Pull {
        card: 0,
        finish: Finish::DoubleRainbow,
        slot: 0,
        stray: false,
        serial: Some((number, 500)),
    }
}

fn index() -> PrintingIndex {
    let mut index = PrintingIndex::default();
    index.register("print-1", "oracle", KEY).unwrap();
    index
}

fn trinket() -> CardDef {
    CardDef {
        name: KEY.into(),
        mana_cost: Some(ManaCost::parse("{0}").unwrap()),
        card_types: vec![CardType::Artifact],
        // Cast one for free to pay for morph on another copy.
        abilities: vec![
            AbilityDef::Mana {
                cost: Cost {
                    tap: true,
                    ..Cost::default()
                },
                produce: ManaProduce::Fixed(vec![ManaType::Colorless; 3]),
                instant_speed: false,
                once_each_turn: false,
                only_if: None,
                spend: None,
                riders: Default::default(),
                then: None,
            },
            AbilityDef::TurnUp {
                kind: TurnUpKind::Morph,
                cost: ManaCost::parse("{0}").unwrap(),
            },
        ],
        ..CardDef::default()
    }
}

fn catalog() -> CardCatalog {
    let mut catalog = CardCatalog::default();
    catalog.add(trinket());
    catalog
}

fn decks(size: u32) -> [Vec<DeckCard>; 2] {
    let product = product();
    let index = index();
    [0, 100].map(|base| {
        (1..=size)
            .map(|n| index.resolve(&product, &pull(base + n)).unwrap())
            .collect()
    })
}

fn session(decks: &[Vec<DeckCard>]) -> Session {
    Session::new(
        GameConfig::constructed_1v1(),
        Arc::new(catalog()),
        decks,
        SEED,
    )
    .unwrap()
}

fn choose(session: &mut Session, option: OptionDesc) {
    let player = session.pending_player().unwrap();
    let decision = session.view(player).unwrap().player.decision.unwrap();
    let pick = decision
        .options
        .iter()
        .position(|o| *o == option)
        .unwrap_or_else(|| panic!("{option:?} was not offered in {decision:?}"));
    session.respond(player, Response::Pick(vec![pick])).unwrap();
}

fn deal(session: &mut Session) {
    choose(session, OptionDesc::Player { player: P0 });
}

#[test]
fn registration_is_consistent_and_resolution_uses_only_printing_ids() {
    let mut index = index();
    for (id, oracle, key) in [(" ", "o", KEY), ("p", "", KEY), ("p", "o", "\t")] {
        assert_eq!(index.register(id, oracle, key), Err(Error::EmptyMapping));
    }
    index.register("print-1", "oracle", KEY).unwrap();
    assert!(matches!(
        index.register("print-1", "other", KEY),
        Err(Error::ConflictingPrinting(_))
    ));
    assert!(matches!(
        index.register("print-2", "oracle", "other"),
        Err(Error::ConflictingOracle(_))
    ));

    let mut pack = product();
    let card = index.resolve(&pack, &pull(31)).unwrap();
    assert_eq!(
        card.printing(),
        Some(&Printing {
            product: pack.id.clone(),
            image: pack.cards[0].image.clone(),
            finish: Finish::DoubleRainbow,
            serial: Some((31, 500)),
            oracle_id: "oracle".into(),
        })
    );
    pack.cards[0].image.id = "print-2".into();
    pack.cards[0].name = KEY.into();
    assert_eq!(
        index.resolve(&pack, &pull(1)),
        Err(Error::UnknownPrinting("print-2".into()))
    );
    index.register("print-2", "oracle", KEY).unwrap();
    assert_eq!(
        index
            .resolve(&pack, &pull(1))
            .unwrap()
            .definition(&catalog())
            .unwrap(),
        CardDefId(0)
    );

    pack.cards[0].rarity = Rarity::Extra;
    assert!(matches!(
        index.resolve(&pack, &pull(1)),
        Err(Error::NotPlayable(_))
    ));
    pack.cards[0].rarity = Rarity::Rare;
    pack.cards[0].image.side = Side::Back;
    assert!(matches!(
        index.resolve(&pack, &pull(1)),
        Err(Error::NotPlayable(_))
    ));
    pack.cards.clear();
    assert_eq!(index.resolve(&pack, &pull(1)), Err(Error::InvalidPull(0)));
}

#[test]
fn deck_keys_are_local_to_the_match_catalog_and_only_real_fronts_are_playable() {
    let card = index().resolve(&product(), &pull(31)).unwrap();
    let mut second = CardCatalog::default();
    second.add(CardDef {
        name: "Token".into(),
        token: true,
        ..CardDef::default()
    });
    second.add(CardDef {
        name: "Front".into(),
        faces: vec![CardDef {
            name: "Back".into(),
            ..CardDef::default()
        }],
        ..CardDef::default()
    });
    let expected = second.add(trinket());
    assert_ne!(card.definition(&catalog()).unwrap(), expected);
    assert_eq!(card.definition(&second).unwrap(), expected);
    let template = DeckCard::named(KEY);
    assert!(template.printing().is_none());
    assert_eq!(template.definition(&second).unwrap(), expected);

    let catalog = Arc::new(second);
    for key in ["", "Unknown", "Token", "Back"] {
        let mut decks = decks(7);
        decks[1][5] = DeckCard::named(key);
        assert!(matches!(
            Session::new(GameConfig::constructed_1v1(), catalog.clone(), &decks, SEED),
            Err(Error::UnknownDefinition(_) | Error::NotPlayable(_))
        ));
    }
    assert!(matches!(
        Session::new(GameConfig::constructed_1v1(), catalog, &decks(7)[..1], SEED),
        Err(Error::Setup(SetupError::DeckCountMismatch { .. }))
    ));
}

#[test]
fn duplicates_and_unprinted_slots_survive_shuffles_and_mulligans() {
    // Draw every slot, including the one template slot in each deck.
    let mut slots = decks(7);
    slots[0][3] = DeckCard::named(KEY);
    slots[1][2] = DeckCard::named(KEY);
    let mut game = session(&slots);
    // The opening choice precedes shuffling, so deck positions are still known.
    let mut expected = BTreeMap::new();
    for (seat, deck) in slots.iter().enumerate() {
        for (position, entry) in deck.iter().enumerate() {
            let id = game.state.zones.libraries[seat][position];
            expected.insert(game.state.object(id).card_instance, entry.printing());
        }
    }
    deal(&mut game);
    choose(&mut game, OptionDesc::Mulligan);
    choose(&mut game, OptionDesc::Keep);
    for seat in [P0, P1] {
        let view = game.view(seat).unwrap();
        assert_eq!(view.player.hand.len(), 7);
        assert_eq!(view.printings.len(), 6);
        for card in &view.player.hand {
            assert_eq!(
                view.printings.get(&card.id).copied(),
                expected[&card.card_instance]
            );
        }
    }
}

#[test]
fn private_draws_choices_and_replay_seed_stay_private() {
    let mut game = session(&decks(12));
    assert!(game.view(PlayerId(2)).is_none());
    assert!(game.final_hashes().is_none());
    for seat in [P0, P1] {
        let view = game.view(seat).unwrap();
        assert!(matches!(
            view.events,
            [Event::GameStarted {
                seed: 0,
                num_players: 2
            }]
        ));
        assert!(view.printings.is_empty());
        assert_eq!(
            view.player.decision.is_some(),
            game.pending_player() == Some(seat)
        );
    }
    assert_eq!(game.state.seed, SEED);
    deal(&mut game);
    for (seat, other) in [(P0, P1), (P1, P0)] {
        let view = game.view(seat).unwrap();
        assert_eq!(view.player.hand.len(), 7);
        assert_eq!(view.printings.len(), 7);
        assert!(view.player.players[other.index()].hand.is_none());
        assert!(view.player.players.iter().all(|p| p.library.is_none()));
        assert_eq!(view.player.decision.is_some(), seat == P0);
        let mut identified = 0;
        let mut unseen = 0;
        for event in view.events {
            match event {
                Event::Identified { object, owner, .. } => {
                    assert_eq!(*owner, seat);
                    assert!(view.printings.contains_key(object));
                    identified += 1;
                }
                Event::Drew { player, card } if *player == other => {
                    assert_eq!(*card, HIDDEN);
                    unseen += 1;
                }
                Event::GameStarted { .. } => panic!("old batch retained"),
                _ => {}
            }
        }
        assert_eq!((identified, unseen), (7, 7));
        for object in &view.player.hand {
            let (number, _) = view.printings[&object.id].serial.unwrap();
            assert_eq!(number / 100, u32::from(seat.0));
        }
    }
}

#[test]
fn illegal_answers_preserve_choices_events_and_hashes() {
    let mut game = session(&decks(10));
    deal(&mut game);
    let before = game.view(P0).unwrap();
    let events = before.events.to_vec();
    let player = before.player;
    let state_hash = game.state.state_hash();
    let log_hash = game.state.log_hash;
    for seat in [P1, PlayerId(255)] {
        assert_eq!(
            game.respond(seat, Response::Pick(vec![0])),
            Err(Error::WrongSeat {
                expected: P0,
                got: seat
            })
        );
    }
    assert_eq!(
        game.respond(P0, Response::Number(0)),
        Err(Error::Illegal(IllegalResponse::WrongShape))
    );
    assert!(matches!(
        game.respond(P0, Response::Pick(vec![99])),
        Err(Error::Illegal(IllegalResponse::IndexOutOfRange { .. }))
    ));
    assert_eq!(game.state.state_hash(), state_hash);
    assert_eq!(game.state.log_hash, log_hash);
    assert_eq!(game.view(P0).unwrap().events, events);
    assert_eq!(game.view(P0).unwrap().player, player);
    choose(&mut game, OptionDesc::Keep);
    assert_eq!(game.pending_player(), Some(P1));
}

#[test]
fn printings_follow_hand_stack_and_battlefield_and_hide_during_morph() {
    let mut game = session(&decks(12));
    deal(&mut game);
    choose(&mut game, OptionDesc::Keep);
    choose(&mut game, OptionDesc::Keep);
    let hand = game.view(P0).unwrap();
    let first = &hand.player.hand[0];
    let original = first.id;
    let instance = first.card_instance;
    let appearance = hand.printings[&original].clone();
    let cast = OptionDesc::CastSpell { card: original };
    for _ in 0..8 {
        let seat = game.pending_player().unwrap();
        let decision = game.view(seat).unwrap().player.decision.unwrap();
        if seat == P0 && decision.options.contains(&cast) {
            break;
        }
        choose(&mut game, OptionDesc::Pass);
    }
    choose(&mut game, cast);
    let opponent = game.view(P1).unwrap();
    let spell = opponent.player.stack[0].id;
    assert_ne!(spell, original);
    assert_eq!(opponent.printings[&spell], &appearance);
    assert!(!game.view(P0).unwrap().printings.contains_key(&original));

    choose(&mut game, OptionDesc::Pass);
    choose(&mut game, OptionDesc::Pass);
    for seat in [P0, P1] {
        let view = game.view(seat).unwrap();
        let permanent = &view.player.battlefield[0];
        let id = permanent.id;
        assert_ne!(id, spell);
        assert_eq!(permanent.card_instance, instance);
        assert_eq!(view.printings[&id], &appearance);
        assert!(!view.printings.contains_key(&spell));
    }

    let hand = game.view(P0).unwrap();
    let card = hand.player.hand[0].id;
    let hidden = hand.printings[&card].clone();
    assert_ne!(hidden, appearance);
    choose(
        &mut game,
        OptionDesc::CastFaceDown {
            card,
            how: FaceDown::Morph,
        },
    );
    if game.view(P0).unwrap().player.decision.unwrap().kind == ChoiceKind::PayMana {
        game.respond(P0, Response::Pick(vec![0])).unwrap();
    }
    for seat in [P0, P1] {
        let view = game.view(seat).unwrap();
        let spell = &view.player.stack[0];
        assert_eq!(spell.face_down, Some(FaceDown::Morph));
        assert!(!view.printings.contains_key(&spell.id));
    }
    choose(&mut game, OptionDesc::Pass);
    choose(&mut game, OptionDesc::Pass);
    let object = game.view(P0).unwrap().player.battlefield[1].id;
    for seat in [P0, P1] {
        let view = game.view(seat).unwrap();
        let permanent = &view.player.battlefield[1];
        assert_eq!(permanent.face_down, Some(FaceDown::Morph));
        assert_eq!(permanent.underneath.is_some(), seat == P0);
        assert!(!view.printings.contains_key(&object));
    }
    choose(
        &mut game,
        OptionDesc::TurnFaceUp {
            object,
            kind: TurnUpKind::Morph,
            cost: ManaCost::parse("{0}").unwrap(),
        },
    );
    assert_eq!(game.view(P1).unwrap().printings[&object], &hidden);
}

#[test]
fn artwork_does_not_change_the_match_or_final_fingerprints() {
    let template = vec![DeckCard::named(KEY); 7];
    let plain = session(&[template.clone(), template]);
    assert!(plain.printings.is_empty());
    let mut games = [plain, session(&decks(7))];
    let mut reference = engine_core::new_game(
        GameConfig::constructed_1v1(),
        Arc::new(catalog()),
        &[vec![CardDefId(0); 7], vec![CardDefId(0); 7]],
        SEED,
    )
    .unwrap();
    // Replay the same decisions through raw APNAP, a plain template and
    // fully serialized pulls. The first draw after setup ends the match.
    let mut next = engine_core::start(&mut reference).next;
    for _ in 0..60 {
        let Some(decision) = next else {
            let hashes = (reference.log_hash, reference.state_hash());
            for game in &mut games {
                assert_eq!(game.final_hashes(), Some(hashes));
                assert_eq!(game.pending_player(), None);
                assert_eq!(
                    game.respond(P0, Response::Pick(vec![0])),
                    Err(Error::Illegal(IllegalResponse::NoPendingDecision))
                );
            }
            return;
        };
        let i = decision
            .options
            .iter()
            .position(|option| {
                matches!(
                    option,
                    OptionDesc::Player { player: P0 } | OptionDesc::Keep | OptionDesc::Pass
                )
            })
            .unwrap();
        let answer = Response::Pick(vec![i]);
        for game in &mut games {
            assert!(game.final_hashes().is_none());
            assert_eq!(game.pending_player(), Some(decision.player));
            game.respond(decision.player, answer.clone()).unwrap();
        }
        next = engine_core::step(&mut reference, answer).unwrap().next;
    }
    panic!("game did not end on the first draw");
}
