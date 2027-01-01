//! CR 400.6, 401.4. Coordinate destination and ordering decisions before a batch is performed.

use super::*;

impl ApplyFrame {
    /// Components in public top-to-bottom order before separation.
    pub(super) fn split_parts(
        st: &GameState,
        event: &Proposed,
        requested: ObjectId,
    ) -> Option<SplitParts> {
        let Proposed::Move {
            object,
            to,
            position,
            meld,
            ..
        } = *event
        else {
            return None;
        };
        if object != requested {
            return None;
        }
        let zone = match meld {
            Some(crate::meld::MeldMove::Command { other_to, .. }) => other_to,
            Some(crate::meld::MeldMove::CardsExiled { .. }) => Zone::Exile,
            _ => to,
        };
        if !matches!(zone, Zone::Exile | Zone::Library | Zone::Graveyard) {
            return None;
        }
        let o = st.object(object);
        // The exiling player or owner may be ordering someone else's
        // face-down permanents. Do not identify them in the prompt.
        let viewer = if zone == Zone::Exile {
            st.stack.last().map_or(o.owner, |s| s.controller)
        } else {
            o.owner
        };
        let sees = controller_of(st, object) == viewer;
        let mut parts = Vec::new();
        for part in core::iter::once(crate::objects::MergedPart::of(o)).chain(o.remaining_parts()) {
            if st
                .component_destination(part.is_token, part.instance, (to, position), meld)
                .0
                == zone
            {
                let name = (sees || part.face_down.is_none()).then_some(part.card);
                parts.push((part.instance, name));
            }
        }
        Some((zone, parts))
    }

    /// Choose final destinations and component order before making
    /// any move visible. Deal with damage results before library order.
    pub(super) fn finish_replacements(mut self, st: &mut GameState) -> Flow {
        if let Some(ids) = self.entry_copies.take() {
            execute(
                st,
                GameAction::EndEntryCopies {
                    ids: ids.iter().copied().collect(),
                },
            );
        }
        // CR 400.6. A lethal source may go to its owner's graveyard
        // or to exile. Choose after replacements, before any moves.
        while !self.loss_exiles.is_empty() {
            let object = self.loss_exiles.remove(0);
            let mut options = Vec::new();
            for event in &self.ready {
                if let Proposed::Move { object: id, to, .. } = event
                    && *id == object
                {
                    let option = OptionDesc::MoveTo { zone: *to };
                    if !options.contains(&option) {
                        options.push(option);
                    }
                }
            }
            if options.len() > 1 {
                return Flow::ask_one(
                    Frame::Apply(self),
                    controller_of(st, object),
                    ChoiceKind::ChooseDestination { object },
                    options,
                );
            }
        }
        let graves = graveyards::groups(st, &self.ready);
        if let Some(flow) = self.order_components(st, &graves) {
            return flow;
        }
        if let Some(flow) = self.prepare_damage_losses(st) {
            return flow;
        }
        // CR 401.4. Order only discards whose final destination
        // after all replacements is the top of the library.
        let mut num_orders = 0;
        if self.ready.len() > 1 {
            let mut tops = BTreeMap::<PlayerId, Vec<OptionDesc>>::new();
            for e in &self.ready {
                if let Proposed::Move {
                    object,
                    to: Zone::Library,
                    position: crate::zones::LibraryPosition::Top,
                    shuffle: false,
                    cause,
                    ..
                } = *e
                    && cause.effect_discard()
                {
                    tops.entry(st.object(object).owner)
                        .or_default()
                        .push(OptionDesc::Card { card: object });
                }
            }
            if tops.values().any(|options| options.len() > 1) {
                for player in st.turn_order_from(st.turn.active) {
                    let Some(options) = tops.remove(&player).filter(|v| v.len() > 1) else {
                        continue;
                    };
                    num_orders += 1;
                    let OptionDesc::Card { card } = options[0] else {
                        unreachable!()
                    };
                    if !self.zone_orders.iter().any(|(p, ids)| {
                        *p == player && ids.contains(&st.object(card).card_instance)
                    }) {
                        return Flow::ask(
                            Frame::Apply(self),
                            player,
                            ChoiceKind::ScryOrder,
                            Primitive::Order,
                            options,
                        );
                    }
                }
            }
        }
        let first_private = self.zone_orders.len() - num_orders;
        crate::frames::AttachmentFrame::entering(st, self, first_private, graves)
    }

    fn order_components(
        &mut self,
        st: &GameState,
        graves: &[(PlayerId, Vec<crate::CardInstanceId>)],
    ) -> Option<Flow> {
        let joint_order = |owner| graves.iter().any(|(p, _)| *p == owner);
        // CR 731.3a–b, 903.9c. Only order the components going
        // together. A commander may be going to a different zone.
        for event in &self.ready {
            if let Proposed::Move { object, .. } = event
                && let Some(o) = st.objects.get(object)
                && !o.merged.is_empty()
                && !self
                    .component_orders
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .any(|order| order.object == *object)
                && let Some((zone, parts)) = Self::split_parts(st, event, *object)
                && !(zone == Zone::Graveyard && joint_order(o.owner))
                && parts.len() > 1
            {
                let chooser = if zone == Zone::Exile {
                    st.stack.last().map_or(o.owner, |s| s.controller)
                } else {
                    o.owner
                };
                if st.in_game(chooser) {
                    let options = parts
                        .into_iter()
                        .enumerate()
                        .map(|(i, (_, card))| OptionDesc::CardName {
                            name: card.map_or_else(
                                || alloc::format!("Face-down component {}", i + 1),
                                |card| st.catalog.get(card).name.clone(),
                            ),
                        })
                        .collect();
                    let kind = ChoiceKind::OrderMeld {
                        object: *object,
                        zone,
                    };
                    return Some(Flow::ask(
                        self.suspend(),
                        chooser,
                        kind,
                        Primitive::Order,
                        options,
                    ));
                }
            }
        }
        // CR 713.8a–b. Decide after replacements, before anyone can
        // see a card in a new zone. Order only the final two fronts.
        for event in &self.ready {
            if let Proposed::Move {
                object,
                to,
                meld: None,
                ..
            } = event
                && matches!(to, Zone::Library | Zone::Graveyard | Zone::Exile)
                && let Some(o) = st.objects.get(object)
                && o.merged.is_empty()
                && !(*to == Zone::Graveyard && joint_order(o.owner))
                && let Some(part) = o.meld
            {
                let chooser = if *to == Zone::Exile {
                    st.stack.last().map_or(o.owner, |s| s.controller)
                } else {
                    o.owner
                };
                if !st.in_game(chooser) {
                    continue;
                }
                let options = [o.card, part.card]
                    .into_iter()
                    .map(|c| OptionDesc::CardName {
                        name: st.catalog.get(c).name.clone(),
                    })
                    .collect();
                let kind = ChoiceKind::OrderMeld {
                    object: *object,
                    zone: *to,
                };
                return Some(Flow::ask(
                    self.suspend(),
                    chooser,
                    kind,
                    Primitive::Order,
                    options,
                ));
            }
        }
        None
    }
}
