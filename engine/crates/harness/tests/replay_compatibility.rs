//! D-2192 and D-2193. Historical and current replay formats.
use harness::{Replay, Setup, feed, load_json, run_replay, save_json};

const LEGACY: &str = include_str!("golden/m0-legacy.json");

// M0 seed 1 at 04c635f. Deliberately independent of "harness bless".
const LOG_HASH: u64 = 0xfc6c_dc46_9b8b_c70f;
const STATE_HASH: u64 = 0x35b4_71ec_5e44_35d0;

#[test]
fn legacy_game_matches_original_event_and_state_hashes() {
    let replay: Replay = serde_json::from_str(LEGACY).unwrap();
    assert_eq!((replay.setup, replay.seed), (Setup::M0Vanilla, 1));
    let (state, events) = run_replay(&replay).unwrap();
    assert!(state.is_over());
    assert_eq!(events.len(), 3231);
    assert_eq!(state.log_hash, LOG_HASH);
    assert_eq!(state.state_hash(), STATE_HASH);
}

#[test]
fn saved_prefix_without_a_setup_continues_from_the_same_decision() {
    let mut data: serde_json::Value = serde_json::from_str(LEGACY).unwrap();
    data.as_object_mut().unwrap().remove("setup");
    let mut replay: Replay = serde_json::from_value(data).unwrap();
    assert_eq!(replay.setup, Setup::M0Vanilla);
    let suffix = replay.responses.split_off(replay.responses.len() / 2);
    let (pending, mut events) = run_replay(&replay).unwrap();
    assert!(pending.pending.is_some());
    let mut loaded = load_json(&save_json(&pending)).unwrap();
    assert_eq!(loaded.pending, pending.pending);
    events.extend(feed(&mut loaded, &suffix).unwrap());
    assert_eq!(events.len(), 3231);
    assert_eq!(loaded.log_hash, LOG_HASH);
    assert_eq!(loaded.state_hash(), STATE_HASH);
}

#[test]
fn current_complete_recording_round_trips_through_file_format() {
    let record = harness::play_random(1, harness::PlayOptions::default()).unwrap();
    let text = serde_json::to_string(&record.replay()).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["format_version"], harness::REPLAY_FORMAT);
    assert_eq!(file["checkpoint"]["response_count"], record.responses.len());
    let (st, events) = run_replay(&Replay::from_json(&text).unwrap()).unwrap();
    assert!(st.is_over());
    assert_eq!(events, record.events);
    assert_eq!(st.log_hash, record.log_hash);
    assert_eq!(st.state_hash(), record.state_hash);
}

fn paused() -> Replay {
    let mut legacy = Replay::from_json(LEGACY).unwrap();
    legacy.responses.truncate(6);
    let (st, _) = run_replay(&legacy).unwrap();
    assert!(st.pending.is_some());
    Replay::save(legacy.setup, &st, legacy.responses)
}

#[test]
fn versioned_pause_matches_legacy_prefix_and_survives_json() {
    let replay = paused();
    let text = serde_json::to_string(&replay).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["format_version"], harness::REPLAY_FORMAT);
    assert_eq!(file["checkpoint"]["response_count"], 6);
    let loaded = Replay::from_json(&text).unwrap();
    assert_eq!(replay, loaded);
    let mut start = loaded.verified_start().unwrap();
    let (state, events) = run_replay(&loaded).unwrap();
    assert_eq!(events, feed(&mut start, &loaded.responses).unwrap());
    assert!(state.pending.is_some());
    assert_eq!(state.state_hash(), start.state_hash());
}

#[test]
fn unsupported_formats_are_reported_before_future_payloads() {
    for (version, word) in [(0, "too old"), (harness::REPLAY_FORMAT + 1, "newer")] {
        let text = serde_json::json!({
            "format_version": version,
            "setup": "UnknownGame",
            "responses": ["UnknownAction"]
        })
        .to_string();
        let message = Replay::from_json(&text).unwrap_err().to_string();
        assert!(message.contains(word), "{message}");
    }
}

