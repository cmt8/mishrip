//! CR 615 and 120.4. Allocate shields, track actual prevention and resolve its consequences.

use super::*;

/// CR 615.5. This is damage from the spell, with a new set of replacements.
fn return_damage(
    st: &GameState,
    key: RepKey,
    target: DamageTarget,
    amount: u32,
) -> Option<Proposed> {
    let RepKey::Lasting { id, .. } = key else {
        return None;
    };
    let effect = st.lasting.iter().find(|e| e.id == id)?;
    let c = effect.damage_source.as_ref()?;
    Some(Proposed::Damage {
        source: effect.source,
        source_lki: Some(c.clone()),
        target,
        amount,
        combat: false,
        deathtouch: c.has(card_model::Keyword::Deathtouch),
        lifelink: c.has(card_model::Keyword::Lifelink),
        traits: crate::replacement::DamageTraits::of(c),
    })
}

/// CR 104.4b, 733.4. Only a mandatory reciprocal prevention
/// creates a forced loop. Never skip an actual replacement choice.
fn only_replacement(st: &GameState, event: &Proposed) -> Option<RepKey> {
    match applicable(
        st,
        &Pending {
            event: event.clone(),
            applied: Vec::new(),
        },
    )
    .as_slice()
    {
        [key] => Some(*key),
        _ => None,
    }
}

impl AfterDamage {
    fn proposed(self, st: &mut GameState) -> Vec<Proposed> {
        use card_model::AfterPrevention;
        match self.effect {
            AfterPrevention::GiveControl => unreachable!("simultaneous control choices"),
            AfterPrevention::ReturnDamage => {
                let Some(hit) = return_damage(st, self.key, self.target, self.amount) else {
                    return Vec::new();
                };
                if matches!(self.target, DamageTarget::Player(_))
                    && let Some(other) = only_replacement(st, &hit)
                    && let Some(back) = return_damage(
                        st,
                        other,
                        DamageTarget::Player(self.controller),
                        self.amount,
                    )
                    && only_replacement(st, &back) == Some(self.key)
                {
                    crate::sba::finish(st, None);
                    return Vec::new();
                }
                vec![hit]
            }
            AfterPrevention::ReflexiveDamage(index) => {
                // CR 603.12. This is a single reflexive trigger per
                // recipient in the batch. Its targets are chosen later.
                let RepKey::Static {
                    source, ability, ..
                } = self.key
                else {
                    return Vec::new();
                };
                if self.amount > 0 && st.still_there(source) {
                    let trigger = crate::triggers::PendingTrigger {
                        controller: self.controller,
                        source,
                        source_card: st.face_card(source),
                        ability: card_model::AbilityId::granted(ability.card, index),
                        source_lki: Some(chars(st, source)),
                        subject: None,
                        subject_lki: None,
                        facts: crate::triggers::EventFacts {
                            amount: self.amount,
                            ..Default::default()
                        },
                        remembered: Vec::new(),
                        token_group: Vec::new(),
                    };
                    crate::triggers::queue_reflexive(st, trigger);
                }
                Vec::new()
            }
            AfterPrevention::Mill { opponents, twice } => {
                let DamageTarget::Player(target) = self.target else {
                    return Vec::new();
                };
                let n = if twice {
                    self.amount.saturating_mul(2)
                } else {
                    self.amount
                };
                st.apnap_order()
                    .into_iter()
                    .filter(|p| {
                        if opponents {
                            *p != self.controller
                        } else {
                            *p == target
                        }
                    })
                    .map(|player| Proposed::Mill {
                        player,
                        count: n,
                        order: false,
                    })
                    .collect()
            }
            AfterPrevention::GainLife => alloc::vec![Proposed::GainLife {
                player: self.controller,
                amount: self.amount
            }],
            AfterPrevention::ExileTop => {
                crate::frames::resolve::top_cards(st, self.controller, self.amount)
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::Rule))
                    .collect()
            }
            AfterPrevention::RemoveAndCreate { kind, .. }
            | AfterPrevention::RemoveAndRadiate { kind } => Self {
                effect: AfterPrevention::Counters {
                    kind,
                    remove: true,
                    one: false,
                },
                ..self
            }
            .proposed(st),
            AfterPrevention::Tokens(name) => {
                let token = st.catalog.find(&name).expect("validated by card-db");
                alloc::vec![crate::frames::resolve::ResolveFrame::tokens(
                    token,
                    self.controller,
                    self.amount,
                    false,
                    false
                )]
            }
            AfterPrevention::DrawHalfEach => {
                let DamageTarget::Player(target) = self.target else {
                    return Vec::new();
                };
                // CR 121.2a,c. Keep each whole draw instruction in
                // turn order before individual draws are expanded.
                st.apnap_order()
                    .into_iter()
                    .filter(|&p| p == self.controller || p == target)
                    .filter_map(|p| Proposed::draws(p, self.amount / 2))
                    .collect()
            }
            AfterPrevention::DrawDealer => Proposed::draws(self.controller, self.amount)
                .into_iter()
                .collect(),
            AfterPrevention::CounterOnThis(kind) => {
                let RepKey::Static { source, .. } = self.key else {
                    return Vec::new();
                };
                // CR 615.5. Use the same physical source of prevention
                // and run the additional action through counter replacements.
                Self {
                    target: DamageTarget::Object(source),
                    effect: AfterPrevention::Counters {
                        kind,
                        remove: false,
                        one: true,
                    },
                    ..self
                }
                .proposed(st)
            }
            AfterPrevention::Counters { kind, remove, one } => {
                let DamageTarget::Object(object) = self.target else {
                    return Vec::new();
                };
                if st
                    .objects
                    .get(&object)
                    .is_none_or(|o| o.zone != Zone::Battlefield)
                {
                    return Vec::new();
                }
                let n = if one { 1 } else { self.amount };
                if remove {
                    let n = n.min(st.object(object).counters_of(kind));
                    if n == 0 {
                        return Vec::new();
                    }
                    alloc::vec![Proposed::RemoveCounters { object, kind, n }]
                } else {
                    alloc::vec![Proposed::PutCounters {
                        object,
                        kind,
                        count: n,
                        by: Some(self.controller),
                        from_effect: true
                    }]
                }
            }
        }
    }
}

