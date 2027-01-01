//! CR 701.3, 607.2d. The controller chooses as the attachment
//! happens. Keep both answers off the permanents until all players
//! have chosen. Timestamp order and APNAP choice order can differ.

use super::{ApplyFrame, ChoiceKind, Flow, Frame, Input, OptionDesc};
use crate::actions::{GameAction, execute};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{Characteristics, chars};
use crate::objects::{LinkedChoice, LinkedValue};
use crate::replacement::Proposed;
use crate::stack::Target;
use crate::state::GameState;
use crate::zones::Zone;
use alloc::{boxed::Box, vec::Vec};
use card_model::{AbilityDef, AbilityId, CardDefId, CardType, ChoiceOf};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct AttachmentRequest {
    index: u32,
    source: ObjectId,
    player: PlayerId,
    ability: AbilityId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum AttachmentPlan {
    Move(Vec<(ObjectId, ObjectId)>),
    Enter {
        batch: Box<ApplyFrame>,
        first_private: u32,
        graves: Vec<(PlayerId, Vec<crate::CardInstanceId>)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentFrame {
    after: AttachmentPlan,
    pending: Vec<AttachmentRequest>,
    choices: Vec<(u32, PlayerId, LinkedChoice)>,
    name: Option<CardDefId>,
}

fn request(
    st: &GameState,
    i: usize,
    source: ObjectId,
    c: &Characteristics,
) -> Option<AttachmentRequest> {
    let ability = c
        .abilities
        .iter()
        .copied()
        .find(|&a| matches!(st.catalog.ability(a), AbilityDef::ChooseAsAttached))?;
    st.in_game(c.controller).then_some(AttachmentRequest {
        index: i as u32,
        source,
        player: c.controller,
        ability: st.catalog.printed_ability(ability),
    })
}

impl AttachmentFrame {
    fn start(st: &GameState, mut pending: Vec<AttachmentRequest>, after: AttachmentPlan) -> Frame {
        let order = st.apnap_order();
        pending.sort_by_key(|r| order.iter().position(|p| *p == r.player));
        pending.reverse();
        Frame::AsAttached(Box::new(Self {
            pending,
            after,
            choices: Vec::new(),
            name: None,
        }))
    }

    /// CR 701.3b. A failed attachment never makes new choices.
    pub(super) fn one(
        st: &mut GameState,
        id: ObjectId,
        host: ObjectId,
        walker: bool,
    ) -> Option<Frame> {
        if crate::attach::can_move(st, id, host, walker) {
            Self::moving(st, alloc::vec![(id, host)])
        } else {
            None
        }
    }

    /// The caller has verified attachment legality for the whole group.
    pub(super) fn moving(
        st: &mut GameState,
        attachments: Vec<(ObjectId, ObjectId)>,
    ) -> Option<Frame> {
        let pending: Vec<_> = attachments
            .iter()
            .enumerate()
            .filter_map(|(i, &(id, host))| {
                if st.object(id).attached_to == Some(host) {
                    return None;
                }
                let ask = request(st, i, id, &chars(st, id))?;
                chars(st, host).is(CardType::Creature).then_some(ask)
            })
            .collect();
        if pending.is_empty() {
            execute(st, GameAction::AttachTogether { attachments });
            None
        } else {
            Some(Self::start(st, pending, AttachmentPlan::Move(attachments)))
        }
    }

    /// CR 614.12. Use the characteristics after replacements and copy choices.
    pub(super) fn entering(
        st: &mut GameState,
        batch: ApplyFrame,
        first_private: usize,
        graves: Vec<(PlayerId, Vec<crate::CardInstanceId>)>,
    ) -> Flow {
        let pending: Vec<_> = batch
            .ready
            .iter()
            .enumerate()
            .filter_map(|(i, event)| {
                let host = match event {
                    Proposed::Move {
                        to: Zone::Battlefield,
                        attach_to: Some(Target::Object(host)),
                        ..
                    }
                    | Proposed::TokenEnters {
                        attach_to: Some(Target::Object(host)),
                        ..
                    } => *host,
                    _ => return None,
                };
                let (c, facts) = crate::replacement::as_it_would_exist(st, event)?;
                let source = match event {
                    Proposed::Move { object, .. } => *object,
                    _ => facts.id,
                };
                let ask = request(st, i, source, &c)?;
                crate::attach::may_equip(st, facts.id, &c, host).then_some(ask)
            })
            .collect();
        if pending.is_empty() {
            return batch.commit(st, first_private, graves, &[]);
        }
        Flow::then(Self::start(
            st,
            pending,
            AttachmentPlan::Enter {
                batch: Box::new(batch),
                first_private: first_private as u32,
                graves,
            },
        ))
    }

    pub(super) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        if let Some(answer) = input {
            match answer.picked_one() {
                Some(OptionDesc::CardName { name }) => {
                    self.name = Some(st.catalog.card_name_ids(false)[name.as_str()])
                }
                Some(&OptionDesc::CreatureType { name: kind }) => {
                    let r = self.pending.pop().expect("pending attachment");
                    let value = LinkedValue::EquipmentIdentity {
                        name: self.name.take(),
                        kind,
                    };
                    self.choices.push((
                        r.index,
                        r.player,
                        LinkedChoice {
                            ability: r.ability,
                            value,
                        },
                    ));
                }
                _ => unreachable!("attachment menu"),
            }
        }
        if let Some(r) = self.pending.last() {
            let player = r.player;
            if self.name.is_none() {
                let names: Vec<_> = st
                    .catalog
                    .card_name_ids(false)
                    .into_iter()
                    .filter(|&(_, id)| st.catalog.get(id).has_type(CardType::Creature))
                    .map(|(name, _)| OptionDesc::CardName { name: name.into() })
                    .collect();
                if !names.is_empty() {
                    return Flow::ask_one(
                        Frame::AsAttached(Box::new(self)),
                        player,
                        ChoiceKind::ChooseCardName,
                        names,
                    );
                }
                // The public catalog can contain only token creatures.
                // The independent type choice still has legal answers.
            }
            let what = ChoiceOf::CreatureType;
            let kind = ChoiceKind::Choose {
                object: r.source,
                ability: Some(r.ability),
                what,
            };
            return Flow::ask_one(
                Frame::AsAttached(Box::new(self)),
                player,
                kind,
                // Keep both menus independent of cards in hidden zones.
                card_model::CreatureType::all()
                    .map(|name| OptionDesc::CreatureType { name })
                    .collect(),
            );
        }
        match self.after {
            AttachmentPlan::Move(attachments) => {
                execute(
                    st,
                    GameAction::AttachWithChoices {
                        attachments,
                        choices: self.choices,
                    },
                );
                Flow::done()
            }
            AttachmentPlan::Enter {
                batch,
                first_private,
                graves,
            } => batch.commit(st, first_private as usize, graves, &self.choices),
        }
    }
}