#[test]
fn refuse_unknown_rules_or_invalid_setup_before_building_a_game() {
    for (field, value, expected) in [
        ("cr_version", serde_json::json!("1999-01-01"), "rules"),
        ("setup", serde_json::json!({"M1":{"players":1}}), "players"),
        (
            "setup",
            serde_json::json!({"Precon":{"players":2,"decks":[255,0,0,0]}}),
            "deck index",
        ),
        ("checkpoint", serde_json::Value::Null, "checkpoint"),
    ] {
        let mut file = serde_json::to_value(paused()).unwrap();
        file[field] = value;
        let text = file.to_string();
        let msg = Replay::from_json(&text).unwrap_err().to_string();
        assert!(msg.contains(expected), "{msg}");
        assert!(serde_json::from_str::<Replay>(&text).is_err());
    }
}

#[test]
fn a_legal_stream_with_a_different_result_cannot_be_resumed_or_watched() {
    let original = paused();
    for field in ["state_hash", "log_hash"] {
        let mut file = serde_json::to_value(&original).unwrap();
        file["checkpoint"][field] = serde_json::json!(0);
        let replay = Replay::from_json(&file.to_string()).unwrap();
        let error = run_replay(&replay).unwrap_err().to_string();
        assert!(error.contains("diverged after 6 responses"), "{error}");
        assert!(replay.verified_start().is_err());
    }
    let mut short = original;
    short.responses.pop();
    assert!(
        run_replay(&short)
            .unwrap_err()
            .to_string()
            .contains("expects 6 responses")
    );
}

#[test]
fn illegal_or_surplus_legacy_responses_are_reported_at_their_index() {
    let mut replay = Replay::from_json(LEGACY).unwrap();
    replay.responses.push(replay.responses[0].clone());
    assert!(matches!(
        run_replay(&replay),
        Err(harness::HarnessError::ReplayEndedEarly { at: 1413 })
    ));
    replay.responses[0] = engine_core::Response::Pick(vec![99]);
    assert!(matches!(
        run_replay(&replay),
        Err(harness::HarnessError::Illegal { at: 0, .. })
    ));
}

fn rejected_file(file: &serde_json::Value) {
    let text = file.to_string();
    assert!(Replay::from_json(&text).is_err(), "accepted {text}");
    assert!(
        serde_json::from_str::<Replay>(&text).is_err(),
        "accepted {text}"
    );
}

#[test]
fn current_format_requires_every_saved_field() {
    let file = serde_json::to_value(paused()).unwrap();
    for key in [
        "format_version",
        "setup",
        "seed",
        "cr_version",
        "responses",
        "checkpoint",
    ] {
        let mut missing = file.clone();
        missing.as_object_mut().unwrap().remove(key);
        rejected_file(&missing);
        missing[key] = serde_json::Value::Null;
        rejected_file(&missing);
    }
    for key in [
        "response_count",
        "state_hash",
        "log_hash",
        "decision_version",
    ] {
        let mut missing = file.clone();
        missing["checkpoint"].as_object_mut().unwrap().remove(key);
        rejected_file(&missing);
    }
}

#[test]
fn legacy_precon_order_is_implicit_only_for_older_files() {
    let mut file = serde_json::to_value(paused()).unwrap();
    file["setup"] = serde_json::json!({"Precon":{"players":2}});
    rejected_file(&file);
    file.as_object_mut().unwrap().remove("format_version");
    file.as_object_mut().unwrap().remove("checkpoint");
    let legacy = Replay::from_json(&file.to_string()).unwrap();
    assert_eq!(
        legacy.setup,
        Setup::Precon {
            players: 2,
            decks: [0, 1, 2, 3]
        }
    );
    file["setup"]["Precon"]["decks"] = serde_json::json!([2, 2, 1, 3]);
    let ordered = Replay::from_json(&file.to_string()).unwrap();
    assert_eq!(
        ordered.setup,
        Setup::Precon {
            players: 2,
            decks: [2, 2, 1, 3]
        }
    );
    assert_eq!(serde_json::to_value(ordered).unwrap(), file);
}