/// One pending source of simultaneous damage to a shielded recipient.
#[derive(Clone, Copy)]
pub(super) struct Hit {
    index: usize,
    source: ObjectId,
    amount: u32,
}

impl Hit {
    fn option(self, replacement: Option<RepKey>) -> OptionDesc {
        OptionDesc::DamageSource {
            source: self.source,
            amount: self.amount,
            replacement: replacement.map(|k| alloc::boxed::Box::new(replacement_option(k))),
        }
    }
}

impl ApplyFrame {
    // Use actual prevention events. A change in damage alone
    // might instead be redirection or another kind of replacement.
    pub(super) fn count_prevented(&mut self, events: &[Event]) {
        for event in events {
            if let Event::DamagePrevented {
                target: DamageTarget::Player(player),
                amount,
            } = event
            {
                let total = self.prevented.entry(*player).or_default();
                *total = total.saturating_add(*amount);
            }
        }
    }

    /// CR 615.5. Keep one entry for simultaneous damage to each
    /// recipient unless the instruction asks about a particular source.
    pub(super) fn record_prevention(&mut self, st: &GameState, key: RepKey, event: &Proposed) {
        let Proposed::Damage {
            source: dealer,
            target,
            amount,
            source_lki,
            ..
        } = event
        else {
            return;
        };
        let (ability, controller) = match key {
            RepKey::Reflect(id) => {
                // CR 615.5. Capture the dealer's controller before the
                // original event. The spell supplies new noncombat damage.
                let reflect = st
                    .shields
                    .iter()
                    .find(|s| s.id == id)
                    .and_then(|s| s.reflection.as_deref())
                    .expect("live reflection");
                let recipient = if st.still_there(*dealer) {
                    controller_of(st, *dealer)
                } else if let Some(c) = source_lki {
                    c.controller
                } else {
                    return;
                };
                if !st.in_game(recipient) {
                    return;
                }
                let c = reflect.characteristics.as_ref().expect("resolved spell");
                self.after.push(PreventionAction::Reflected {
                    damage: alloc::boxed::Box::new(Proposed::Damage {
                        source: reflect.spell,
                        source_lki: Some(alloc::boxed::Box::new(c.clone())),
                        target: DamageTarget::Player(recipient),
                        deathtouch: c.has(card_model::Keyword::Deathtouch),
                        lifelink: c.has(card_model::Keyword::Lifelink),
                        amount: *amount,
                        combat: false,
                        traits: crate::replacement::DamageTraits::of(c),
                    }),
                });
                return;
            }
            RepKey::Static {
                source, ability, ..
            } => (ability, controller_of(st, source)),
            RepKey::Lasting { id, index } => {
                let Some(e) = st.lasting.iter().find(|e| e.id == id) else {
                    return;
                };
                (e.abilities[index as usize], e.controller)
            }
            _ => return,
        };
        let card_model::AbilityDef::Replacement {
            with:
                card_model::ReplaceWith::PreventThen {
                    effect, per_source, ..
                },
            ..
        } = st.catalog.ability(ability)
        else {
            return;
        };
        use card_model::AfterPrevention;
        // CR 608.2h. Store the new recipient while the original
        // dealer is still known. No fallback to its controller for
        // a creature that left before it could receive the damage.
        let recipient = if matches!(effect, AfterPrevention::ReturnDamage) {
            let Some(c) = st
                .still_there(*dealer)
                .then(|| chars(st, *dealer))
                .or_else(|| source_lki.as_deref().cloned())
            else {
                return;
            };
            if c.is(card_model::CardType::Creature) {
                if !st
                    .objects
                    .get(dealer)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                {
                    return;
                }
                DamageTarget::Object(*dealer)
            } else if st.in_game(c.controller) {
                DamageTarget::Player(c.controller)
            } else {
                return;
            }
        } else {
            *target
        };
        let controller = if matches!(
            effect,
            AfterPrevention::DrawDealer | AfterPrevention::DrawHalfEach
        ) {
            if st.still_there(*dealer) {
                controller_of(st, *dealer)
            } else if let Some(c) = source_lki {
                c.controller
            } else {
                return;
            }
        } else {
            controller
        };
        if !st.in_game(controller) {
            return;
        }
        // A single instruction to gain life for all prevented
        // damage has one total even across several recipients.
        let all = matches!(effect, AfterPrevention::GainLife);
        if let Some(group) = self
            .after
            .iter_mut()
            .filter_map(|a| match a {
                PreventionAction::Other(p) => Some(p),
                PreventionAction::Reflected { .. }
                | PreventionAction::Transfer { .. }
                | PreventionAction::Radiate { .. } => None,
            })
            .find(|p| {
                p.key == key
                    && (all || p.target == recipient)
                    && (!*per_source || p.dealer == *dealer)
            })
        {
            group.amount = group.amount.saturating_add(*amount);
        } else {
            self.after.push(PreventionAction::Other(AfterDamage {
                key,
                controller,
                dealer: *dealer,
                target: recipient,
                amount: *amount,
                effect: effect.clone(),
            }));
        }
    }

