//! File compatibility for both desktop and terminal games (D-2192, D-2193).
//! The format version, CR date and resulting hashes answer different questions.

use crate::{GameRecord, HarnessError, PRECON_DECKS, Setup, panic_message};
use engine_core::{CR_VERSION, DecisionVersion, Event, GameState, Response};
use serde::{Deserialize, Serialize};

/// Version 1 is the original JSON without a format number.
const LEGACY: u32 = 1;
/// Version 2 added endpoint hashes. Version 3 also records the decision protocol.
const HASHED: u32 = 2;
pub const REPLAY_FORMAT: u32 = 3;
fn legacy() -> u32 {
    LEGACY
}
fn is_legacy(version: &u32) -> bool {
    *version == LEGACY
}

/// A saved decision, which may be in the middle of a game.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    decision_version: Option<DecisionVersion>,
    response_count: usize,
    log_hash: u64,
    state_hash: u64,
}

/// A recorded game. Read files with [`Replay::from_json`] and
/// verify the complete recorded prefix before continuing play.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "ReplayInput")]
pub struct Replay {
    #[serde(skip_serializing_if = "is_legacy")]
    format_version: u32,
    pub cr_version: String,
    pub setup: Setup,
    pub seed: u64,
    pub responses: Vec<Response>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checkpoint: Option<Checkpoint>,
}

// Preserve the distinction between an explicit choice and an older file
// that omitted either the setup or the order of its preconstructed decks.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyPrecon {
    players: u8,
}

#[derive(Default, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum SetupField {
    Legacy {
        #[serde(rename = "Precon")]
        precon: LegacyPrecon,
    },
    Explicit(Setup),
    #[default]
    #[serde(skip)]
    Missing,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayInput {
    #[serde(default = "legacy")]
    format_version: u32,
    cr_version: String,
    #[serde(default)]
    setup: SetupField,
    seed: u64,
    responses: Vec<Response>,
    checkpoint: Option<Checkpoint>,
}

impl TryFrom<ReplayInput> for Replay {
    type Error = HarnessError;

    fn try_from(input: ReplayInput) -> Result<Self, HarnessError> {
        check_version(input.format_version)?;
        let setup = match (input.format_version, input.setup) {
            (_, SetupField::Explicit(setup)) => setup,
            (LEGACY, SetupField::Missing) => Setup::M0Vanilla,
            (LEGACY, SetupField::Legacy { precon }) => Setup::Precon {
                players: precon.players,
                decks: crate::precon_seats(),
            },
            (_, SetupField::Missing) => return Err(incompatible("Missing replay setup.")),
            (_, SetupField::Legacy { .. }) => return Err(incompatible("Missing precon decks.")),
        };
        let replay = Self {
            format_version: input.format_version,
            cr_version: input.cr_version,
            setup,
            seed: input.seed,
            responses: input.responses,
            checkpoint: input.checkpoint,
        };
        replay.check_header()?;
        Ok(replay)
    }
}

fn incompatible(message: impl Into<String>) -> HarnessError {
    HarnessError::IncompatibleReplay(message.into())
}

fn check_version(version: u32) -> Result<(), HarnessError> {
    if version > REPLAY_FORMAT {
        Err(incompatible(format!(
            "Replay format {version} is newer than supported format {REPLAY_FORMAT}. Use a newer build."
        )))
    } else if version < LEGACY {
        Err(incompatible(format!(
            "Replay format {version} is too old. Supported formats are {LEGACY} through {REPLAY_FORMAT}."
        )))
    } else {
        Ok(())
    }
}

impl Replay {
    fn recorded(
        setup: Setup,
        decision_version: DecisionVersion,
        seed: u64,
        responses: Vec<Response>,
        log_hash: u64,
        state_hash: u64,
    ) -> Self {
        Self {
            format_version: REPLAY_FORMAT,
            cr_version: CR_VERSION.into(),
            setup,
            seed,
            checkpoint: Some(Checkpoint {
                decision_version: Some(decision_version),
                response_count: responses.len(),
                log_hash,
                state_hash,
            }),
            responses,
        }
    }

    /// Record the exact endpoint, including its pending choice if unfinished.
    pub fn save(setup: Setup, st: &GameState, responses: Vec<Response>) -> Self {
        Self::recorded(
            setup,
            st.config.decision_version,
            st.seed,
            responses,
            st.log_hash,
            st.state_hash(),
        )
    }

    /// Read just the number before decoding unknown future setup or response
    /// variants. Every consumer also checks metadata before creating a game.
    pub fn from_json(text: &str) -> Result<Self, HarnessError> {
        #[derive(Deserialize)]
        struct Header {
            #[serde(default = "legacy")]
            format_version: u32,
        }
        let invalid = |e| incompatible(format!("Invalid replay JSON: {e}"));
        let header: Header = serde_json::from_str(text).map_err(invalid)?;
        check_version(header.format_version)?;
        serde_json::from_str(text).map_err(invalid)
    }