#[test]
fn precon_indexes_must_be_in_range_even_for_the_unused_seats() {
    let mut file = serde_json::to_value(paused()).unwrap();
    file["setup"] = serde_json::json!({"Precon":{"players":2, "decks":[2,2,0,1]}});
    for players in [2, 4, 8] {
        file["setup"]["Precon"]["players"] = players.into();
        let parsed = Replay::from_json(&file.to_string()).unwrap();
        assert_eq!(
            parsed.setup,
            Setup::Precon {
                players,
                decks: [2, 2, 0, 1]
            }
        );
    }
    for setup in [
        serde_json::json!({"Precon":{"players":2,"decks":[0,1,2,4]}}),
        serde_json::json!({"Precon":{"players":2,"decks":[0,1]}}),
        serde_json::json!({"Precon":{"players":2,"deck":[0,1,2,3]}}),
        serde_json::json!({"Precon":{"players":9,"decks":[0,1,2,3]}}),
    ] {
        file["setup"] = setup;
        rejected_file(&file);
    }
}

#[test]
fn an_empty_recording_must_still_match_the_first_decision() {
    let setup = Setup::M0Vanilla;
    let mut game = setup.game(1);
    let never_started = Replay::save(setup, &game, vec![]);
    assert!(run_replay(&never_started).is_err());
    assert!(never_started.verified_start().is_err());
    let first = engine_core::start(&mut game);
    assert!(first.next.is_some());
    let paused = Replay::save(setup, &game, vec![]);
    let (loaded, events) = run_replay(&paused).unwrap();
    assert_eq!(events, first.truth);
    assert_eq!(loaded.pending, first.next);
    for response in [
        engine_core::Response::Number(0),
        engine_core::Response::Pick(vec![0, 0]),
        engine_core::Response::Pick(vec![usize::MAX]),
        engine_core::Response::Order(vec![0]),
        engine_core::Response::Allocate(vec![0]),
    ] {
        let invalid = Replay::save(setup, &game, vec![response]);
        assert!(matches!(
            run_replay(&invalid),
            Err(harness::HarnessError::Illegal { at: 0, .. })
        ));
        assert!(matches!(
            invalid.verified_start(),
            Err(harness::HarnessError::Illegal { at: 0, .. })
        ));
    }
}

#[test]
fn v2_checkpoint_is_verified_with_the_original_decisions_even_when_resaved() {
    // The old M0 fixture crosses simultaneous lethal damage. Give
    // it the exact hashes the version 2 file would have recorded.
    let mut file: serde_json::Value = serde_json::from_str(LEGACY).unwrap();
    file["format_version"] = 2.into();
    file["setup"] = serde_json::json!(Setup::M0Vanilla);
    file["checkpoint"] = serde_json::json!({
        "response_count": 1413, "log_hash": LOG_HASH, "state_hash": STATE_HASH
    });
    let replay = Replay::from_json(&file.to_string()).unwrap();
    let (st, _) = run_replay(&replay).unwrap();
    assert_eq!(st.config.decision_version, engine_core::DecisionVersion::V1);
    assert_eq!(st.state_hash(), STATE_HASH);
    let resaved = Replay::save(replay.setup, &st, replay.responses);
    let json = serde_json::to_value(&resaved).unwrap();
    assert_eq!(json["format_version"], harness::REPLAY_FORMAT);
    assert_eq!(json["checkpoint"]["decision_version"], "V1");
    let (again, _) = run_replay(&Replay::from_json(&json.to_string()).unwrap()).unwrap();
    assert_eq!(again.state_hash(), STATE_HASH);

    file["checkpoint"]["state_hash"] = 0.into();
    let tampered = Replay::from_json(&file.to_string()).unwrap();
    assert!(tampered.verified_start().is_err());
    file["checkpoint"]["decision_version"] = "V2".into();
    rejected_file(&file);
}