    /// CR 510.2, 615.7 (2026-11-06): a finite shield is shared by all
    /// sources dealing damage simultaneously to the same recipient.
    pub(super) fn hits(&self, st: &GameState, target: DamageTarget) -> Vec<Hit> {
        let mut hits: Vec<_> = self
            .queue
            .iter()
            .enumerate()
            .filter_map(|(index, p)| match p.event {
                Proposed::Damage {
                    source,
                    target: t,
                    amount,
                    ..
                } if t == target && amount > 0 && !unpreventable(st, &p.event) => Some(Hit {
                    index,
                    source,
                    amount,
                }),
                _ => None,
            })
            .collect();
        hits.sort_by_key(|h| (st.objects.get(&h.source).map(|o| o.timestamp), h.source));
        hits
    }

    /// CR 615.7, 616.1e–f (2026-11-06). Choose among the shields (each
    /// applies across all hits) and any other effects (each on one hit).
    /// Applying a different effect first may change how much is left for
    /// the shield, even if that source isn't first in the queue.
    pub(super) fn shared_shield(
        &mut self,
        st: &mut GameState,
        target: DamageTarget,
        hits: &[Hit],
        answer: Option<Input>,
    ) -> Option<Flow> {
        let player = affected_player(st, &self.queue[0].event);
        let mut choices = Vec::new();
        for hit in hits {
            for key in applicable(st, &self.queue[hit.index]) {
                match key {
                    RepKey::Shield(_) if hit.index != 0 => continue,
                    RepKey::Shield(_) => choices.push((hit.index, key, replacement_option(key))),
                    _ => choices.push((hit.index, key, hit.option(Some(key)))),
                }
            }
        }
        let id = match answer.as_ref().map(|a| a.decision.kind) {
            Some(ChoiceKind::PreventDamage {
                shield: Some(id), ..
            }) => id,
            _ => {
                let choice = match &answer {
                    Some(inp) => {
                        let chosen = inp.picked_one().expect("one replacement");
                        choices
                            .iter()
                            .find(|(_, _, option)| option == chosen)
                            .expect("offered replacement")
                    }
                    None if choices.len() == 1 => &choices[0],
                    None => {
                        return Some(Flow::ask_one(
                            self.suspend(),
                            player,
                            ChoiceKind::PreventDamage {
                                target,
                                shield: None,
                            },
                            choices.into_iter().map(|(_, _, option)| option).collect(),
                        ));
                    }
                };
                match choice.1 {
                    RepKey::Shield(id) => id,
                    key => {
                        self.apply_at(st, key, choice.0);
                        return None;
                    }
                }
            }
        };
        let total = st
            .shields
            .iter()
            .find(|s| s.id == id)
            .expect("live shield")
            .remaining;
        let damage: Vec<_> = hits.iter().map(|h| h.amount).collect();
        let shares = match &answer {
            Some(inp) if matches!(inp.decision.prim, Primitive::Allocate { .. }) => {
                inp.allocation()
            }
            _ if damage.iter().map(|&n| u64::from(n)).sum::<u64>() <= u64::from(total) => &damage,
            _ => {
                return Some(Flow::ask(
                    self.suspend(),
                    player,
                    ChoiceKind::PreventDamage {
                        target,
                        shield: Some(id),
                    },
                    Primitive::Allocate {
                        total,
                        per_min: alloc::vec![0; hits.len()],
                        per_max: damage,
                    },
                    hits.iter().map(|h| h.option(None)).collect(),
                ));
            }
        };
        // Keep the order of the surviving events and the rest of the batch.
        let mark = st.out.len();
        let mut gone = Vec::new();
        for (hit, &n) in hits.iter().zip(shares) {
            if !prevent(st, id, &mut self.queue[hit.index].event, n) {
                gone.push(hit.index);
            }
        }
        self.count_prevented(&st.out[mark..]);
        gone.sort_unstable();
        for index in gone.into_iter().rev() {
            self.queue.remove(index);
        }
        None
    }

