//! Headless integration of mishrip pulls and APNAP game sessions.
//!
//! The host owns the [`Session`] and authenticates each seat. A client receives
//! only its [`SeatView`]. Artwork follows physical cards across zone changes
//! without entering the rules engine, its random stream or its replay hashes.
//!
//! Build a [`PrintingIndex`] from trusted identity data, then resolve each pull
//! against its original product. Combine those entries with [`DeckCard::named`]
//! slots and check format-specific deck rules before starting the session.
//! Read each seat's view after startup and after each successful response.
//! The next successful response replaces the current event batch.

use std::{collections::BTreeMap, fmt, sync::Arc};

use card_model::{CardCatalog, CardDefId};
use engine_core::{
    CardInstanceId, Event, GameConfig, GameState, IllegalResponse, ObjectId, PlayerId, PlayerView,
    Response, SetupError,
    client::{EventView, Seat},
};
use mishrip_core::{Finish, ImageRef, Product, Pull, Rarity, Side};

/// The appearance of one physical pull. Its printing ID is `image.id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printing {
    pub product: String,
    pub image: ImageRef,
    pub finish: Finish,
    pub serial: Option<(u32, u32)>,
    pub oracle_id: String,
}

/// Exact Scryfall printing → Oracle identity → APNAP catalog key mappings.
/// Display names, which can be localized or shared by an art card, are never
/// used to infer a pull's identity.
#[derive(Debug, Default)]
pub struct PrintingIndex {
    oracle_by_printing: BTreeMap<String, String>,
    key_by_oracle: BTreeMap<String, String>,
}

impl PrintingIndex {
    /// Multiple printings can identify the same rules card. Re-registering
    /// identical data is safe. A conflicting row leaves both maps unchanged.
    pub fn register(&mut self, printing_id: &str, oracle_id: &str, key: &str) -> Result<(), Error> {
        if [printing_id, oracle_id, key]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            return Err(Error::EmptyMapping);
        }
        if self
            .oracle_by_printing
            .get(printing_id)
            .is_some_and(|id| id != oracle_id)
        {
            return Err(Error::ConflictingPrinting(printing_id.into()));
        }
        if self.key_by_oracle.get(oracle_id).is_some_and(|k| k != key) {
            return Err(Error::ConflictingOracle(oracle_id.into()));
        }
        self.oracle_by_printing
            .insert(printing_id.into(), oracle_id.into());
        self.key_by_oracle.insert(oracle_id.into(), key.into());
        Ok(())
    }

    /// Resolve a pull's product-local card index. Only registered fronts of
    /// game cards can become deck entries.
    pub fn resolve(&self, product: &Product, pull: &Pull) -> Result<DeckCard, Error> {
        let card = product
            .cards
            .get(pull.card)
            .ok_or(Error::InvalidPull(pull.card))?;
        if card.rarity == Rarity::Extra || card.image.side != Side::Front {
            return Err(Error::NotPlayable(card.image.id.clone()));
        }
        let oracle_id = self
            .oracle_by_printing
            .get(&card.image.id)
            .ok_or_else(|| Error::UnknownPrinting(card.image.id.clone()))?;
        Ok(DeckCard {
            key: self.key_by_oracle[oracle_id].clone(),
            printing: Some(Printing {
                product: product.id.clone(),
                image: card.image.clone(),
                finish: pull.finish,
                serial: pull.serial,
                oracle_id: oracle_id.clone(),
            }),
        })
    }
}

/// One deck slot. Keys survive rebuilding the catalog in a different order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckCard {
    key: String,
    printing: Option<Printing>,
}

impl DeckCard {
    /// An APNAP template slot with no associated pull.
    pub fn named(key: &str) -> Self {
        Self {
            key: key.into(),
            printing: None,
        }
    }

    pub fn printing(&self) -> Option<&Printing> {
        self.printing.as_ref()
    }

    /// Resolve against the match's catalog. The returned ID is local to it.
    pub fn definition(&self, catalog: &CardCatalog) -> Result<CardDefId, Error> {
        let id = catalog
            .find(&self.key)
            .ok_or_else(|| Error::UnknownDefinition(self.key.clone()))?;
        // Synthetic token IDs can live outside the printed catalog.
        if self.key.trim().is_empty()
            || !catalog
                .defs
                .get(id.0 as usize)
                .is_some_and(|def| !def.token && def.face_of.is_none())
        {
            return Err(Error::NotPlayable(self.key.clone()));
        }
        Ok(id)
    }
}

/// A single seat's current projection, including its pending choice, if any.
#[derive(Debug)]
pub struct SeatView<'a> {
    pub player: PlayerView,
    /// Latest successful start or response, redacted for this seat.
    /// The host's replay seed is replaced with zero.
    pub events: &'a [Event],
    /// Only face-up objects currently visible to this seat have artwork.
    pub printings: BTreeMap<ObjectId, &'a Printing>,
}

struct SeatEvents {
    view: EventView,
    latest: Vec<Event>,
}

/// Host-only match state. Never send this or its event redactors to a client.
pub struct Session {
    state: GameState,
    seats: Vec<SeatEvents>,
    printings: BTreeMap<CardInstanceId, Printing>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("pending_player", &self.pending_player())
            .finish_non_exhaustive()
    }
}