#[test]
fn current_decisions_are_bound_to_the_checkpoint_and_keep_the_pending_order() {
    let legacy = Replay::from_json(LEGACY).unwrap();
    let mut game = legacy.setup.game(legacy.seed);
    let mut old = legacy.verified_start().unwrap();
    assert_eq!(
        game.config.decision_version,
        engine_core::DecisionVersion::CURRENT
    );
    assert_ne!(game.state_hash(), old.state_hash());
    let mut now = engine_core::start(&mut game);
    let mut then = engine_core::start(&mut old);
    for (i, answer) in legacy.responses.iter().enumerate() {
        if now.next != then.next {
            assert_eq!(
                now.next.as_ref().unwrap().kind,
                engine_core::ChoiceKind::OrderGraveyard
            );
            assert_eq!(now.next.as_ref().unwrap().options.len(), 2);
            let replay = Replay::save(legacy.setup, &game, legacy.responses[..i].to_vec());
            let mut file = serde_json::to_value(&replay).unwrap();
            assert_eq!(file["checkpoint"]["decision_version"], "V3");
            let (mut loaded, _) =
                run_replay(&Replay::from_json(&file.to_string()).unwrap()).unwrap();
            assert_eq!(game.pending, loaded.pending);
            let order = engine_core::Response::Order(vec![1, 0]);
            let a = engine_core::step(&mut game, order.clone()).unwrap();
            let b = engine_core::step(&mut loaded, order).unwrap();
            assert_eq!(a.truth, b.truth);
            assert_eq!(a.next, b.next);
            assert_eq!(game.state_hash(), loaded.state_hash());
            file["checkpoint"]["decision_version"] = "V1".into();
            let wrong = Replay::from_json(&file.to_string()).unwrap();
            assert!(wrong.verified_start().is_err());
            file["checkpoint"]["decision_version"] = "V999".into();
            rejected_file(&file);
            return;
        }
        now = engine_core::step(&mut game, answer.clone()).unwrap();
        then = engine_core::step(&mut old, answer.clone()).unwrap();
    }
    panic!("old recording never reached the new choice");
}

#[test]
fn v2_decisions_keep_their_checkpoint_on_format_three() {
    use engine_core::DecisionVersion;
    use harness::{PlayOptions, play_from};
    let setup = Setup::M0Vanilla;
    let rec = play_from(
        setup.game_with_decision_version(1, DecisionVersion::V2),
        1,
        PlayOptions {
            setup,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        include_str!("golden/games-v2.txt")
            .lines()
            .any(|line| line == harness::golden_line(&rec))
    );
    let mut file = serde_json::to_value(rec.replay()).unwrap();
    assert_eq!(file["checkpoint"]["decision_version"], "V2");
    let replay = Replay::from_json(&file.to_string()).unwrap();
    let (state, events) = run_replay(&replay).unwrap();
    assert_eq!(state.config.decision_version, DecisionVersion::V2);
    assert_eq!(state.state_hash(), rec.state_hash);
    assert_eq!(events, rec.events);
    assert_eq!(Replay::save(setup, &state, rec.responses), replay);

    // The events match under V3 for this game. Checking the state
    // also catches relabeling a recording with identical decisions.
    file["checkpoint"]["decision_version"] = "V3".into();
    let mislabeled = Replay::from_json(&file.to_string()).unwrap();
    assert!(mislabeled.verified_start().is_err());
}

// D-2569. Hashes from the writer before an entry-copy payment could
// suspend. Even an absent payment must leave the old skip markers alone.
#[test]
fn original_apply_frame_hashes_and_exile_payments() {
    use engine_core::{ObjectId, frames::ApplyFrame, hash::stable_hash};
    let mut frame = ApplyFrame::default();
    assert_eq!(stable_hash(&frame), 16_280_438_955_440_255_062);
    frame.aura_host = true;
    frame.damage_losses.push(3);
    frame.attackers.push(ObjectId(41));
    frame.choosing_defender = true;
    assert_eq!(stable_hash(&frame), 6_916_244_931_293_526_994);
    let mut data = serde_json::to_value(&frame).unwrap();
    assert!(data.get("exiling_pair").is_none());
    data["exiling_pair"] = serde_json::json!([5, 11]);
    let paid: ApplyFrame = serde_json::from_value(data.clone()).unwrap();
    assert_ne!(stable_hash(&paid), stable_hash(&frame));
    assert_eq!(serde_json::to_value(&paid).unwrap(), data);
}