    /// CR 120.4c, 119.9. A floor tests the combined event.
    /// Queue each of these players' gains through replacement
    /// handling before comparing the life-loss result. Remove
    /// each gain from its ordinary processing path exactly once.
    fn concurrent_gains(&mut self, st: &GameState, players: &[PlayerId]) -> Vec<Proposed> {
        let mut links: Vec<(ObjectId, PlayerId, u32)> = Vec::new();
        for event in &mut self.ready {
            if let Proposed::Damage {
                source,
                amount,
                lifelink,
                source_lki,
                ..
            } = event
                && *lifelink
                && *amount > 0
                && let Some(player) = source_lki
                    .as_ref()
                    .map(|c| c.controller)
                    .or_else(|| st.objects.get(source).map(|o| controller_of(st, o.id)))
                && players.contains(&player)
            {
                *lifelink = false;
                if let Some((_, _, sum)) = links.iter_mut().find(|(id, _, _)| *id == *source) {
                    *sum = sum.saturating_add(*amount);
                } else {
                    links.push((*source, player, *amount));
                }
            }
        }
        let mut gains: Vec<_> = links
            .into_iter()
            .map(|(_, player, amount)| Proposed::GainLife { player, amount })
            .collect();
        self.after.retain(|a| {
            if let PreventionAction::Other(AfterDamage {
                effect: card_model::AfterPrevention::GainLife,
                controller,
                amount,
                ..
            }) = a
                && players.contains(controller)
            {
                gains.push(Proposed::GainLife {
                    player: *controller,
                    amount: *amount,
                });
                return false;
            }
            true
        });
        gains
    }

