//! CR 701.3. Recheck eligible attachment hosts as choices resolve.

use super::*;
use crate::frames::AttachmentFrame;

pub(super) fn pause(next: Option<Frame>) -> Progress {
    match next {
        Some(frame) => Break(Pause::push(frame)),
        None => Continue(()),
    }
}

impl ResolveFrame {
    pub(super) fn resume_unattach(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        host: Option<ObjectId>,
        keyword: Keyword,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked().into_iter().next() else {
                return Continue(());
            };
            if let Some(id) = host {
                execute(st, GameAction::Unattach { object: *card });
                if !st.object(id).tapped {
                    execute(
                        st,
                        GameAction::TapByEffect {
                            player: p,
                            objects: vec![id],
                        },
                    );
                }
                execute(
                    st,
                    GameAction::AddContinuous {
                        source: self.source,
                        controller: p,
                        affected: vec![id],
                        effects: vec![ContinuousEffect::AddKeywords(vec![keyword])],
                        until_end_of_turn: true,
                        card: self.card,
                    },
                );
            } else {
                self.work.push(Work::Unattach {
                    host: Some(*card),
                    keyword,
                });
            }
            return Continue(());
        }
        // CR 301.5d. Only the creature's controller matters.
        let mut eligible = Vec::new();
        for &id in &st.zones.battlefield {
            let Some(creature) = st.object(id).attached_to else {
                continue;
            };
            if !st.still_there(creature) || !chars(st, id).has_subtype("Equipment") {
                continue;
            }
            if let Some(chosen) = host {
                if chosen == creature {
                    eligible.push(OptionDesc::Card { card: id });
                }
            } else {
                let c = chars(st, creature);
                let option = OptionDesc::Card { card: creature };
                if c.controller == p && c.is(CardType::Creature) && !eligible.contains(&option) {
                    eligible.push(option);
                }
            }
        }
        if eligible.is_empty() {
            return Continue(());
        }
        if host.is_none()
            && let [OptionDesc::Card { card }] = eligible.as_slice()
        {
            self.work.push(Work::Unattach {
                host: Some(*card),
                keyword,
            });
            return Continue(());
        }
        self.work.push(Work::Unattach { host, keyword });
        Break(Pause::Ask(
            p,
            ChoiceKind::UnattachEquipment { host },
            Primitive::PickN { min: 0, max: 1 },
            eligible,
        ))
    }

    pub(super) fn resume_assign_attachments(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut remaining: Vec<ObjectId>,
        mut chosen: Vec<(ObjectId, ObjectId)>,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        // CR 608.2d, 608.2f. No attachment changes until
        // every choice has been made from this same view.
        while let Some(&object) = remaining.last() {
            if let Some(inp) = input.take() {
                if let [host] = picked_cards(&inp).as_slice() {
                    chosen.push((object, *host));
                }
            } else {
                let options: Vec<_> = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller == p
                            && c.is(CardType::Creature)
                            && st.object(object).attached_to != Some(id)
                            && crate::attach::may_attach(st, object, id)
                    })
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                if !options.is_empty() {
                    self.work
                        .push(Work::AssignAttachments { remaining, chosen });
                    return Break(Pause::Ask(
                        p,
                        ChoiceKind::ChooseAttachmentHost { object },
                        Primitive::PickN { min: 0, max: 1 },
                        options,
                    ));
                }
            }
            remaining.pop();
        }
        if chosen.is_empty() {
            return Continue(());
        }
        if let Some(inp) = input.take() {
            chosen = inp.order().iter().map(|&i| chosen[i]).collect();
        } else if chosen.len() > 1 {
            let options = chosen
                .iter()
                .map(|&(card, _)| OptionDesc::Card { card })
                .collect();
            self.work
                .push(Work::AssignAttachments { remaining, chosen });
            return Break(Pause::Ask(
                p,
                ChoiceKind::OrderAttachments,
                Primitive::Order,
                options,
            ));
        }
        pause(AttachmentFrame::moving(st, chosen))
    }

    /// CR 608.2d, 701.3. Choose a controlled host, even one to
    /// which no Equipment can move. This choice does not target.
    pub(super) fn choose_equipment_bearer(
        &mut self,
        st: &GameState,
        input: &mut Option<Input>,
        hosts: Vec<ObjectId>,
    ) -> Progress {
        if !st.in_game(self.controller) || hosts.is_empty() {
            return Continue(());
        }
        let host = if let Some(inp) = input.take() {
            let Some(&OptionDesc::Card { card }) = inp.picked_one() else {
                return Continue(());
            };
            card
        } else if let [id] = hosts.as_slice() {
            *id
        } else {
            let options = hosts
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::ChooseEquipmentBearer(hosts));
            return Break(Pause::AskOne(
                self.controller,
                ChoiceKind::ChooseCards,
                options,
            ));
        };
        self.work.push(Work::AttachAny {
            host,
            auras: false,
            equipment: true,
        });
        Continue(())
    }

    pub(super) fn resume_attach_any(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
    ) -> Progress {
        let (host, auras, equipment, mandatory) = match item {
            Work::AttachAny {
                host,
                auras,
                equipment,
            } => (Target::Object(host), auras, equipment, false),
            Work::AttachAllControlledEquipment { host } => {
                (Target::Object(host), false, true, true)
            }
            Work::AttachPlayerAuras { player } => (Target::Player(player), true, false, false),
            _ => unreachable!(),
        };
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let card_id = |option: &OptionDesc| match option {
            OptionDesc::Card { card } => *card,
            _ => unreachable!(),
        };
        let objects: Vec<_> = if let Some(inp) = input.take() {
            if let Target::Player(player) = host
                && inp.decision.kind == ChoiceKind::OrderAttachments
            {
                let ordered: Vec<_> = inp
                    .order()
                    .iter()
                    .map(|&i| card_id(&inp.decision.options[i]))
                    .collect();
                Self::move_player_auras(st, player, &ordered);
                return Continue(());
            }
            inp.picked().into_iter().map(card_id).collect()
        } else {
            let eligible: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.controller == p
                        && match host {
                            Target::Object(host) => {
                                st.object(id).attached_to != Some(host)
                                    && ((auras && c.has_subtype("Aura"))
                                        || (equipment && c.has_subtype("Equipment")))
                                    && crate::attach::may_attach(st, id, host)
                            }
                            Target::Player(player) => {
                                crate::attach::can_move_to_player(st, id, &c, player)
                            }
                        }
                })
                .collect();
            if eligible.is_empty() {
                return Continue(());
            }
            if mandatory {
                eligible
            } else {
                let eligible: Vec<_> = eligible
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                self.work.push(item);
                let kind = match host {
                    Target::Object(host) => ChoiceKind::ChooseAttachments { host },
                    Target::Player(player) => ChoiceKind::ChoosePlayerAuras { player },
                };
                return Break(Pause::Ask(
                    p,
                    kind,
                    Primitive::PickN {
                        min: 0,
                        max: eligible.len(),
                    },
                    eligible,
                ));
            }
        };
        if objects.len() > 1 {
            let options = objects
                .into_iter()
                .map(|card| OptionDesc::Card { card })
                .collect();
            self.work.push(match host {
                Target::Object(host) => Work::OrderAttachments { host },
                Target::Player(_) => item,
            });
            return Break(Pause::Ask(
                p,
                ChoiceKind::OrderAttachments,
                Primitive::Order,
                options,
            ));
        }
        if !objects.is_empty() {
            match host {
                Target::Object(host) => {
                    let attachments = objects.into_iter().map(|object| (object, host)).collect();
                    return pause(AttachmentFrame::moving(st, attachments));
                }
                Target::Player(player) => Self::move_player_auras(st, player, &objects),
            }
        }
        Continue(())
    }

    pub(super) fn resume_attach_noted_equipment(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut hosts: Vec<ObjectId>,
        equipment: Option<ObjectId>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        if let Some(card) = equipment {
            if let Some(OptionDesc::Card { card: host }) =
                input.take().as_ref().and_then(Input::picked_one)
            {
                return pause(AttachmentFrame::one(st, card, *host, false));
            }
            return Continue(());
        }
        let Some(inp) = input.take() else {
            let eligible: Vec<_> = self
                .findable_noted(st)
                .into_iter()
                .filter(|&card| {
                    st.object(card).zone == Zone::Battlefield
                        && chars(st, card).has_subtype("Equipment")
                        && hosts
                            .iter()
                            .any(|&host| crate::attach::may_attach(st, card, host))
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if eligible.is_empty() {
                return Continue(());
            }
            self.work.push(Work::AttachNotedEquipment {
                hosts,
                equipment: None,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseEquipment { optional: true },
                Primitive::PickN { min: 0, max: 1 },
                eligible,
            ));
        };
        let Some(&OptionDesc::Card { card }) = inp.picked_one() else {
            return Continue(());
        };
        hosts.retain(|&host| crate::attach::may_attach(st, card, host));
        if let [host] = hosts.as_slice() {
            return pause(AttachmentFrame::one(st, card, *host, false));
        } else if !hosts.is_empty() {
            let options = hosts
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::AttachNotedEquipment {
                hosts,
                equipment: Some(card),
            });
            return Break(Pause::AskOne(player, ChoiceKind::AuraHost, options));
        }
        Continue(())
    }

    pub(super) fn resume_choose_equipment(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        hosts: Vec<ObjectId>,
        from_source: bool,
        optional: bool,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let card = if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                return Continue(());
            };
            *card
        } else {
            // CR 608.2h, 400.7. Membership can be historical,
            // but the object and attachment legality are current.
            let eligible: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    let in_pool = if !from_source {
                        c.controller == p
                    } else if st.still_there(self.source) {
                        st.object(id).attached_to == Some(self.source)
                    } else {
                        self.last_source(st)
                            .is_some_and(|l| l.prior_equipment.contains(&id))
                    };
                    in_pool
                        && c.has_subtype("Equipment")
                        && hosts
                            .iter()
                            .any(|&host| crate::attach::may_attach(st, id, host))
                })
                .collect();
            match eligible.as_slice() {
                [] => return Continue(()),
                [card] if !optional => *card,
                _ => {
                    self.work.push(Work::ChooseEquipment {
                        hosts,
                        from_source,
                        optional,
                    });
                    return Break(Pause::Ask(
                        p,
                        ChoiceKind::ChooseEquipment { optional },
                        Primitive::PickN {
                            min: usize::from(!optional),
                            max: 1,
                        },
                        eligible
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    ));
                }
            }
        };
        self.work.push(Work::Attach {
            what: vec![card],
            hosts,
            chooser: None,
        });
        Continue(())
    }

    pub(super) fn resume_return_attachments(
        &mut self,
        st: &mut GameState,
        host: Option<CardInstanceId>,
        cards: Vec<ObjectId>,
    ) -> Progress {
        let host = host
            .and_then(|card| {
                st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .find(|&id| st.object(id).card_instance == card)
            })
            .map(Target::Object);
        let moves = cards
            .into_iter()
            .filter_map(|id| {
                if st.objects.get(&id)?.zone != Zone::Graveyard {
                    return None;
                }
                let mut mv = Proposed::moving(id, Zone::Battlefield, MoveCause::Rule);
                // CR 303.4i. The spell specifies the host.
                // Equipment unable to attach enters anyway.
                if let Some((_, hosts)) = crate::replacement::aura_hosts(st, &mv)
                    && !host.is_some_and(|h| hosts.contains(&h))
                {
                    return None;
                }
                if let Proposed::Move { attach_to, .. } = &mut mv {
                    *attach_to = host;
                }
                Some(mv)
            })
            .collect::<Vec<_>>();
        if !moves.is_empty() {
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_offer_equipment_host(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        item: Work,
        card: CardInstanceId,
    ) -> Progress {
        let mandatory = matches!(item, Work::RequireEquipmentHost(_));
        let p = self.controller;
        let Some(gear) = st
            .zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| st.object(id).card_instance == card)
        else {
            return Continue(());
        };
        if !st.in_game(p) || !chars(st, gear).has_subtype("Equipment") {
            return Continue(());
        }
        if let Some(inp) = input.take() {
            if let [host] = picked_cards(&inp).as_slice() {
                return pause(AttachmentFrame::one(st, gear, *host, false));
            }
            return Continue(());
        }
        // CR 701.3. Not an equip activation. Shroud is fine.
        let options: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let c = chars(st, id);
                c.controller == p
                    && c.is(CardType::Creature)
                    && crate::attach::may_attach(st, gear, id)
            })
            .map(|card| OptionDesc::Card { card })
            .collect();
        if !options.is_empty() {
            self.work.push(item);
            return Break(Pause::Ask(
                p,
                if mandatory {
                    ChoiceKind::AuraHost
                } else {
                    ChoiceKind::ChooseEquipmentHost
                },
                Primitive::PickN {
                    min: usize::from(mandatory),
                    max: 1,
                },
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_attach(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut what: Vec<ObjectId>,
        hosts: Vec<ObjectId>,
        chooser: Option<PlayerId>,
    ) -> Progress {
        if what.is_empty() {
            return Continue(());
        }
        let first = what.remove(0);
        let host = match input.take() {
            Some(inp) => match inp.picked_one() {
                Some(OptionDesc::Card { card }) => Some(*card),
                o => unreachable!("not a host: {o:?}"),
            },
            None => {
                let here = |id: ObjectId| {
                    st.objects
                        .get(&id)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                };
                // Only the objects it may be attached to are offered (CR
                // 701.3a): an illegal one would be a dead answer (701.3b: it
                // wouldn't move). The one it is already on stays an answer — it
                // then equips or enchants that one (301.5c, 303.4d), and
                // attaching it there does nothing (701.3b).
                let still: Vec<ObjectId> = hosts
                    .iter()
                    .copied()
                    .filter(|&h| here(h) && crate::attach::may_attach(st, first, h))
                    .collect();
                let alive = here(first);
                let player = chooser.unwrap_or_else(|| crate::layers::controller_of(st, first));
                match still.len() {
                    _ if !alive => None,
                    0 => None,
                    1 => Some(still[0]),
                    // CR 301.5c, 303.4d: its controller chooses which one (a
                    // player who left chooses nothing, CR 800.4a).
                    _ if !st.in_game(player) => None,
                    _ => {
                        what.insert(0, first);
                        let options = still
                            .iter()
                            .map(|&card| OptionDesc::Card { card })
                            .collect();
                        self.work.push(Work::Attach {
                            what,
                            hosts,
                            chooser,
                        });
                        return Break(Pause::AskOne(player, ChoiceKind::AuraHost, options));
                    }
                }
            }
        };
        if !what.is_empty() {
            self.work.push(Work::Attach {
                what,
                hosts: hosts.clone(),
                chooser,
            });
        }
        if let Some(host) = host {
            return pause(AttachmentFrame::one(st, first, host, false));
        }
        Continue(())
    }
}
