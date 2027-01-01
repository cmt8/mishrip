//! D-2533. Registration, public pregame ordering and deterministic draws.
use card_model::NameStickerSheet;
use engine_core::{
    ChoiceKind, Event, GameConfig, GameState, PlayerId, Response, SetupError, new_game,
    player_view, stickers::active,
};
use harness::{catalog, load_json, save_json, script::Script};
use std::collections::BTreeSet;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

fn sheets(n: usize) -> Vec<NameStickerSheet> {
    (0..n)
        .map(|i| NameStickerSheet {
            names: [format!("Test{i}"), "High Road".into(), "Town".into()],
        })
        .collect()
}

fn game(cfg: GameConfig, seed: u64) -> Result<GameState, SetupError> {
    let cat = catalog();
    let card = cat.find("Forest").unwrap();
    new_game(cfg, cat, &[vec![card; 12], vec![card; 12]], seed)
}

#[test]
fn no_sheets_by_default_and_no_empty_registry_in_old_saves() {
    let mut g = Script::new(game(GameConfig::commander(2), 101).unwrap());
    g.respond(Response::Pick(vec![0]));
    assert!(active(&g.st, A).is_none());
    let saved = save_json(&g.st);
    assert!(!saved.contains("sticker_sheets"));
    assert_eq!(g.st.state_hash(), load_json(&saved).unwrap().state_hash());
    assert_eq!(
        g.count(|e| matches!(e, Event::StickerSheetsRevealed { .. })),
        0
    );
}

#[test]
fn registration_checks_seats_count_distinct_sheets_and_words() {
    for (player, n) in [(B, 0), (B, 9), (PlayerId(2), 10), (A, 10), (A, 11)] {
        let mut registration = sheets(n);
        if player == A {
            if n == 10 {
                registration[3] = registration[0].clone();
            } else {
                registration[0].names[0] = " ".into();
            }
        }
        let mut cfg = GameConfig::constructed_1v1();
        cfg.name_sticker_sheets.insert(player, registration);
        assert_eq!(
            game(cfg, 42).unwrap_err(),
            SetupError::InvalidStickerSheets(player)
        );
    }
}

#[test]
fn same_seed_survives_saves_on_both_sides_of_the_public_selection() {
    let mut cfg = GameConfig::constructed_1v1();
    cfg.name_sticker_sheets.insert(A, sheets(13));
    cfg.name_sticker_sheets.insert(B, sheets(10));
    let mut seen = BTreeSet::new();
    for seed in 0..8 {
        let mut g = Script::new(game(cfg.clone(), seed).unwrap());
        assert_eq!(g.kind(), ChoiceKind::ChooseStartingPlayer);
        assert!(active(&g.st, A).is_none());
        let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
        for s in [&mut g, &mut saved] {
            s.respond(Response::Pick(vec![1]));
            let mut players = Vec::new();
            for e in &s.events {
                match e {
                    Event::StickerSheetsRevealed {
                        player,
                        sheets,
                        selected,
                    } => {
                        players.push(*player);
                        assert_eq!(sheets, &cfg.name_sticker_sheets[player]);
                        assert_eq!(selected.iter().collect::<BTreeSet<_>>().len(), 3);
                        assert_eq!(
                            Some(*selected),
                            s.st.player(*player).selected_sticker_sheets
                        );
                        let chosen = selected.map(|i| &sheets[i as usize]);
                        assert_eq!(active(&s.st, *player), Some(chosen));
                        for p in [A, B] {
                            let v = player_view(&s.st, p);
                            assert_eq!(
                                v.players[player.0 as usize].name_sticker_sheets.as_deref(),
                                Some(&chosen.map(Clone::clone))
                            );
                        }
                    }
                    Event::Shuffled { .. } => assert_eq!(players, [B, A]),
                    _ => {}
                }
            }
            assert_eq!(players, [B, A]);
            let loaded = load_json(&save_json(&s.st)).unwrap();
            assert_eq!(s.st.state_hash(), loaded.state_hash());
            assert_eq!(active(&s.st, A), active(&loaded, A));
        }
        assert_eq!(saved.st.state_hash(), g.st.state_hash());
        seen.insert(g.st.player(A).selected_sticker_sheets.unwrap());
    }
    assert!(seen.len() > 1);
}