impl Session {
    /// Resolve all decks against this game's catalog and run to the first choice.
    pub fn new(
        config: GameConfig,
        catalog: Arc<CardCatalog>,
        decks: &[Vec<DeckCard>],
        seed: u64,
    ) -> Result<Self, Error> {
        let definitions = decks
            .iter()
            .map(|deck| {
                deck.iter()
                    .map(|entry| entry.definition(&catalog))
                    .collect()
            })
            .collect::<Result<Vec<Vec<_>>, Error>>()?;
        let state =
            engine_core::new_game(config, catalog, &definitions, seed).map_err(Error::Setup)?;

        // new_game preserves deck order until start shuffles. The instance
        // survives every change of ObjectId, even for duplicate definitions.
        let mut printings = BTreeMap::new();
        for (deck, library) in decks.iter().zip(&state.zones.libraries) {
            for (entry, &id) in deck.iter().zip(library) {
                if let Some(printing) = entry.printing() {
                    printings.insert(state.object(id).card_instance, printing.clone());
                }
            }
        }
        // Each EventView must observe the opening shuffle and draws.
        let seats = state
            .players
            .iter()
            .map(|player| SeatEvents {
                view: EventView::new(&state, Seat::Player(player.id)),
                latest: Vec::new(),
            })
            .collect();
        let mut session = Self {
            state,
            seats,
            printings,
        };
        let output = engine_core::start(&mut session.state);
        session.redact(&output.truth);
        Ok(session)
    }

    pub fn pending_player(&self) -> Option<PlayerId> {
        self.state.pending.as_ref().map(|decision| decision.player)
    }

    /// Returns `None` for an unknown seat. Reading a batch does not consume it.
    pub fn view(&self, seat: PlayerId) -> Option<SeatView<'_>> {
        let events = &self.seats.get(seat.index())?.latest;
        let player = engine_core::player_view(&self.state, seat);
        let printings = self.visible_printings(&player);
        Some(SeatView {
            player,
            events,
            printings,
        })
    }

    fn visible_printings(&self, player: &PlayerView) -> BTreeMap<ObjectId, &Printing> {
        // Start with the seat's projection. An ID referenced only by a target,
        // choice or earlier event is not permission to look up its artwork.
        let objects = player
            .hand
            .iter()
            .chain(&player.battlefield)
            .chain(&player.phased_out)
            .chain(&player.exile)
            .chain(&player.command)
            .chain(&player.revealed)
            .chain(player.players.iter().flat_map(|p| {
                p.graveyard
                    .iter()
                    .chain(&p.library_top)
                    .chain(p.hand.iter().flatten())
                    .chain(p.library.iter().flatten())
            }))
            .filter(|obj| !obj.token && obj.face_down.is_none())
            .map(|obj| obj.id);
        let spells = player
            .stack
            .iter()
            .filter(|obj| {
                obj.face_down.is_none() && obj.ability.is_none() && obj.ability_of.is_none()
            })
            .map(|obj| obj.id);
        objects
            .chain(spells)
            .filter_map(|id| {
                let obj = self.state.objects.get(&id)?;
                if obj.is_token || obj.face_down.is_some() {
                    return None;
                }
                self.printings
                    .get(&obj.card_instance)
                    .map(|printing| (id, printing))
            })
            .collect()
    }

    /// Rejected answers leave both the pending choice and the event batch intact.
    pub fn respond(&mut self, seat: PlayerId, response: Response) -> Result<(), Error> {
        let expected = self
            .pending_player()
            .ok_or(Error::Illegal(IllegalResponse::NoPendingDecision))?;
        if seat != expected {
            return Err(Error::WrongSeat {
                expected,
                got: seat,
            });
        }
        let output = engine_core::step(&mut self.state, response).map_err(Error::Illegal)?;
        self.redact(&output.truth);
        Ok(())
    }

    fn redact(&mut self, truth: &[Event]) {
        for seat in &mut self.seats {
            seat.latest = seat.view.redact(truth);
            // EventView retains the replay seed. Sharing it would let a
            // player predict shuffles, even with every draw ID redacted.
            for event in &mut seat.latest {
                if let Event::GameStarted { seed, .. } = event {
                    *seed = 0;
                }
            }
        }
    }

    /// Fingerprints of the complete event log and final state, in that order.
    pub fn final_hashes(&self) -> Option<(u64, u64)> {
        self.state
            .is_over()
            .then(|| (self.state.log_hash, self.state.state_hash()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    EmptyMapping,
    ConflictingPrinting(String),
    ConflictingOracle(String),
    InvalidPull(usize),
    UnknownPrinting(String),
    UnknownDefinition(String),
    NotPlayable(String),
    Setup(SetupError),
    WrongSeat { expected: PlayerId, got: PlayerId },
    Illegal(IllegalResponse),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyMapping => {
                f.write_str("printing ID, Oracle ID and catalog key are required")
            }
            Self::ConflictingPrinting(id) => write!(f, "conflicting Oracle IDs for printing {id}"),
            Self::ConflictingOracle(id) => write!(f, "conflicting keys for Oracle ID {id}"),
            Self::InvalidPull(i) => write!(f, "product has no card at index {i}"),
            Self::UnknownPrinting(id) => write!(f, "unmapped printing {id}"),
            Self::UnknownDefinition(key) => write!(f, "unknown catalog key {key:?}"),
            Self::NotPlayable(id) => write!(f, "{id:?} cannot be a deck entry"),
            Self::Setup(err) => write!(f, "game setup failed: {err}"),
            Self::WrongSeat { expected, got } => {
                write!(f, "expected {expected:?}, received {got:?}")
            }
            Self::Illegal(err) => write!(f, "illegal response: {err}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Setup(err) => Some(err),
            Self::Illegal(err) => Some(err),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