    /// Earlier APNAP choices are public before the batch takes effect.
    pub(crate) fn public_transfers(&self) -> Vec<(ObjectId, PlayerId)> {
        self.after
            .iter()
            .filter_map(|a| match a {
                PreventionAction::Transfer { change } => Some(*change),
                _ => None,
            })
            .collect()
    }

    /// CR 101.4, 615.5. Let each controller choose using the
    /// battlefield immediately after damage. No player receives
    /// priority before the event's transfers have taken effect.
    pub(super) fn give_control(mut self, st: &mut GameState, mut input: Option<Input>) -> Flow {
        let order = st.apnap_order();
        for &p in &order {
            for index in 0..self.after.len() {
                let PreventionAction::Other(AfterDamage {
                    controller,
                    target: DamageTarget::Object(object),
                    effect: card_model::AfterPrevention::GiveControl,
                    ..
                }) = self.after[index]
                else {
                    continue;
                };
                if controller != p
                    || !st
                        .objects
                        .get(&object)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                {
                    continue;
                }
                let options: Vec<_> = order
                    .iter()
                    .copied()
                    .filter(|&player| player != p)
                    .map(|player| OptionDesc::Player { player })
                    .collect();
                let new_controller = match options.as_slice() {
                    [] => continue,
                    [OptionDesc::Player { player }] => *player,
                    _ => {
                        let Some(answer) = input.take() else {
                            return Flow::ask(
                                Frame::Apply(self),
                                p,
                                ChoiceKind::GiveControl { object },
                                Primitive::PickN { min: 1, max: 1 },
                                options,
                            );
                        };
                        let Some(OptionDesc::Player { player }) = answer.picked_one() else {
                            unreachable!("validated new controller")
                        };
                        *player
                    }
                };
                self.after[index] = PreventionAction::Transfer {
                    change: (object, new_controller),
                };
            }
        }
        let grants = self.public_transfers();
        self.after.retain(|a| {
            !matches!(
                a,
                PreventionAction::Transfer { .. }
                    | PreventionAction::Other(AfterDamage {
                        effect: card_model::AfterPrevention::GiveControl,
                        ..
                    })
            )
        });
        if !grants.is_empty() {
            execute(st, GameAction::GiveControl { grants });
        }
        if self.after.is_empty() && self.attackers.is_empty() {
            Flow::Continue(Vec::new())
        } else {
            Flow::Continue(vec![Frame::Apply(self)])
        }
    }

    /// CR 615.5. Each follow-up gets its own replacement batch.
    pub(super) fn after_prevention(mut self, st: &mut GameState) -> Flow {
        let events = match self.after.remove(0) {
            PreventionAction::Transfer { .. } => unreachable!("all transfers already complete"),
            PreventionAction::Reflected { damage } => vec![*damage],
            PreventionAction::Radiate {
                object,
                kind,
                before,
                controller,
            } => {
                let count = st
                    .objects
                    .get(&object)
                    .map_or(0, |o| before.saturating_sub(o.counters_of(kind)));
                if count == 0 {
                    Vec::new()
                } else {
                    st.apnap_order()
                        .into_iter()
                        .map(|player| Proposed::PlayerCounters {
                            player,
                            kind: CounterKind::RAD,
                            count,
                            by: Some(controller),
                        })
                        .collect()
                }
            }
            PreventionAction::Other(action) => {
                if let card_model::AfterPrevention::RemoveAndCreate { token, .. } = &action.effect {
                    self.after.insert(
                        0,
                        PreventionAction::Other(AfterDamage {
                            effect: card_model::AfterPrevention::Tokens(token.clone()),
                            ..action.clone()
                        }),
                    );
                } else if let card_model::AfterPrevention::RemoveAndRadiate { kind } =
                    &action.effect
                    && let DamageTarget::Object(object) = action.target
                    && let Some(o) = st.objects.get(&object)
                {
                    self.after.insert(
                        0,
                        PreventionAction::Radiate {
                            object,
                            kind: *kind,
                            before: o.counters_of(*kind),
                            controller: action.controller,
                        },
                    );
                }
                action.proposed(st)
            }
        };
        let mut frames = Vec::new();
        if !self.after.is_empty() || !self.attackers.is_empty() {
            frames.push(Frame::Apply(self));
        }
        if !events.is_empty() {
            frames.push(Frame::Apply(Self::new(st, events)));
        }
        Flow::Continue(frames)
    }