    fn check_header(&self) -> Result<(), HarnessError> {
        check_version(self.format_version)?;
        if self.cr_version != CR_VERSION {
            return Err(incompatible(format!(
                "The replay uses rules {}. This build uses {CR_VERSION}. Open it with a build for the recorded rules.",
                self.cr_version
            )));
        }
        let players = self.setup.players();
        if !(2..=8).contains(&players) {
            return Err(incompatible(format!(
                "Invalid replay setup with {players} players. Expected 2 through 8."
            )));
        }
        if let Setup::Precon { decks, .. } = self.setup
            && let Some(&index) = decks
                .iter()
                .find(|&&index| usize::from(index) >= PRECON_DECKS.len())
        {
            return Err(incompatible(format!(
                "Unknown precon deck index {index} in replay setup."
            )));
        }
        match (self.format_version, &self.checkpoint) {
            (LEGACY, None) => Ok(()),
            (HASHED | REPLAY_FORMAT, Some(end))
                if end.decision_version.is_some() == (self.format_version == REPLAY_FORMAT) =>
            {
                if end.response_count == self.responses.len() {
                    Ok(())
                } else {
                    Err(incompatible(format!(
                        "Replay checkpoint expects {} responses, but the file contains {}.",
                        end.response_count,
                        self.responses.len()
                    )))
                }
            }
            _ => Err(incompatible(format!(
                "Replay checkpoint does not match format {}.",
                self.format_version
            ))),
        }
    }

    /// A missing local catalog or a deck that no longer loads must not replace
    /// the current game with a partially restored one.
    fn initial_state(&self) -> Result<GameState, HarnessError> {
        self.check_header()?;
        let version = self
            .checkpoint
            .as_ref()
            .and_then(|saved| saved.decision_version)
            .unwrap_or(DecisionVersion::V1);
        std::panic::catch_unwind(|| self.setup.game_with_decision_version(self.seed, version))
            .map_err(|err| {
                incompatible(format!(
                    "Cannot rebuild replay setup {}. {}",
                    self.setup.label(),
                    panic_message(&err)
                ))
            })
    }

    // Only after the complete stream has been played legally. Legacy files
    // have no recorded hashes, so we can only check their legality.
    fn check_checkpoint(&self, st: &GameState) -> Result<(), HarnessError> {
        if let Some(end) = &self.checkpoint {
            let actual = st.state_hash();
            if end.log_hash != st.log_hash || end.state_hash != actual {
                return Err(incompatible(format!(
                    "Replay diverged after {} responses. Expected event/state hashes {:016x}/{:016x}, got {:016x}/{actual:016x}. Check the engine and card data versions.",
                    end.response_count, end.log_hash, end.state_hash, st.log_hash
                )));
            }
        }
        Ok(())
    }

    /// Play the whole stream to check legality and any recorded hashes.
    /// Return its starting state so clients can reconstruct their agents
    /// and per-seat history while applying the recorded answers.
    pub fn verified_start(&self) -> Result<GameState, HarnessError> {
        let start = self.initial_state()?;
        let mut check = start.clone();
        feed_with(&mut check, &self.responses, drop)?;
        self.check_checkpoint(&check)?;
        Ok(start)
    }
}

impl GameRecord {
    pub fn replay(&self) -> Replay {
        Replay::recorded(
            self.setup,
            self.decision_version,
            self.seed,
            self.responses.clone(),
            self.log_hash,
            self.state_hash,
        )
    }
}

// Watching from the beginning only needs the endpoint hashes. Discard
// each batch immediately instead of keeping the entire event log in memory.
fn feed_with(
    st: &mut GameState,
    responses: &[Response],
    mut emit: impl FnMut(Vec<Event>),
) -> Result<(), HarnessError> {
    let mut out = engine_core::start(st);
    emit(out.truth);
    for (at, response) in responses.iter().enumerate() {
        if out.next.is_none() {
            return Err(HarnessError::ReplayEndedEarly { at });
        }
        out = engine_core::step(st, response.clone())
            .map_err(|err| HarnessError::Illegal { at, err })?;
        emit(out.truth);
    }
    Ok(())
}

/// Feed `responses` to `st` (which must be suspended or freshly created), returning all
/// events emitted, including those from `start` if the game had not started.
pub fn feed(st: &mut GameState, responses: &[Response]) -> Result<Vec<Event>, HarnessError> {
    let mut events = Vec::new();
    feed_with(st, responses, |batch| events.extend(batch))?;
    Ok(events)
}

/// Rebuild a recording to its saved decision or to game end.
pub fn run_replay(replay: &Replay) -> Result<(GameState, Vec<Event>), HarnessError> {
    let mut st = replay.initial_state()?;
    let events = feed(&mut st, &replay.responses)?;
    replay.check_checkpoint(&st)?;
    Ok((st, events))
}
