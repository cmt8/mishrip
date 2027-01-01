//! CR 111, 707. Token creation, copiable values and the objects
//! actually created after replacements.

use super::*;

impl ResolveFrame {
    // CR 707.12, 707.12a. All copies exist before the first cast.
    pub(super) fn exile_copies(&self, st: &mut GameState, cards: Vec<ObjectId>) -> Vec<ObjectId> {
        cards
            .into_iter()
            .filter_map(|original| {
                match execute(
                    st,
                    GameAction::CopyInExile {
                        original,
                        player: self.controller,
                    },
                ) {
                    crate::actions::ActionResult::Moved(id) => Some(id),
                    _ => None,
                }
            })
            .collect()
    }

    /// CR 707.2–4, 704.5k. Read the model once. All objects
    /// gaining world in this batch have held it equally long.
    pub(super) fn copy_group(
        &self,
        st: &mut GameState,
        mut values: crate::copy::Copiable,
        objects: Vec<ObjectId>,
        until_end_of_turn: bool,
    ) {
        values.faces = false;
        let mut first_world = None;
        for object in objects {
            let was_world = st.object(object).world_since.is_some();
            execute(
                st,
                GameAction::BecomeCopy {
                    object,
                    origin: self.object,
                    values: values.clone(),
                    until_end_of_turn,
                },
            );
            if !was_world && let Some(since) = st.object(object).world_since {
                if let Some(first) = first_world {
                    execute(
                        st,
                        GameAction::WorldEnteredTogether {
                            object,
                            since: first,
                        },
                    );
                } else {
                    first_world = Some(since);
                }
            }
        }
    }

    /// The players `r` stands for, in APNAP order (CR 101.4).
    /// The `CreateTokens` events of "create `count` [tapped] tokens": one for each player
    /// who creates them.
    pub(super) fn create_tokens(
        &self,
        st: &GameState,
        k: usize,
        token: alloc::string::String,
        count: Amount,
        who: PlayerRef,
        (tapped, attacking): (bool, bool),
    ) -> Vec<Proposed> {
        let token = st.catalog.find(&token).expect("validated by card-db");
        // CR 111.2: each player who creates tokens owns and controls them; "each player
        // creates …" is one event (APNAP order, CR 101.4) — each player's number counted
        // first, if it is about that player (D-115).
        let players = self.players_apnap(st, k, who);
        self.amounts_for(st, k, &count, players)
            .into_iter()
            .map(|(controller, count)| Self::tokens(token, controller, count, tapped, attacking))
            .collect()
    }

    /// CR 608.2h. Control changes and changes to copiable values
    /// matter until departure, even before the ability stacks.
    pub(super) fn entering_values(&self, st: &GameState) -> Vec<(ObjectId, crate::copy::Copiable)> {
        let top = st
            .stack_object(self.object.expect("started"))
            .expect("resolving copy trigger");
        top.token_group
            .iter()
            .map(|item| {
                let values = if st.still_there(item.object) {
                    crate::copy::token_values(st, item.object)
                } else {
                    item.last
                        .clone()
                        .expect("departing permanent's copiable values")
                };
                (item.object, values)
            })
            .collect()
    }

    /// CR 707.2. Distinguish the original copiable values from
    /// instructions applying to every token in this creation event.
    pub(super) fn copies(
        &self,
        values: crate::copy::Copiable,
        count: u32,
        gains: Vec<card_model::Keyword>,
        (tapped, attacking): (bool, bool),
        creator: PlayerId,
        per_opponent: Option<crate::replacement::PerOpponent>,
    ) -> Proposed {
        let mut event = Self::tokens(values.card, creator, count, false, false);
        if let Proposed::CreateTokens { copy, .. } = &mut event {
            *copy = Some(Box::new(crate::replacement::TokenCopy {
                values: Some(values),
                embalmed: false,
                tapped,
                attacking,
                per_opponent,
                gains,
                source: self.source,
                controller: self.controller,
                card: self.card,
            }));
        }
        event
    }

    pub(super) fn last_copy(&self, st: &GameState, r: ObjRef) -> Option<crate::copy::Copiable> {
        match r {
            ObjRef::This => self.last_source(st)?.copiable.as_deref().cloned(),
            ObjRef::Triggering => self.subject_chars(st)?.copiable.map(|v| *v),
            // CR 608.2h. Only the arrival's own LKI, never that
            // of the permanent that became the graveyard card.
            ObjRef::TriggeringCard if self.subject == self.facts.moved => {
                self.subject_chars(st)?.copiable.map(|v| *v)
            }
            // D-1107. If the attachment left first or together
            // with its host, its last host is still the model.
            ObjRef::Host
                if !st.still_there(self.source)
                    && self.last_source(st)?.attached_to == Some(self.subject?) =>
            {
                self.subject_chars(st)?.copiable.map(|v| *v)
            }
            _ => None,
        }
    }

    /// CR 111.2, 614.16. Include replacement additions to this
    /// creation event, without reselecting existing tokens.
    pub(super) fn created_tokens(st: &GameState, tokens_from: u32) -> Vec<ObjectId> {
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let o = st.object(id);
                o.is_token && o.card_instance.0 >= tokens_from
            })
            .collect()
    }

    /// CR 111.12, 608.2h. Read the source in its current form if
    /// possible, or as it last existed on the battlefield.
    pub(super) fn source_copy(&self, st: &GameState) -> Option<crate::copy::Copiable> {
        if st.still_there(self.source) {
            Some(crate::copy::token_values(st, self.source))
        } else {
            self.last_copy(st, ObjRef::This)
        }
    }

    /// CR 701.71a. Token copies qualify by their current types.
    pub(super) fn jace_tokens(&self, st: &GameState) -> Vec<ObjectId> {
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                if !st.object(id).is_token {
                    return false;
                }
                let c = chars(st, id);
                c.controller == self.controller
                    && c.is(CardType::Planeswalker)
                    && c.has_subtype("Jace")
            })
            .collect()
    }

    /// CR 701.47a, 702.73a: check current control and creature types on
    /// the battlefield, including changeling. This choice doesn't target.
    pub(super) fn armies(&self, st: &GameState) -> Vec<ObjectId> {
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let c = chars(st, id);
                c.controller == self.controller && c.is(CardType::Creature) && c.has_subtype("Army")
            })
            .collect()
    }

    /// CR 603.7c, 608.2c. Append the tokens actually created
    /// to the exile objects identified by this resolution or cost.
    pub(super) fn token_then_departure(
        &mut self,
        k: usize,
        token: alloc::string::String,
        departure: u16,
    ) {
        self.queue_effect(
            k,
            Effect::DelayedTrigger {
                ability: departure,
                window: card_model::DelayWindow::Next,
                objects: Some(ObjRef::Noted),
                one: false,
                player: None,
                amount: None,
                every_time: false,
            },
        );
        self.queue_effect(
            k,
            Effect::Note(Box::new(Effect::CreateToken {
                token,
                count: Amount::Fixed(1),
                who: PlayerRef::You,
            })),
        );
    }
}
