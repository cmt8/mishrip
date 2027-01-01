//! CR 123.5c. A single public destination receives all the name
//! stickers, independently of the relative order of departing cards.
use super::{ApplyFrame, ChoiceKind, Flow, Frame, Input, OptionDesc, Response};
use crate::objects::{LinkedChoice, MergedPart};
use crate::replacement::{MoveCause, Proposed};
use crate::{CardInstanceId, GameState, ObjectId, PlayerId, zones::Zone};
use alloc::{boxed::Box, collections::BTreeMap, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StickerDeparture {
    source: ObjectId,
    owner: PlayerId,
    parts: Vec<(CardInstanceId, Option<card_model::CardDefId>)>,
}

impl StickerDeparture {
    fn for_event(st: &GameState, e: &Proposed) -> Option<Self> {
        let Proposed::Move {
            object,
            to,
            position,
            meld,
            ..
        } = *e
        else {
            return None;
        };
        let o = st.objects.get(&object)?;
        if !matches!(o.zone, Zone::Battlefield | Zone::PhasedOut)
            || o.name_stickers.is_empty()
            || (o.meld.is_none() && o.merged.is_empty())
            || !st.in_game(o.owner)
        {
            return None;
        }
        let sees =
            o.zone == Zone::Battlefield && crate::layers::controller_of(st, object) == o.owner;
        let parts = core::iter::once(MergedPart::of(o))
            .chain(o.remaining_parts())
            .filter(|part| {
                crate::stickers::retains(
                    st.component_destination(part.is_token, part.instance, (to, position), meld)
                        .0,
                )
            })
            .map(|p| {
                let visible = sees || (o.face_down.is_none() && p.face_down.is_none());
                (p.instance, visible.then_some(p.card))
            })
            .collect();
        Some(Self {
            source: object,
            owner: o.owner,
            parts,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerSplitFrame {
    batch: Box<ApplyFrame>,
    first_private: u32,
    graves: Vec<(PlayerId, Vec<CardInstanceId>)>,
    attachments: Vec<(u32, PlayerId, LinkedChoice)>,
    pending: Vec<StickerDeparture>,
    recipients: BTreeMap<ObjectId, CardInstanceId>,
}

impl ApplyFrame {
    pub(super) fn commit(
        self,
        st: &mut GameState,
        first_private: usize,
        graves: Vec<(PlayerId, Vec<CardInstanceId>)>,
        attachments: &[(u32, PlayerId, LinkedChoice)],
    ) -> Flow {
        let mut recipients = BTreeMap::new();
        let mut pending = Vec::new();
        if !st.config.name_sticker_sheets.is_empty() {
            // CR 800.4a. When a player leaves, control effects end
            // before the remaining objects they control are exiled.
            // Preview this rare batch to learn which split permanents
            // actually leave. This runs after all replacements and
            // consumes neither decisions nor the live random stream.
            let mut exits = Vec::new();
            if self
                .ready
                .iter()
                .any(|e| matches!(e, Proposed::LoseGame { .. }))
                && st.objects.values().any(|o| {
                    !o.name_stickers.is_empty() && (o.meld.is_some() || !o.merged.is_empty())
                })
            {
                let mut preview = st.clone();
                let mark = preview.out.len();
                self.clone().perform_ready(
                    &mut preview,
                    first_private,
                    graves.clone(),
                    attachments,
                    &recipients,
                );
                for event in &preview.out[mark..] {
                    if let crate::Event::ZoneChange {
                        old,
                        from: Zone::Battlefield,
                        to: Zone::Exile,
                        ..
                    } = *event
                        && !self
                            .ready
                            .iter()
                            .any(|e| matches!(e,Proposed::Move{object,..} if *object==old))
                    {
                        exits.push(Proposed::moving(old, Zone::Exile, MoveCause::Rule));
                    }
                }
            }
            for split in self
                .ready
                .iter()
                .chain(&exits)
                .filter_map(|e| StickerDeparture::for_event(st, e))
            {
                match split.parts.as_slice() {
                    [] => {}
                    [(id, _)] => {
                        recipients.insert(split.source, *id);
                    }
                    _ => pending.push(split),
                }
            }
        }
        if pending.is_empty() {
            return self.perform_ready(st, first_private, graves, attachments, &recipients);
        }
        let order = st.apnap_order();
        pending.sort_by_key(|p| order.iter().position(|&s| s == p.owner));
        pending.reverse();
        Flow::then(Frame::SeparateStickers(Box::new(StickerSplitFrame {
            batch: Box::new(self),
            first_private: first_private as u32,
            graves,
            attachments: attachments.to_vec(),
            pending,
            recipients,
        })))
    }
}

impl StickerSplitFrame {
    pub(super) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        if let Some(i) = input {
            let Response::Pick(indices) = i.response else {
                unreachable!("sticker recipient")
            };
            let p = self.pending.pop().expect("pending sticker assignment");
            self.recipients.insert(p.source, p.parts[indices[0]].0);
        }
        if let Some(p) = self.pending.last() {
            let player = p.owner;
            let kind = ChoiceKind::ChooseStickerComponent { object: p.source };
            let options = p
                .parts
                .iter()
                .enumerate()
                .map(|(i, &(_, id))| OptionDesc::CardName {
                    name: alloc::format!(
                        "{} · {}",
                        i + 1,
                        id.map_or("Face-down component", |c| st.catalog.get(c).name.as_str())
                    ),
                })
                .collect();
            return Flow::ask_one(
                Frame::SeparateStickers(Box::new(self)),
                player,
                kind,
                options,
            );
        }
        self.batch.perform_ready(
            st,
            self.first_private as usize,
            self.graves,
            &self.attachments,
            &self.recipients,
        )
    }
}