    /// CR 120.4c. Queue any replaceable results before dealing damage.
    pub(super) fn prepare_damage_losses(&mut self, st: &mut GameState) -> Option<Flow> {
        // D-458. Finish damage prevention and redirection first.
        // Keep the damage and all its life losses in one batch,
        // including when ordering those replacements needs input.
        if self.damage_losses.is_empty() {
            let mut losses = Vec::new();
            let mut affected = Vec::new();
            let mut no_loss = Vec::new();
            for event in &mut self.ready {
                if let Proposed::Damage {
                    target: DamageTarget::Player(player),
                    amount,
                    traits,
                    ..
                } = event
                    && !traits.infect
                    && *amount > 0
                {
                    // D-2179. Redirection has chosen the final recipient.
                    // Apply the rule to this hit only, never to the source.
                    if crate::players::damage_as_infect(st, *player) {
                        traits.infect = true;
                    } else if !affected.contains(player) && !no_loss.contains(player) {
                        if crate::players::damage_causes_no_life_loss(st, *player) {
                            no_loss.push(*player);
                        } else {
                            affected.push(*player);
                        }
                    }
                }
            }
            affected.retain(|&player| crate::replacement::checks_damage_life(st, player));
            if !affected.is_empty() {
                let gains = self.concurrent_gains(st, &affected);
                if !gains.is_empty() {
                    self.queue = Self::new(st, gains).queue;
                    return Some(Flow::then(self.suspend()));
                }
            }
            for (i, event) in self.ready.iter().enumerate() {
                if let Proposed::Damage {
                    target: DamageTarget::Player(player),
                    amount,
                    traits,
                    ..
                } = event
                    && !traits.infect
                    && *amount > 0
                {
                    // CR 120.4c, 614.17c. Preserve the damage event
                    // and its other results. Suppress the default loss
                    // without submitting any life-loss event to replace.
                    if no_loss.contains(player) {
                        self.damage_losses.push(i as u32);
                        continue;
                    }
                    // D-809. Sum all hits on this player without changing
                    // damage amounts or merging distinct sources' gains.
                    if affected.contains(player) {
                        self.damage_losses.push(i as u32);
                        if let Some(Proposed::DamageLifeLoss { amount: sum, .. }) = losses.iter_mut()
                            .find(|loss| matches!(loss, Proposed::DamageLifeLoss{player:p,..} if p==player))
                        {
                            *sum = sum.saturating_add(*amount);
                        } else {
                            let gain = if crate::players::can_gain_life(st,*player) {
                                self.ready.iter().filter_map(|other| match other {
                                    Proposed::GainLife { player:p, amount } if p == player => Some(*amount),
                                    _ => None,
                                }).fold(0u32,u32::saturating_add)
                            } else { 0 };
                            losses.push(Proposed::DamageLifeLoss { player:*player, amount:*amount, gain });
                        }
                        continue;
                    }
                    let loss = Pending {
                        event: Proposed::LoseLife {
                            player: *player,
                            amount: *amount,
                        },
                        applied: Vec::new(),
                    };
                    if !applicable(st, &loss).is_empty() {
                        self.damage_losses.push(i as u32);
                        losses.push(loss.event);
                    }
                }
            }
            if !losses.is_empty() {
                // A redirection may have changed the affected player.
                // Assign the new choices in APNAP order again.
                self.queue = Self::new(st, losses).queue;
                return Some(Flow::then(self.suspend()));
            }
        }
        None
    }
}
