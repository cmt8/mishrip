//! CR 608.2c. Drive the LIFO work list. All handlers use the same input slot.
//! A pause leaves the remaining work in the resolver for the frame driver.

mod attachments;
mod cards;
mod casting;
mod clash;
mod combat;
mod copies;
mod counters;
mod creatures;
mod draws;
mod dungeons;
mod each_player;
mod exile;
mod friends;
mod looks;
mod mana;
mod offers;
mod ordering;
mod payments;
mod permanents;
mod piles;
mod players;
mod random;
mod returns;
mod reveal;
mod shared;
mod shuffle_reveal;
mod stack;
mod stickers;
mod targets;
mod tokens;
mod villainous;

use super::*;

impl ResolveFrame {
    /// Keep the frame borrowed while work remains. A handler that returns
    /// `Continue(())` goes straight to the next item, without any recursion.
    pub(super) fn run_work(&mut self, st: &mut GameState, mut input: Option<Input>) -> Progress {
        while let Some(item) = self.work.pop() {
            self.note_targets(st);
            match item {
                Work::ExileTopForTargets(group) => {
                    self.resume_exile_top_for_targets(st, &mut input, group)?
                }
                Work::DamageFromExiledTop { target, before } => {
                    self.damage_from_exiled_top(st, target, before)?
                }
                Work::OfferTopForDamage { card, players } => {
                    self.resume_top_for_damage(st, &mut input, card, players)?
                }
                Work::DamageFromRevealedCard {
                    player,
                    card,
                    before,
                } => self.damage_from_revealed_card(st, player, card, before)?,
                Work::OfferExileByLife { players, revealed } => {
                    self.resume_exile_by_life(st, &mut input, players, revealed)?
                }
                // CR 101.4, 118.3, 118.12. Each opponent chooses a
                // subset and pays in full before the next decision.
                Work::PayForStack {
                    price,
                    groups,
                    chosen,
                } => self.resume_pay_for_stack(st, &mut input, price, groups, chosen)?,
                Work::OfferToCounter { k, player, cost } => {
                    self.resume_offer_to_counter(st, &mut input, k, player, cost)?
                }
                Work::ManaResolved(amount) => {
                    crate::triggers::mana_resolved(st, self.source, amount);
                }
                Work::DragonForColor { index, chosen } => {
                    self.resume_dragon_for_color(st, &mut input, index, chosen)?
                }
                Work::CheckDragonCounters(before) => {
                    let kind = card_model::CounterKind::PlusOne;
                    if before
                        .iter()
                        .all(|(id, n)| st.objects.get(id).is_some_and(|o| o.counters_of(kind) > *n))
                    {
                        execute(
                            st,
                            GameAction::WinGame {
                                player: self.controller,
                            },
                        );
                    }
                }
                Work::ReturnOneDealer { k, paid } => {
                    self.resume_return_one_dealer(st, &mut input, k, paid)?
                }
                Work::SacrificeDealerForKin(last) => {
                    self.resume_sacrifice_dealer_for_kin(st, &mut input, last)?
                }
                Work::TakeFromNeighbor => self.resume_take_from_neighbor(st, &mut input)?,
                Work::Mutate { object, spell } => {
                    let Some(inp) = input.take() else {
                        let player = self.controller;
                        self.work.push(Work::Mutate { object, spell });
                        return Break(Pause::AskOne(
                            player,
                            ChoiceKind::Mutate { object, spell },
                            vec![
                                OptionDesc::Mutate { above: true },
                                OptionDesc::Mutate { above: false },
                            ],
                        ));
                    };
                    let Some(&OptionDesc::Mutate { above }) = inp.picked_one() else {
                        unreachable!()
                    };
                    st.emit(Event::Resolved { spell });
                    execute(
                        st,
                        GameAction::Mutate {
                            object,
                            spell,
                            above,
                        },
                    );
                    return Break(Pause::Finish(Flow::done()));
                }
                offer @ (Work::BeholdForToken { k, kind, .. }
                | Work::BeholdUntapFound { k, kind }) => {
                    self.resume_behold_for_token(st, &mut input, offer, k, kind)?
                }
                Work::MayExileCombatPartner => self.resume_exile_combat_partner(st, &mut input)?,
                Work::Encode(trigger) => self.resume_encode(st, &mut input, trigger)?,
                Work::RestartGame => {
                    let exempt = self
                        .linked_cards(st)
                        .into_iter()
                        .filter(|&id| {
                            let c = chars(st, id);
                            c.is_permanent_type() && !c.has_subtype("Aura")
                        })
                        .collect();
                    let setup = crate::frames::SetupFrame::restart(st, self.controller, exempt);
                    return Break(Pause::Finish(setup));
                }
                Work::EndCombatPhase => {
                    if let Some(flow) = crate::frames::turn::end_combat_phase(st) {
                        return Break(Pause::Finish(flow));
                    }
                }
                Work::EndTurn => return Break(Pause::Finish(crate::frames::turn::end_turn(st))),
                Work::ReselectAttack(attacker) => {
                    self.resume_reselect_attack(st, &mut input, attacker)?
                }
                Work::Voting(mut voting) => {
                    if let Some((player, kind, options)) = voting.next(st, input.take()) {
                        self.work.push(Work::Voting(voting));
                        return Break(Pause::AskOne(player, kind, options));
                    }
                    let events = self.finish_voting(st, *voting);
                    if !events.is_empty() {
                        let apply = self.apply(st, events);
                        return Break(Pause::push(apply));
                    }
                }
                Work::ChooseVotedOwner { k, voter } => {
                    self.resume_choose_voted_owner(st, &mut input, k, voter)?
                }
                // D-1098. Collect actual damage from this batch
                // alone. Generic notes follow moves and new tokens.
                Work::Eval { k, effect }
                    if matches!(effect.as_ref(), Effect::Note(damage)
                    if matches!(**damage, Effect::DealDamage { .. } | Effect::DamageEach { .. })) =>
                {
                    let Effect::Note(damage) = *effect else {
                        unreachable!()
                    };
                    self.damaged_players.clear();
                    let events = self.eval(st, k, *damage);
                    if !events.is_empty() {
                        let mut apply = ApplyFrame::new(st, events);
                        apply.note_damaged = true;
                        return Break(Pause::push(Frame::Apply(apply)));
                    }
                }
                Work::CopiesForOthers { except, values } => {
                    // CR 101.4, 111.2. Each creator owns their tokens.
                    let copies: Vec<_> = st
                        .apnap_order()
                        .into_iter()
                        .filter(|&p| p != except)
                        .map(|p| {
                            self.copies((*values).clone(), 1, Vec::new(), (false, false), p, None)
                        })
                        .collect();
                    if !copies.is_empty() {
                        let apply = self.apply(st, copies);
                        return Break(Pause::push(apply));
                    }
                }
                Work::ChooseExcludedCreature {
                    k,
                    power,
                    toughness,
                } => self.resume_choose_excluded_creature(st, &mut input, k, power, toughness)?,
                Work::DistributeCounters { kind, count } => {
                    self.resume_distribute_counters(st, &mut input, kind, count)?
                }
                Work::DrawForAttacker(None) => {
                    let mut draw = ApplyFrame::new(
                        st,
                        vec![Proposed::Draw {
                            player: self.controller,
                        }],
                    );
                    draw.reveal_draw_for_attacker = true;
                    return Break(Pause::push(Frame::Apply(draw)));
                }
                Work::DrawForAttacker(Some(amount)) => self.finish_revealed_draw(st, amount)?,
                Work::EvalTogether(pair) => {
                    let [left, right] = *pair;
                    let mut events = self.eval(st, 0, left);
                    events.extend(self.eval(st, 1, right));
                    // D-1706. Two optional slots can name the same land
                    // creature. One placement for replacement effects.
                    if let [
                        Proposed::PutCounters {
                            object: left,
                            kind: a,
                            count: x,
                            ..
                        },
                        Proposed::PutCounters {
                            object: right,
                            kind: b,
                            count: y,
                            ..
                        },
                    ] = events.as_mut_slice()
                        && left == right
                        && a == b
                    {
                        *x = x.saturating_add(*y);
                        events.truncate(1);
                    }
                    if !events.is_empty() {
                        let apply = self.apply(st, events);
                        return Break(Pause::push(apply));
                    }
                }
                Work::Eval { k, effect } => {
                    let events = self.eval(st, k, *effect);
                    // A continuous effect may have restored daybound
                    // or nightbound. Catch up before the next instruction.
                    crate::day_night::sync(st);
                    crate::ascend::sync(st);
                    // CR 104.1. A direct win interrupts resolution,
                    // even before its next instruction or choice.
                    if st.is_over() {
                        return Break(Pause::Finish(Flow::done()));
                    }
                    if !events.is_empty() {
                        let apply = self.apply(st, events);
                        return Break(Pause::push(apply));
                    }
                    if st.transforming.is_some() {
                        return Break(Pause::PushAll(Vec::new()));
                    }
                }
                Work::Investigate {
                    token,
                    players,
                    remaining,
                } => {
                    // CR 701.16a, 614.5 (2026-11-06): a distinct creation each time,
                    // with an investigation event even if replacement changes the tokens.
                    let events = players
                        .iter()
                        .flat_map(|&player| {
                            [
                                Self::tokens(token, player, 1, false, false),
                                Proposed::Investigated { player },
                            ]
                        })
                        .collect();
                    if remaining > 1 {
                        self.work.push(Work::Investigate {
                            token,
                            players,
                            remaining: remaining - 1,
                        });
                    }
                    let apply = self.apply(st, events);
                    return Break(Pause::push(apply));
                }
                Work::OfferMatchingSacrifices {
                    k,
                    start,
                    life_loss,
                    draw,
                } => {
                    let first = self
                        .noted
                        .split_off(start)
                        .into_iter()
                        .find_map(|n| n.before);
                    if let Some(c) = first {
                        self.work.push(Work::AfterMatchingSacrifices {
                            k,
                            start,
                            life_loss,
                            draw,
                        });
                        if !c.card_types.is_empty() {
                            self.offer_sacrifices(k, PlayerRef::EachOpponent, c.card_types);
                        }
                    }
                }
                Work::AfterMatchingSacrifices {
                    k,
                    start,
                    life_loss,
                    draw,
                } => {
                    // Count the actual sacrifices, using the controllers
                    // on the battlefield even for stolen permanents.
                    let paid = self.noted.split_off(start);
                    let losses: Vec<_> = self
                        .players_apnap(st, k, PlayerRef::EachOpponent)
                        .into_iter()
                        .filter(|p| {
                            !paid
                                .iter()
                                .any(|n| n.before.as_ref().is_some_and(|c| c.controller == *p))
                        })
                        .map(|player| Proposed::LoseLife {
                            player,
                            amount: life_loss,
                        })
                        .collect();
                    if !losses.is_empty() {
                        self.queue_effect(
                            k,
                            Effect::Draw {
                                who: PlayerRef::You,
                                amount: Amount::Fixed(draw.saturating_mul(losses.len() as u32)),
                            },
                        );
                        let apply = self.apply(st, losses);
                        return Break(Pause::push(apply));
                    }
                }
                Work::ExileToHandDamage {
                    repeat_at,
                    received,
                    step,
                } => self.resume_exile_to_hand_damage(st, repeat_at, received, step)?,
                Work::UniqueExile { seen, step } => {
                    self.resume_unique_exile(st, &mut input, seen, step)?
                }
                Work::ForgetNoted => {
                    self.noted.clear();
                    self.moving.clear();
                }
                Work::OfferLinkedSpell(player) => {
                    let [original] = self.findable_noted(st)[..] else {
                        continue;
                    };
                    if st.object(original).zone == Zone::Exile {
                        self.work.push(Work::PlayNow {
                            caster: Some(player),
                            any_type: false,
                            private_hand: false,
                            shared_limit: None,
                            cards: self
                                .linked_cards(st)
                                .into_iter()
                                .filter(|&c| c != original)
                                .collect(),
                            faces: true,
                            cast_only: true,
                            spells: Vec::new(),
                            free: true,
                            optional: true,
                            left: Some(1),
                        });
                    }
                }
                Work::LinkExile => {
                    let ability = self.ability.expect("printed exile ability");
                    for object in self.findable_noted(st) {
                        if st.object(object).zone == Zone::Exile {
                            execute(
                                st,
                                GameAction::LinkExile {
                                    object,
                                    source: self.source,
                                    ability,
                                    viewer: None,
                                },
                            );
                        }
                    }
                }
                Work::OfferHostCopy { host, cost, token } => {
                    self.resume_offer_host_copy(st, &mut input, host, cost, token)?
                }
                Work::PaidHostCopy {
                    host,
                    original,
                    token,
                } => {
                    // CR 608.2h. The host can have left to pay.
                    let values = if st.still_there(host) {
                        crate::copy::token_values(st, host)
                    } else {
                        *original
                    };
                    let event =
                        self.copies(values, 1, Vec::new(), (false, false), self.controller, None);
                    self.work.push(Work::FallbackToken {
                        token,
                        tokens_from: st.next_card_instance,
                    });
                    let apply = self.apply(st, vec![event]);
                    return Break(Pause::push(apply));
                }
                Work::LinkDeathCopies {
                    tokens_from,
                    cards,
                    ability,
                } => {
                    self.link_death_copies(st, tokens_from, cards, ability);
                }
                Work::ReplacePriorTokens { tokens_from } => {
                    let Some(ability) = self.ability else {
                        continue;
                    };
                    let mut created = Vec::new();
                    let mut exile = Vec::new();
                    for &id in &st.zones.battlefield {
                        let o = st.object(id);
                        if !o.is_token {
                            continue;
                        }
                        if o.card_instance.0 >= tokens_from {
                            created.push(id);
                        } else if o.copy_history.as_ref().and_then(|h| h.created_with)
                            == Some((self.source, ability))
                        {
                            exile.push(Proposed::moving(id, Zone::Exile, MoveCause::Rule));
                        }
                    }
                    for object in created {
                        execute(
                            st,
                            GameAction::LinkCreatedToken {
                                object,
                                source: self.source,
                                ability,
                            },
                        );
                    }
                    if !exile.is_empty() {
                        let apply = self.apply(st, exile);
                        return Break(Pause::push(apply));
                    }
                }
                Work::FallbackToken { token, tokens_from } => {
                    // The copy attempt can itself have been replaced.
                    // No SBA occurs between these instructions.
                    if st.in_game(self.controller)
                        && !st.zones.battlefield.iter().any(|&id| {
                            let o = st.object(id);
                            o.is_token && o.card_instance.0 >= tokens_from
                        })
                    {
                        let event = Self::tokens(token, self.controller, 1, false, false);
                        let apply = self.apply(st, vec![event]);
                        return Break(Pause::push(apply));
                    }
                }
                Work::FightCreatedTokens {
                    rivals,
                    tokens_from,
                } => {
                    let tokens: Vec<_> = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| {
                            let o = st.object(id);
                            o.is_token
                                && o.card_instance.0 >= tokens_from
                                && chars(st, id).is(CardType::Creature)
                        })
                        .collect();
                    let (mut unpaired, pool) = if rivals.len() <= tokens.len() {
                        (rivals, tokens)
                    } else {
                        (tokens, rivals)
                    };
                    unpaired.reverse();
                    self.work.push(Work::PairFights {
                        unpaired,
                        pool,
                        pairs: Vec::new(),
                    });
                }
                Work::PairFights {
                    unpaired,
                    pool,
                    pairs,
                } => self.resume_pair_fights(st, &mut input, unpaired, pool, pairs)?,
                Work::MeasureExcess { k, damage, only } => {
                    use crate::frames::apply::ExcessFor;
                    let scope = match only {
                        Some(i) => self.target_known(k, i).map(|t| ExcessFor::Only(t.object)),
                        None => Some(ExcessFor::All),
                    };
                    let events = self.eval(st, k, *damage);
                    self.x = 0;
                    if !events.is_empty() {
                        let mut apply = ApplyFrame::new(st, events);
                        apply.excess = scope;
                        return Break(Pause::push(Frame::Apply(apply)));
                    }
                }
                Work::DamageOpponentsAndGain { amount } => {
                    let damage = self
                        .players(st, 0, PlayerRef::EachOpponent)
                        .into_iter()
                        .map(|p| self.damage(st, DamageTarget::Player(p), amount))
                        .collect();
                    let mut apply = ApplyFrame::new(st, damage);
                    apply.gain_dealt = Some(self.controller);
                    return Break(Pause::push(Frame::Apply(apply)));
                }
                Work::OpponentsChoose {
                    k,
                    choices,
                    answers,
                } => self.resume_opponents_choose(st, &mut input, k, choices, answers)?,
                Work::GroupReward { k, reward, players } => {
                    self.resume_group_reward(st, k, reward, players)?
                }
                Work::BorrowCreatures {
                    k,
                    players,
                    selected,
                } => self.resume_borrow_creatures(st, &mut input, k, players, selected)?,
                Work::MayReturnSharingPermanentType => {
                    self.resume_may_return_sharing_permanent_type(st, &mut input)?
                }
                Work::OfferDiscardForDraw {
                    k,
                    next,
                    chosen,
                    effect,
                } => self.offer_discard_for_draw(st, &mut input, k, next, chosen, effect)?,
                Work::DrawForDiscarders {
                    k,
                    effect,
                    discarded,
                } => self.draw_for_discarders(st, k, *effect, discarded)?,
                Work::DrawForFriendDiscards(counts) => self.draw_for_friend_discards(st, counts)?,
                Work::DamageFoesByHand(foes) => self.damage_foes_by_hand(st, foes)?,
                Work::ChooseFriends(rule) => self.resume_choose_friends(st, &mut input, rule)?,
                Work::ChooseSweepNumber {
                    k,
                    min,
                    max,
                    action,
                } => self.resume_choose_sweep_number(st, &mut input, k, min, max, action)?,
                Work::SecretNumbers { choices, draws } => {
                    self.resume_secret_numbers(st, &mut input, choices, draws)?
                }
                Work::OfferCommanderRedraw { players, next } => self.resume_offer_redraw(
                    st,
                    &mut input,
                    players,
                    next,
                    draws::Redraw::Commander,
                )?,
                Work::OfferRedraw {
                    players,
                    next,
                    draws,
                    life,
                    exclude,
                    restriction,
                    damage,
                } => self.resume_offer_redraw(
                    st,
                    &mut input,
                    players,
                    next,
                    draws::Redraw::Fixed {
                        draws,
                        life,
                        exclude,
                        restriction,
                        damage,
                    },
                )?,
                Work::DamageParticipants { players, amount } => {
                    let hits: Vec<_> = players
                        .into_iter()
                        .filter(|&p| st.in_game(p) && p != self.controller)
                        .map(|p| self.damage(st, DamageTarget::Player(p), amount))
                        .collect();
                    if !hits.is_empty() {
                        let apply = self.apply(st, hits);
                        return Break(Pause::push(apply));
                    }
                }
                Work::RewardDrawers { before, amount } => {
                    let gains: Vec<_> = before
                        .into_iter()
                        .filter(|&(p, n)| st.in_game(p) && st.player(p).drawn_this_turn > n)
                        .map(|(player, _)| Proposed::GainLife { player, amount })
                        .collect();
                    if !gains.is_empty() {
                        let apply = self.apply(st, gains);
                        return Break(Pause::push(apply));
                    }
                }
                Work::DiscardParticipatingHands { players, draws } => {
                    let moves = Self::discard_participating_hands(st, &players);
                    self.work.push(Work::DrawForParticipants { players, draws });
                    if !moves.is_empty() {
                        let apply = self.apply(st, moves);
                        return Break(Pause::push(apply));
                    }
                }
                Work::DrawForParticipants { players, draws } => {
                    self.draw_for_participants(st, players, &Amount::Fixed(draws))?;
                }
                Work::DrawByCommanderValue { players } => {
                    self.draw_for_participants(
                        st,
                        players,
                        &Amount::GreatestCommanderInPlayOrCommand,
                    )?;
                }
                Work::MillAfterTokens {
                    k,
                    tokens_from,
                    count,
                    color,
                    kind,
                } => {
                    let tokens = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| {
                            let o = st.object(id);
                            o.is_token && o.card_instance.0 >= tokens_from
                        })
                        .collect();
                    self.work.push(Work::RewardMilledColor {
                        start: self.noted.len(),
                        tokens,
                        color,
                        kind,
                    });
                    self.queue_effect(
                        k,
                        Effect::Note(Box::new(Effect::Mill {
                            who: PlayerRef::You,
                            amount: Amount::Fixed(count),
                        })),
                    );
                }
                Work::RewardMilledColor {
                    start,
                    tokens,
                    color,
                    kind,
                } => {
                    let hit = self.noted.iter().skip(start).any(|n| {
                        n.before.is_some()
                            && n.findable
                            && st.objects.get(&n.object).is_some_and(|o| {
                                o.zone == n.at && o.face_down.is_none() && crate::copy::is_card(o)
                            })
                            && chars(st, n.object).colors.contains(&color)
                    });
                    if hit {
                        let placements: Vec<_> = tokens
                            .into_iter()
                            .filter(|&id| st.still_there(id))
                            .map(|object| Proposed::PutCounters {
                                by: Some(self.controller),
                                from_effect: true,
                                object,
                                kind,
                                count: 1,
                            })
                            .collect();
                        if !placements.is_empty() {
                            let apply = self.apply(st, placements);
                            return Break(Pause::push(apply));
                        }
                    }
                }
                Work::GoadCreated { tokens_from, goad } => {
                    for id in Self::created_tokens(st, tokens_from) {
                        self.rule_on_permanent(st, id, goad, false, None);
                    }
                }
                Work::TokensAfterExile { k, token } => self.resume_tokens_after_exile(st, k, token),
                Work::CountersByCreator {
                    tokens_from,
                    totals,
                } => self.resume_counters_by_creator(st, tokens_from, totals)?,
                Work::CopyDepartedCountersToTokens(from) => {
                    if let Some(departed) = self.subject_chars(st) {
                        let mut puts = Vec::new();
                        for object in Self::created_tokens(st, from) {
                            for &(kind, count) in &departed.counters {
                                if count > 0 {
                                    puts.push(Proposed::PutCounters {
                                        object,
                                        kind,
                                        count,
                                        by: Some(self.controller),
                                        from_effect: true,
                                    });
                                }
                            }
                        }
                        if !puts.is_empty() {
                            let apply = self.apply(st, puts);
                            return Break(Pause::push(apply));
                        }
                    }
                }
                Work::GrantCreatedTokens {
                    k,
                    tokens_from,
                    keywords,
                    until_end_of_turn,
                } => {
                    let affected = Self::created_tokens(st, tokens_from);
                    self.add_continuous(
                        st,
                        k,
                        affected,
                        vec![ContinuousEffect::AddKeywords(keywords)],
                        until_end_of_turn,
                        None,
                    );
                }
                Work::SacrificeOthers { kept } => {
                    let moves: Vec<_> = st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|&id| chars(st, id).is(CardType::Creature) && !kept.contains(&id))
                        .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
                        .collect();
                    if !moves.is_empty() {
                        let apply = self.apply(st, moves);
                        return Break(Pause::push(apply));
                    }
                }
                Work::BeginVowRestrictions { restriction, kept } => {
                    let kind = card_model::CounterKind::VOW;
                    for id in kept {
                        if st.objects.get(&id).is_some_and(|o| {
                            o.zone == Zone::Battlefield && o.counters.contains_key(&kind)
                        }) {
                            self.rule_on_permanent(st, id, restriction, false, Some(kind));
                        }
                    }
                }
                Work::KeepByType {
                    spec,
                    vow,
                    pending,
                    chosen,
                } => self.resume_keep_by_type(st, &mut input, spec, vow, pending, chosen)?,
                Work::AfterLookSacrifice {
                    looking,
                    noted_from,
                } => self.resume_after_look_sacrifice(st, &mut input, looking, noted_from)?,
                Work::ReturnTargets {
                    cards,
                    controller,
                    optional,
                } => {
                    let cards = if !optional {
                        cards
                    } else if let Some(inp) = input.take() {
                        picked_cards(&inp)
                    } else {
                        let player = self.controller;
                        let options = cards
                            .iter()
                            .map(|&card| OptionDesc::Card { card })
                            .collect();
                        let max = cards.len();
                        self.work.push(Work::ReturnTargets {
                            cards,
                            controller,
                            optional,
                        });
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::ChooseCards,
                            Primitive::PickN { min: 0, max },
                            options,
                        ));
                    };
                    self.return_targets(cards, controller, &[], None, false);
                }
                Work::FinishHandLook(mut cards) => {
                    cards.retain(|id| {
                        st.objects.get(id).is_some_and(|o| o.zone == Zone::Hand)
                            && !st.revealed_in_hand(*id)
                    });
                    if !cards.is_empty() {
                        st.emit(Event::NoLongerRevealed { cards });
                    }
                }
                Work::TakeRevealedPair(cards) => {
                    let moves = cards
                        .into_iter()
                        .filter(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library))
                        .map(|id| move_to(id, CardDest::Hand))
                        .collect();
                    self.queue_moves(moves);
                }
                Work::RevealTypes {
                    cards,
                    pending,
                    taken,
                } => self.resume_reveal_types(st, &mut input, cards, pending, taken)?,
                Work::FinishLibraryCast { kind, mut cards } => {
                    use card_model::LibraryCast;
                    cards.retain(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library));
                    if cards.is_empty() {
                        continue;
                    }
                    let (to, random) = match kind {
                        LibraryCast::LookTop => continue,
                        LibraryCast::OddOrDraw => {
                            // CR 121.1, 614.6. The original card is still
                            // in the library. Drawing it may be replaced.
                            self.work.push(Work::RevealedForEntry(cards));
                            self.queue_moves(vec![Proposed::Draw {
                                player: self.controller,
                            }]);
                            continue;
                        }
                        LibraryCast::Look { .. }
                        | LibraryCast::CountedLook { .. }
                        | LibraryCast::InstantOrSorceryByPower { .. }
                        | LibraryCast::UpToTrigger => (CardDest::LibraryBottom, true),
                        LibraryCast::SharedType | LibraryCast::Ripple(_) => {
                            (CardDest::LibraryBottom, false)
                        }
                        LibraryCast::BelowTrigger => (CardDest::Hand, false),
                        LibraryCast::EqualTrigger => {
                            st.emit(Event::NoLongerRevealed { cards });
                            continue;
                        }
                    };
                    self.work.push(Work::Place {
                        player: self.controller,
                        by: self.controller,
                        cards,
                        to,
                        random,
                        ordered: false,
                    });
                }
                Work::LandFallback { card } => {
                    // CR 609.3. A land prevented from entering and
                    // still in the library goes to the hand instead.
                    if st
                        .objects
                        .get(&card)
                        .is_some_and(|o| o.zone == Zone::Library)
                    {
                        self.queue_moves(vec![move_to(card, CardDest::Hand)]);
                    }
                }
                Work::FoundDestination {
                    card,
                    revealed,
                    artifact,
                } => self.resume_found_destination(st, &mut input, card, revealed, artifact)?,
                Work::PeekDestination {
                    n,
                    reveal_if,
                    mana,
                    looking,
                } => self.resume_peek_destination(st, &mut input, n, reveal_if, mana, looking)?,
                Work::ExchangeHand => self.resume_exchange_hand(st, &mut input)?,
                Work::TakeForExchange => {
                    let p = self.controller;
                    let cards = self.findable_noted(st);
                    if cards.is_empty() {
                        continue;
                    }
                    // CR 121.5. Putting into hand never draws.
                    let moves: Vec<_> = top_cards(st, p, cards.len() as u32)
                        .into_iter()
                        .map(|id| Proposed::moving(id, Zone::Hand, MoveCause::Rule))
                        .collect();
                    self.work.push(Work::Place {
                        player: p,
                        by: p,
                        cards,
                        to: CardDest::LibraryTop,
                        random: false,
                        ordered: false,
                    });
                    self.work.push(Work::LookInExile);
                    if !moves.is_empty() {
                        let apply = self.apply(st, moves);
                        return Break(Pause::push(apply));
                    }
                }
                Work::LookInExile => {
                    let mut cards = Vec::new();
                    for object in self.findable_noted(st) {
                        let o = st.object(object);
                        if o.zone == Zone::Exile
                            && o.face_down == Some(card_model::FaceDown::Exiled)
                        {
                            execute(
                                st,
                                GameAction::LookInExile {
                                    object,
                                    player: self.controller,
                                },
                            );
                            cards.push(object);
                        }
                    }
                    if !cards.is_empty() {
                        st.emit(Event::LookedAt {
                            player: self.controller,
                            cards,
                        });
                    }
                }
                Work::GrantSuspend(card) => {
                    let Some(id) = st
                        .objects
                        .values()
                        .find(|o| {
                            o.card_instance == card
                                && o.zone == Zone::Exile
                                && !o.is_token
                                && !o.spell_copy
                                && o.face_down.is_none()
                        })
                        .map(|o| o.id)
                    else {
                        continue;
                    };
                    if !crate::triggers::has_suspend(st, id) {
                        execute(
                            st,
                            GameAction::AddContinuous {
                                source: self.source,
                                controller: self.controller,
                                affected: vec![id],
                                effects: vec![ContinuousEffect::GrantAbilities(vec![0, 1])],
                                until_end_of_turn: false,
                                card: card_model::CardDefId::SUSPEND,
                            },
                        );
                    }
                }
                Work::EndNote => {
                    if let Some(noting) = self.noting.take()
                        && noting.only_to.is_none_or(|z| z == Zone::Battlefield)
                    {
                        // The tokens it created (new card instances, CR 111.1).
                        let tokens: Vec<ObjectId> = st
                            .objects
                            .values()
                            .filter(|o| {
                                o.card_instance.0 >= noting.tokens_from
                                    && o.zone == Zone::Battlefield
                                    && !self.noted.iter().any(|n| n.object == o.id)
                            })
                            .map(|o| o.id)
                            .collect();
                        self.noted
                            .extend(tokens.into_iter().map(|object| NotedCard {
                                object,
                                at: Zone::Battlefield,
                                findable: true,
                                before: None,
                                was_source: false,
                            }));
                    }
                }
                Work::PutExiledLands { .. }
                | Work::PutOneExiledLand
                | Work::PutOneExiledLandTapped => {
                    self.resume_put_exiled_lands(st, &mut input, item)?
                }
                Work::RevealHandOrTop => self.resume_reveal_hand_or_top(st, &mut input)?,
                Work::CastDefeated(card) => {
                    let player = self.controller;
                    let object = self.object.unwrap_or(self.source);
                    if let Some(inp) = input.take() {
                        if inp.picked_one().is_some() {
                            let cast = crate::frames::cast::CastFrame::during_resolution(
                                player, card, 1, true, object,
                            );
                            return Break(Pause::push(Frame::cast(cast)));
                        }
                    } else {
                        self.work.push(Work::CastDefeated(card));
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::PlayNow { object, free: true },
                            Primitive::PickN { min: 0, max: 1 },
                            vec![OptionDesc::CastFace { card, face: 1 }],
                        ));
                    }
                }
                Work::ChooseExiledForPlay => self.resume_choose_exiled_for_play(st, &mut input)?,
                Work::ChooseMarkedExile(_)
                | Work::ChooseLinkedCard
                | Work::ChooseLinkedCreatureForX => {
                    self.resume_choose_marked_exile(st, &mut input, item)?
                }
                Work::ChooseHighestLife { k, rule } => {
                    self.resume_choose_highest_life(st, &mut input, k, rule)?
                }
                clash @ Work::Clash { .. } => self.resume_clash(st, &mut input, clash)?,
                choice @ (Work::ChooseOpponent { .. }
                | Work::ChooseDelayedOpponent(_)
                | Work::ChooseClasher { .. }) => {
                    self.resume_choose_opponent(st, &mut input, choice)?
                }
                Work::SearchAfterArtifact { k } => self.resume_search_after_artifact(st, k),
                Work::CompareArtifact { k, credit } => self.resume_compare_artifact(st, k, credit),
                Work::AddLoreToCopies {
                    max,
                    remaining,
                    placements,
                } => self.resume_add_lore_to_copies(st, &mut input, max, remaining, placements)?,
                Work::EnergyForStun {
                    k,
                    tapped,
                    paid: Some(n),
                } => self.resume_stun_tapped(st, &mut input, k, tapped, n)?,
                Work::EnergyForStun { k, paid: None, .. }
                | Work::PayEnergyForToken { k, .. }
                | Work::SpendEnergy { k, .. } => {
                    self.resume_spend_energy(st, &mut input, item, k)?
                }
                Work::PayToLook { k } => self.resume_pay_to_look(st, &mut input, item, k)?,
                Work::JoinForces { players, paid } => {
                    self.resume_join_forces(st, &mut input, players, paid)?
                }
                Work::ChooseCommanderManaValue => {
                    let p = self.controller;
                    let commander = if let Some(inp) = input.take() {
                        let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                            unreachable!("commander choice")
                        };
                        Some(*card)
                    } else {
                        let pool: Vec<_> = st
                            .zones
                            .battlefield
                            .iter()
                            .chain(&st.zones.command)
                            .copied()
                            .filter(|&id| st.object(id).owner == p && st.is_commander(id))
                            .collect();
                        match pool.as_slice() {
                            [] => None,
                            [id] => Some(*id),
                            _ => {
                                self.work.push(Work::ChooseCommanderManaValue);
                                let options = pool
                                    .into_iter()
                                    .map(|card| OptionDesc::Card { card })
                                    .collect();
                                return Break(Pause::AskOne(p, ChoiceKind::ChooseCards, options));
                            }
                        }
                    };
                    self.x = commander.map_or(0, |id| chars(st, id).mana_value());
                }
                Work::ChooseEntry {
                    cards,
                    up_to,
                    tapped,
                    counters,
                    entering,
                } => self.resume_choose_entry(
                    st,
                    &mut input,
                    returns::ChooseEntryStep {
                        cards,
                        up_to,
                        tapped,
                        counters,
                        entering,
                    },
                )?,
                Work::RecoverMilled { cards, must, up_to } => {
                    self.resume_recover_milled(st, &mut input, cards, must, up_to)?
                }
                Work::ChooseDrawn { count, life } => {
                    self.resume_choose_drawn(st, &mut input, count, life)?
                }
                Work::OrderDrawn { life } => {
                    let inp = input.take().expect("order of chosen cards");
                    for &i in inp.order().iter().rev() {
                        let OptionDesc::Card { card } = inp.decision.options[i] else {
                            unreachable!()
                        };
                        self.work.push(Work::PayForDrawn { card, life });
                    }
                }
                Work::PayForDrawn { card, life } => {
                    self.resume_pay_for_drawn(st, &mut input, card, life)?
                }
                Work::SacrificeTargetOrDamage { object, amount } => {
                    let player = crate::layers::controller_of(st, object);
                    let moves = self.allowed_sacrifices(st, core::iter::once(object));
                    if !moves.is_empty() && input.is_none() {
                        self.work
                            .push(Work::SacrificeTargetOrDamage { object, amount });
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::Sacrifice,
                            Primitive::PickN { min: 0, max: 1 },
                            vec![OptionDesc::Card { card: object }],
                        ));
                    }
                    let paid =
                        !moves.is_empty() && input.take().is_some_and(|i| i.picked_one().is_some());
                    st.emit(Event::UnlessPaid {
                        player,
                        object: self.object.expect("started"),
                        paid,
                    });
                    let events = if paid {
                        moves
                    } else {
                        vec![self.damage(st, DamageTarget::Player(player), amount)]
                    };
                    let apply = self.apply(st, events);
                    return Break(Pause::push(apply));
                }
                Work::TapEntrant {
                    k,
                    player,
                    entrant,
                    unpaid,
                } => self.resume_tap_entrant(st, &mut input, k, player, entrant, unpaid)?,
                Work::DrawForHandExiles { owner, cards } => {
                    // CR 400.7. Check the actual destination after replacements.
                    let n = st
                        .zones
                        .exile
                        .iter()
                        .filter(|&&id| cards.contains(&st.object(id).card_instance))
                        .count() as u32;
                    if st.in_game(owner)
                        && let Some(draw) = Proposed::draws(owner, n)
                    {
                        let apply = self.apply(st, vec![draw]);
                        return Break(Pause::push(apply));
                    }
                }
                Work::ChooseCardName { count, k, search } => {
                    self.resume_choose_card_name(st, &mut input, count, k, search)?
                }
                Work::RevealNamed(name) => self.resume_reveal_named(st, name),
                Work::ChooseRingBearer => self.resume_choose_ring_bearer(st, &mut input)?,
                Work::DivideFound {
                    opponent,
                    choose,
                    to_hand,
                } => {
                    let mut cards = self.findable_noted(st);
                    cards.retain(|id| st.object(*id).zone == Zone::Library);
                    if !cards.is_empty() {
                        // Never disclose the library's order to the opponent.
                        cards.sort_by(|a, b| {
                            (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b))
                        });
                        let count = cards.len().min(choose as usize);
                        self.work.push(Work::Piles {
                            cards,
                            step: PileStep::Assign {
                                opponent,
                                count,
                                to_hand,
                                lands: false,
                            },
                        });
                    }
                }
                Work::FinishPiles(mut cards) => {
                    cards.retain(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library));
                    if !cards.is_empty() {
                        st.emit(Event::NoLongerRevealed { cards });
                    }
                }
                Work::OpposingPiles {
                    groups,
                    first,
                    chosen,
                } => self.resume_opposing_piles(st, &mut input, groups, first, chosen)?,
                Work::DividePermanents {
                    player,
                    cards,
                    first: None,
                } => {
                    let Some(inp) = input.take() else {
                        let max = cards.len();
                        let options = cards
                            .iter()
                            .map(|&card| OptionDesc::Card { card })
                            .collect();
                        let separator = self.controller;
                        self.work.push(Work::DividePermanents {
                            player,
                            cards,
                            first: None,
                        });
                        return Break(Pause::Ask(
                            separator,
                            ChoiceKind::SeparatePermanents { player },
                            Primitive::PickN { min: 0, max },
                            options,
                        ));
                    };
                    let picked = picked_cards(&inp);
                    let first = cards
                        .iter()
                        .copied()
                        .filter(|id| picked.contains(id))
                        .collect();
                    self.work.push(Work::DividePermanents {
                        player,
                        cards,
                        first: Some(first),
                    });
                }
                Work::DividePermanents {
                    player,
                    cards,
                    first: Some(first),
                } => {
                    let Some(inp) = input.take() else {
                        let options = permanent_piles(&cards, &first);
                        self.work.push(Work::DividePermanents {
                            player,
                            cards,
                            first: Some(first),
                        });
                        return Break(Pause::AskOne(player, ChoiceKind::SacrificePile, options));
                    };
                    let Some(OptionDesc::Pile { cards }) = inp.picked_one() else {
                        unreachable!("one pile")
                    };
                    let moves = self.allowed_sacrifices(st, cards.iter().copied());
                    if !moves.is_empty() {
                        let apply = self.apply(st, moves);
                        return Break(Pause::push(apply));
                    }
                }
                Work::PrivatePiles {
                    cards,
                    face_up,
                    step,
                } => self.resume_private_piles(st, &mut input, cards, face_up, step)?,
                Work::Piles { cards, step } => self.resume_piles(st, &mut input, cards, step)?,
                Work::TokenTriggers {
                    k,
                    ability,
                    tokens_from,
                    token,
                    count,
                } => {
                    // CR 111.2, 614.6. Identity of the creation
                    // template and creator, independent of any
                    // subsequent changes to type or control.
                    let created = st
                        .objects
                        .values()
                        .filter(|o| {
                            o.card_instance.0 >= tokens_from
                                && o.zone == Zone::Battlefield
                                && o.is_token
                                && o.card == token
                                && o.owner == self.controller
                        })
                        .count() as u32;
                    self.reflexive_triggers(k, ability, created / count);
                }
                Work::CounterTriggers {
                    k,
                    ability,
                    kind,
                    before,
                } => {
                    let now = st
                        .objects
                        .get(&self.source)
                        .filter(|o| o.zone == Zone::Battlefield)
                        .map_or(0, |o| o.counters_of(kind));
                    self.reflexive_triggers(k, ability, now.saturating_sub(before));
                }
                Work::CollectEvidence {
                    k,
                    ability,
                    x,
                    selected,
                } => self.resume_evidence(st, &mut input, k, ability, x, selected)?,
                Work::ReflexiveX { k, ability, color } => {
                    self.resume_reflexive_x(st, &mut input, k, ability, color)?
                }
                Work::LifeRoundsForTokens {
                    token,
                    totals,
                    next,
                    any_paid,
                } => self.resume_life_rounds(st, &mut input, token, totals, next, any_paid)?,
                Work::PayForLifeGainDraw { k }
                | Work::PayLifeForDraw { k }
                | Work::PayManaForDraw { k, .. } => {
                    self.resume_pay_to_draw(st, &mut input, item, k)?
                }
                Work::PayAvailable { cost, x } => {
                    let player = self.controller;
                    st.emit(Event::UnlessPaid {
                        player,
                        object: self.object.expect("started"),
                        paid: true,
                    });
                    let source = self.payment_source(st, &cost);
                    let mut payment =
                        crate::frames::cast::CastFrame::payment(player, source, *cost, self.object);
                    payment.x = x.unwrap_or(0);
                    return Break(Pause::push(Frame::cast(payment)));
                }
                Work::PayForExchanged { k } | Work::PayForReturn { k } => {
                    if let Some(id) = self.obj(st, k, ObjRef::Target(0)) {
                        let empty = Effect::Seq(Vec::new());
                        let (paid, unpaid) = if matches!(item, Work::PayForReturn { .. }) {
                            (
                                Effect::ReturnToBattlefield {
                                    what: ObjRef::Target(0),
                                },
                                empty,
                            )
                        } else {
                            (
                                empty,
                                Effect::SacrificeIt {
                                    what: ObjRef::Target(0),
                                },
                            )
                        };
                        self.work.push(Work::Pay {
                            k,
                            player: self.controller,
                            cost: Box::new(card_model::Cost {
                                energy: chars(st, id).mana_value(),
                                ..Default::default()
                            }),
                            paid: Box::new(paid),
                            unpaid: Box::new(unpaid),
                        });
                    }
                }
                price
                @ (Work::DrawUnlessPayment { .. } | Work::DiscardOrSacrificeToDraw { .. }) => {
                    self.resume_draw_unless_payment(st, &mut input, price)?
                }
                // CR 603.2h. Another pending instance can already
                // have used the only optional payment this turn.
                Work::Pay { .. }
                    if self.ability.is_some_and(|a| {
                        st.catalog.ability(a).once_life_token()
                            && st.actions_taken_this_turn.contains(&(
                                self.source,
                                st.catalog.printed_ability(a),
                                self.controller,
                            ))
                    }) => {}
                Work::Pay {
                    k,
                    player,
                    cost,
                    paid,
                    unpaid,
                } => self.resume_pay(
                    st,
                    &mut input,
                    payments::PayStep {
                        k,
                        player,
                        cost,
                        paid,
                        unpaid,
                    },
                )?,
                Work::OfferSpellCopies {
                    original,
                    pending,
                    accepted,
                } => self.resume_offer_spell_copies(st, &mut input, original, pending, accepted)?,
                Work::CopyRecastPair(index) => {
                    let grant = card_model::AbilityId::granted(self.card, index);
                    let spells = st
                        .lasting
                        .iter()
                        .filter(|e| e.source == self.source && e.abilities == [grant])
                        .filter_map(|e| e.about)
                        .filter(|id| {
                            st.stack_object(*id)
                                .is_some_and(|so| so.kind == StackKind::Spell)
                        })
                        .collect();
                    self.order_stack_copies(st, spells, 2);
                }
                Work::OrderStackCopies(originals) => {
                    let order = if let Some(inp) = input.take() {
                        inp.order().iter().map(|&i| originals[i]).collect()
                    } else {
                        let options = originals
                            .iter()
                            .map(|&card| OptionDesc::Card { card })
                            .collect();
                        self.work.push(Work::OrderStackCopies(originals));
                        let player = self.controller;
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::OrderStackCopies,
                            Primitive::Order,
                            options,
                        ));
                    };
                    self.queue_stack_copies(order);
                }
                Work::OrderCopies {
                    original,
                    controller,
                    targets,
                } => self.resume_order_copies(st, &mut input, original, controller, targets)?,
                Work::CopySpellWithHaste {
                    original,
                    remaining,
                } => self.resume_copy_spell(
                    st,
                    &mut input,
                    copies::CopySpellStep {
                        fixed_targets: Vec::new(),
                        grant: copies::CopyGrant::Haste,
                        copier: None,
                        original,
                        remaining,
                        extra: 0,
                        new_targets: true,
                        except: Vec::new(),
                    },
                )?,
                Work::CopySpell {
                    fixed_targets,
                    haste_and_sacrifice,
                    copier,
                    original,
                    remaining,
                    extra,
                    new_targets,
                    except,
                } => self.resume_copy_spell(
                    st,
                    &mut input,
                    copies::CopySpellStep {
                        fixed_targets,
                        grant: haste_and_sacrifice.map_or(
                            copies::CopyGrant::None,
                            copies::CopyGrant::HasteAndSacrifice,
                        ),
                        copier,
                        original,
                        remaining,
                        extra,
                        new_targets,
                        except,
                    },
                )?,
                Work::ColorEvasion {
                    k,
                    toxic,
                    restrictions,
                } => {
                    if !st.in_game(self.controller) {
                        continue;
                    }
                    let Some(&card_model::Chosen::Color(color)) = self.chosen.first() else {
                        unreachable!("just chose a color")
                    };
                    let mut granted: Vec<_> =
                        toxic.into_iter().map(card_model::Keyword::Toxic).collect();
                    granted.push(card_model::Keyword::HexproofFrom(
                        card_model::Quality::Color(color),
                    ));
                    self.queue_effect(
                        k,
                        Effect::Lasting {
                            abilities: vec![restrictions[color as usize]],
                            about: Some(ObjRef::Target(0)),
                            until_end_of_turn: true,
                            while_source: false,
                            until_your_next_turn: false,
                            until_your_turn_begins: false,
                            until_your_next_end_step: false,
                        },
                    );
                    self.queue_effect(
                        k,
                        Effect::Apply {
                            what: ObjRef::Target(0),
                            effects: vec![card_model::ContinuousEffect::AddKeywords(granted)],
                            until_end_of_turn: true,
                        },
                    );
                }
                Work::ReturnChosenTypes { pending, types } => {
                    self.resume_return_chosen_types(st, &mut input, pending, types)?
                }
                Work::ExileExceptChosenColors { pending, choices } => {
                    self.resume_exile_except_chosen_colors(st, &mut input, pending, choices)?
                }
                Work::TypeWord { object, to } => {
                    let Some(answer) = input.take() else {
                        let player = self.controller;
                        self.work.push(Work::TypeWord { object, to });
                        // CR 205.3m. A fixed public order, independent of
                        // both players' decks and the affected object's text.
                        let options = card_model::CreatureType::all()
                            .map(|name| OptionDesc::CreatureType { name })
                            .collect();
                        return Break(Pause::AskOne(
                            player,
                            ChoiceKind::ReplaceCreatureType { object, to },
                            options,
                        ));
                    };
                    let Some(&OptionDesc::CreatureType { name }) = answer.picked_one() else {
                        unreachable!("validated creature type");
                    };
                    execute(
                        st,
                        GameAction::ChangeTypeWord {
                            player: self.controller,
                            object,
                            word: card_model::TypeWord { from: name, to },
                        },
                    );
                }
                Work::Choose { what } => match input.take() {
                    None if st.in_game(self.controller) => {
                        let controller = self.controller;
                        let object = self.object.expect("resolving");
                        let options = crate::chosen::options(st, controller, what);
                        self.work.push(Work::Choose { what });
                        return Break(Pause::AskOne(
                            controller,
                            ChoiceKind::Choose {
                                what,
                                object,
                                ability: None,
                            },
                            options,
                        ));
                    }
                    // CR 800.4a: a player who has left the game chooses nothing.
                    None => {}
                    Some(inp) => {
                        let chosen =
                            crate::chosen::answer(inp.picked_one().expect("one option is picked"));
                        st.emit(Event::Chose {
                            player: self.controller,
                            object: self.object.expect("resolving"),
                            chosen,
                        });
                        self.chosen.retain(|c| c.of() != chosen.of());
                        self.chosen.insert(0, chosen);
                    }
                },
                Work::ChooseRoom => {
                    let object = if let Some(inp) = input.take() {
                        let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                            unreachable!("a Room is picked")
                        };
                        *card
                    } else {
                        let rooms = self.rooms_to_unlock(st);
                        match rooms.as_slice() {
                            [] => continue,
                            [id] => *id,
                            _ => {
                                let chooser = self.controller;
                                self.work.push(Work::ChooseRoom);
                                return Break(Pause::AskOne(
                                    chooser,
                                    ChoiceKind::ChooseCards,
                                    rooms
                                        .into_iter()
                                        .map(|card| OptionDesc::Card { card })
                                        .collect(),
                                ));
                            }
                        }
                    };
                    self.work.push(Work::ChooseDoor {
                        object,
                        allow_lock: false,
                    });
                }
                Work::ChooseDoor { object, allow_lock } => {
                    self.resume_choose_door(st, &mut input, object, allow_lock)?
                }
                Work::ChooseOne {
                    k,
                    chooser,
                    options,
                } => self.resume_choose_one(st, &mut input, k, chooser, options)?,
                Work::CastOwnerLoss { before } => {
                    // CR 601.2i, 608.2h. The casting records have the
                    // owner and spell face on the stack. The batch is
                    // applied after all the casting decisions.
                    let losses: Vec<_> = st
                        .player(self.controller)
                        .cast_this_turn
                        .iter()
                        .skip(before)
                        .filter(|s| st.in_game(s.owner))
                        .map(|s| Proposed::LoseLife {
                            player: s.owner,
                            amount: s.chars.mana_value(),
                        })
                        .collect();
                    if !losses.is_empty() {
                        let apply = self.apply(st, losses);
                        return Break(Pause::push(apply));
                    }
                }
                Work::LandUnlessCast { k, before } => {
                    if st.player(self.controller).cast_this_turn.len() == before {
                        self.queue_effect(k, Self::optional_hand_entry(CardType::Land));
                    }
                }
                Work::UnlessCast { k, before, amount } => {
                    if st.player(self.controller).cast_this_turn.len() == before {
                        self.queue_effect(
                            k,
                            Effect::DealDamage {
                                to: TargetRef::Players(PlayerRef::EachOpponent),
                                amount: Amount::Fixed(amount),
                                by: DamageBy::This,
                            },
                        );
                    }
                }
                Work::CastResult {
                    k,
                    before,
                    if_cast,
                    then,
                } => {
                    let cast = st.player(self.controller).cast_this_turn.len() > before;
                    if cast == if_cast {
                        self.work.push(Work::Eval { k, effect: then });
                    }
                }
                Work::IfDone { k, then, since } => {
                    if st.event_count > since {
                        self.work.push(Work::Eval { k, effect: then });
                    }
                }
                Work::Unattach { host, keyword } => {
                    self.resume_unattach(st, &mut input, host, keyword)?
                }
                Work::EquipPlaneswalker { equipment, host } => {
                    attachments::pause(crate::frames::AttachmentFrame::one(
                        st, equipment, host, true,
                    ))?;
                }
                Work::AssignAttachments { remaining, chosen } => {
                    self.resume_assign_attachments(st, &mut input, remaining, chosen)?
                }
                Work::ChooseEquipmentBearer(hosts) => {
                    self.choose_equipment_bearer(st, &mut input, hosts)?
                }
                Work::AttachAny { .. }
                | Work::AttachAllControlledEquipment { .. }
                | Work::AttachPlayerAuras { .. } => self.resume_attach_any(st, &mut input, item)?,
                Work::OrderAttachments { host } => {
                    let inp = input.take().expect("attachment order");
                    let attachments = inp
                        .order()
                        .iter()
                        .map(|&i| match inp.decision.options[i] {
                            OptionDesc::Card { card } => (card, host),
                            _ => unreachable!(),
                        })
                        .collect();
                    attachments::pause(crate::frames::AttachmentFrame::moving(st, attachments))?;
                }
                Work::AttachNotedEquipment { hosts, equipment } => {
                    self.resume_attach_noted_equipment(st, &mut input, hosts, equipment)?
                }
                Work::ChooseEquipment {
                    hosts,
                    from_source,
                    optional,
                } => self.resume_choose_equipment(st, &mut input, hosts, from_source, optional)?,
                Work::ReturnAttachments { host, cards } => {
                    self.resume_return_attachments(st, host, cards)?
                }
                Work::OfferEquipmentHost(card) | Work::RequireEquipmentHost(card) => {
                    self.resume_offer_equipment_host(st, &mut input, item, card)?
                }
                Work::Attach {
                    what,
                    hosts,
                    chooser,
                } => self.resume_attach(st, &mut input, what, hosts, chooser)?,
                Work::MillForSpell { player, name } => {
                    let crate::actions::ActionResult::Random(roll) =
                        execute(st, GameAction::Random { below: 3 })
                    else {
                        unreachable!()
                    };
                    self.work.push(Work::FindDifferent { player, name });
                    let apply = self.apply(
                        st,
                        vec![Proposed::Mill {
                            player,
                            count: 1 + roll,
                            order: true,
                        }],
                    );
                    return Break(Pause::push(apply));
                }
                Work::OrderMilled { player, cards } => {
                    // Earlier saves carried this choice in Resolve.
                    if let Some(inp) = input.take() {
                        crate::frames::apply::order_arrivals(st, player, cards, Some(inp));
                    } else {
                        return Break(Pause::push(Frame::OrderMilled { player, cards }));
                    }
                }
                Work::VillainousChoice { k, players, choice } => {
                    self.resume_villainous_choice(st, &mut input, k, players, choice)?
                }
                Work::VillainousExile { players, count } => {
                    self.resume_villainous_exile(st, &mut input, players, count)?
                }
                Work::DamageFromExile { player, cards } => {
                    let amount = st
                        .objects
                        .values()
                        .filter(|o| {
                            o.zone == Zone::Exile
                                && o.face_down.is_none()
                                && cards.contains(&o.card_instance)
                        })
                        .fold(0u32, |n, o| n.saturating_add(chars(st, o.id).mana_value()));
                    if amount > 0 && st.in_game(player) {
                        let damage = self.damage(st, DamageTarget::Player(player), amount);
                        let apply = self.apply(st, vec![damage]);
                        return Break(Pause::push(apply));
                    }
                }
                Work::ExileNonlands {
                    players,
                    pending,
                    found,
                    after_exclusion,
                } => self.resume_exile_nonlands(st, players, pending, found, after_exclusion)?,
                Work::OfferExiled {
                    cards,
                    after_exclusion,
                } => self.resume_offer_exiled(st, &mut input, cards, after_exclusion)?,
                Work::ExileToPermanents {
                    remaining,
                    previous,
                    found,
                } => self.resume_permanent_exile(st, remaining, previous, found)?,
                Work::ExileThroughType {
                    player,
                    kind,
                    seen,
                    previous,
                } => {
                    if let Some(top) =
                        self.next_exile(st, player, seen, previous, |id| chars(st, id).is(kind))
                    {
                        self.work.push(Work::ExileThroughType {
                            player,
                            kind,
                            seen: self.noted.len(),
                            previous: Some(top),
                        });
                        let apply = self.apply(
                            st,
                            vec![Proposed::moving(top, Zone::Exile, MoveCause::Rule)],
                        );
                        return Break(Pause::push(apply));
                    }
                }
                Work::ExileToManaValue {
                    mut remaining,
                    seen,
                    previous,
                } => {
                    if let Some(top) =
                        self.next_total_exile(st, self.controller, &mut remaining, seen, previous)
                    {
                        self.work.push(Work::ExileToManaValue {
                            remaining,
                            seen: self.noted.len(),
                            previous: Some(top),
                        });
                        let apply = self.apply(
                            st,
                            vec![Proposed::moving(top, Zone::Exile, MoveCause::Rule)],
                        );
                        return Break(Pause::push(apply));
                    }
                }
                Work::OpponentsExileToManaValue { mut progress, seen } => {
                    // CR 608.2f. All unfinished opponents act together.
                    let mut moves = Vec::new();
                    progress.retain_mut(|(player, remaining, previous)| {
                        let Some(top) =
                            self.next_total_exile(st, *player, remaining, seen, *previous)
                        else {
                            return false;
                        };
                        *previous = Some(top);
                        moves.push(Proposed::moving(top, Zone::Exile, MoveCause::Rule));
                        true
                    });
                    if !moves.is_empty() {
                        self.work.push(Work::OpponentsExileToManaValue {
                            progress,
                            seen: self.noted.len(),
                        });
                        let apply = self.apply(st, moves);
                        return Break(Pause::push(apply));
                    }
                }
                Work::CastForDiscard { card } => {
                    self.resume_cast_for_discard(st, &mut input, card)?
                }
                Work::ExileForCast {
                    rule,
                    players,
                    found,
                    seen,
                    previous,
                    value,
                } => self.resume_exile_for_cast(
                    st,
                    casting::ExileForCastStep {
                        rule,
                        players,
                        found,
                        seen,
                        previous,
                        value,
                    },
                )?,
                search @ (Work::Cascade
                | Work::Discover { .. }
                | Work::FindDifferent { .. }
                | Work::FindSpellType { .. }) => self.resume_cascade(st, search)?,
                Work::DiscoverHand { card } => {
                    // A spell that was cast has already changed zones and
                    // become a new object (CR 400.7). Do not include this
                    // card in the remaining random bottom, even if the
                    // move to hand is itself replaced.
                    self.noted.retain(|n| n.object != card);
                    if st.objects.get(&card).is_some_and(|o| o.zone == Zone::Exile) {
                        let apply = self.apply(
                            st,
                            vec![Proposed::moving(card, Zone::Hand, MoveCause::Rule)],
                        );
                        return Break(Pause::push(apply));
                    }
                }
                Work::Discovered {
                    limit,
                    player,
                    reward,
                    noted,
                    noting,
                } => {
                    self.noted = noted;
                    self.noting = noting;
                    execute(
                        st,
                        GameAction::Discover {
                            player: player.unwrap_or(self.controller),
                            amount: limit,
                        },
                    );
                    if let Some((token, count)) = reward
                        && count > 0
                        && st.in_game(self.controller)
                    {
                        let apply = self.apply(
                            st,
                            vec![Self::tokens(token, self.controller, count, true, false)],
                        );
                        return Break(Pause::push(apply));
                    }
                }
                Work::ReturnCascaded => {
                    // CR 400.7j, 702.85b. Notes can follow a land onto
                    // the battlefield. Only return cards still in exile.
                    self.noted.retain(|n| n.at == Zone::Exile);
                    let cards = self.findable_noted(st);
                    self.noted.clear();
                    if cards.len() > 1 {
                        // CR 401.4. Independent random orders when
                        // several libraries supplied the cards.
                        for player in st.apnap_order().into_iter().rev() {
                            let owned: Vec<_> = cards
                                .iter()
                                .map(|&id| st.object(id))
                                .filter(|o| o.owner == player)
                                .map(|o| o.card_instance)
                                .collect();
                            if owned.len() > 1 {
                                self.work.push(Work::RandomBottom {
                                    library: Some(player),
                                    cards: owned,
                                });
                            }
                        }
                    }
                    if !cards.is_empty() {
                        let moves = cards
                            .into_iter()
                            .map(|o| move_to(o, CardDest::LibraryBottom))
                            .collect();
                        let apply = self.apply(st, moves);
                        return Break(Pause::push(apply));
                    }
                }
                Work::RandomBottom { library, cards } => {
                    // Move in the public exile order. Shuffle only inside
                    // the hidden library, so zone events cannot leak the
                    // order. Exclude anything redirected by a replacement.
                    let player = library.unwrap_or(self.controller);
                    let bottom: Vec<_> = st
                        .zones
                        .list(Zone::Library, player)
                        .iter()
                        .copied()
                        .filter(|id| cards.contains(&st.object(*id).card_instance))
                        .collect();
                    if bottom.len() > 1 {
                        execute(
                            st,
                            GameAction::ArrangeLibrary {
                                player,
                                top: Vec::new(),
                                bottom,
                                random_bottom: true,
                            },
                        );
                    }
                }
                Work::Miracle { card, ability } | Work::Madness { card, ability } => {
                    self.resume_miracle(st, &mut input, card, ability)?
                }
                Work::GrantPrivatePlay { player, permission } => {
                    for object in self.findable_noted(st) {
                        let o = st.object(object);
                        if o.zone == Zone::Exile
                            && o.face_down == Some(card_model::FaceDown::Exiled)
                        {
                            execute(
                                st,
                                GameAction::GrantPrivatePlay {
                                    object,
                                    player,
                                    permission,
                                },
                            );
                        }
                    }
                }
                Work::BargainCast { max_mana_value } => {
                    self.resume_bargain_cast(st, max_mana_value)
                }
                Work::UncastToHand { card } => {
                    // CR 400.7. A spell cast this way is a new
                    // object, even if it has returned to exile.
                    if st.objects.get(&card).is_some_and(|o| o.zone == Zone::Exile) {
                        let apply = self.apply(
                            st,
                            vec![Proposed::moving(card, Zone::Hand, MoveCause::Rule)],
                        );
                        return Break(Pause::push(apply));
                    }
                }
                // CR 603.2h. Skip earlier instances whose action was
                // already taken by this controller.
                Work::PlayNow { .. }
                    if self.ability.is_some_and(|a| {
                        st.actions_taken_this_turn.contains(&(
                            self.source,
                            st.catalog.printed_ability(a),
                            self.controller,
                        ))
                    }) => {}
                Work::PlayOpponentsExile { left } => {
                    // CR 406.3, 608.2g. Recheck the public choices after
                    // payment of each previous spell's additional costs.
                    let cards = st
                        .zones
                        .exile
                        .iter()
                        .copied()
                        .filter(|&id| {
                            let o = st.object(id);
                            o.owner != self.controller
                                && st.in_game(o.owner)
                                && crate::copy::is_face_up_card(o)
                        })
                        .collect();
                    self.resume_play_now(
                        st,
                        &mut input,
                        casting::PlayNowStep {
                            pool: casting::PlayPool::OpponentsExile,
                            caster: None,
                            any_type: false,
                            shared_limit: None,
                            private_hand: false,
                            cards,
                            faces: true,
                            cast_only: true,
                            spells: Vec::new(),
                            free: true,
                            optional: true,
                            left: Some(left),
                        },
                    )?
                }
                Work::PlayCopyForPrice { card, price } => self.resume_play_now(
                    st,
                    &mut input,
                    casting::PlayNowStep {
                        pool: casting::PlayPool::SingleForPrice { card, price },
                        caster: None,
                        any_type: false,
                        shared_limit: None,
                        private_hand: false,
                        cards: vec![card],
                        faces: true,
                        cast_only: true,
                        spells: Vec::new(),
                        free: false,
                        optional: true,
                        left: Some(1),
                    },
                )?,
                Work::PlayForLife { price, spells } => {
                    let p = self.controller;
                    let cards = st.zones.hands[p.index()]
                        .iter()
                        .chain(&st.zones.graveyards[p.index()])
                        .copied()
                        .collect();
                    self.resume_play_now(
                        st,
                        &mut input,
                        casting::PlayNowStep {
                            pool: casting::PlayPool::ForLife(price),
                            caster: None,
                            any_type: false,
                            shared_limit: None,
                            private_hand: true,
                            cards,
                            faces: true,
                            cast_only: true,
                            spells,
                            free: false,
                            optional: true,
                            left: Some(1),
                        },
                    )?
                }
                Work::PlayNow {
                    caster,
                    any_type,
                    shared_limit,
                    private_hand,
                    cards,
                    faces,
                    cast_only,
                    spells,
                    free,
                    optional,
                    left,
                } => self.resume_play_now(
                    st,
                    &mut input,
                    casting::PlayNowStep {
                        pool: casting::PlayPool::Stored,
                        caster,
                        any_type,
                        shared_limit,
                        private_hand,
                        cards,
                        faces,
                        cast_only,
                        spells,
                        free,
                        optional,
                        left,
                    },
                )?,
                Work::RepeatForColor { k, nonland } => {
                    // CR 105, 701.17c. Compare each eligible card with
                    // the earlier cards. Even after a doubled mill,
                    // multiple matching pairs cause only one repeat.
                    let mut seen = Vec::new();
                    let repeat = self.findable_noted(st).into_iter().any(|id| {
                        let card = st.object(id);
                        if !card.arrived.milled
                            || card.face_down.is_some()
                            || !crate::copy::is_card(card)
                        {
                            return false;
                        }
                        let c = chars(st, id);
                        if nonland && c.is(card_model::CardType::Land) {
                            return false;
                        }
                        if c.colors.iter().any(|color| seen.contains(color)) {
                            return true;
                        }
                        seen.extend(c.colors);
                        false
                    });
                    self.noted.clear();
                    if repeat {
                        self.queue_effect(k, Effect::RepeatMillForColor { nonland });
                    }
                }
                Work::RepeatForSubtype { k, token, subtype } => {
                    // CR 701.17c. Test the cards in their new public zone.
                    // Reward a matching mill once even if more than one
                    // card was milled. The repeat is independent of the
                    // counter being put on the source.
                    let repeat = self.findable_noted(st).into_iter().any(|id| {
                        st.object(id).arrived.milled && chars(st, id).has_subtype(subtype.name())
                    });
                    self.noted.clear();
                    if repeat {
                        self.queue_effect(k, Effect::RepeatTokenMill { token, subtype });
                        self.queue_effect(
                            k,
                            Effect::PutCounters {
                                what: ObjRef::This,
                                kind: card_model::CounterKind::LOYALTY,
                                count: Amount::Fixed(1),
                            },
                        );
                    }
                }
                Work::RepeatExileReturn(again) => {
                    self.resume_repeat_exile_return(st, &mut input, again)?
                }
                Work::ReturnNotedExiles => {
                    // CR 111.8. Tokens may leave but cannot return.
                    let cards = self
                        .findable_noted(st)
                        .into_iter()
                        .filter(|&id| !st.object(id).is_token)
                        .collect();
                    self.noted.clear();
                    self.return_targets(cards, None, &[], None, false);
                }
                Work::RepeatLandDraw { k, tapped, draws } => {
                    self.resume_repeat_land_draw(st, &mut input, k, tapped, draws)?
                }
                Work::DistributeBenefits { chosen, token } => {
                    self.resume_distribute_benefits(st, &mut input, chosen, token)?
                }
                Work::ChooseCounterRecipients {
                    pool,
                    kind,
                    count,
                    limit,
                } => {
                    self.resume_choose_counter_recipients(st, &mut input, pool, kind, count, limit)?
                }
                Work::CounterRecipient {
                    by,
                    pool,
                    kind,
                    count,
                    optional,
                } => self.resume_counter_recipient(
                    st,
                    &mut input,
                    counters::CounterRecipientStep {
                        by,
                        pool,
                        kind,
                        count,
                        optional,
                    },
                )?,
                Work::TurnUp(object) => {
                    let mut frames = Vec::new();
                    frames.extend(crate::frames::priority::turn_up_frames(st, object, None));
                    return Break(Pause::PushAll(frames));
                }
                Work::ChooseTurnUp { what, optional } => {
                    if let Some(inp) = input.take() {
                        if let Some(&id) = picked_cards(&inp).first() {
                            self.work.push(Work::TurnUp(id));
                        }
                        continue;
                    }
                    let mut pool = crate::layers::matching(st, &what, self.source, self.controller);
                    pool.retain(|&id| crate::layers::can_turn_face_up(st, id));
                    if pool.is_empty() || !st.in_game(self.controller) {
                        continue;
                    }
                    if !optional && pool.len() == 1 {
                        self.work.push(Work::TurnUp(pool[0]));
                        continue;
                    }
                    let controller = self.controller;
                    self.work.push(Work::ChooseTurnUp { what, optional });
                    return Break(Pause::Ask(
                        controller,
                        ChoiceKind::ChooseCards,
                        Primitive::PickN {
                            min: usize::from(!optional),
                            max: 1,
                        },
                        pool.into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    ));
                }
                Work::ChooseForCombat { pool, rule } => {
                    let Some(answer) = input.take() else {
                        let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
                        let max = pool.len();
                        self.work.push(Work::ChooseForCombat { pool, rule });
                        return Break(Pause::Ask(
                            self.controller,
                            ChoiceKind::ChooseCards,
                            Primitive::PickN { min: 0, max },
                            options,
                        ));
                    };
                    for card in picked_cards(&answer) {
                        self.rule_on_permanent(st, card, rule, true, None);
                    }
                }
                Work::ChooseDamageRedirect { pool, rule } => {
                    let recipient = if let Some(inp) = input.take() {
                        picked_cards(&inp).first().copied()
                    } else if pool.len() == 1 {
                        pool.first().copied()
                    } else {
                        let player = self.controller;
                        let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
                        self.work.push(Work::ChooseDamageRedirect { pool, rule });
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::ChooseCards,
                            Primitive::PickN { min: 1, max: 1 },
                            options,
                        ));
                    };
                    if let Some(id) = recipient {
                        self.rule_on_permanent(st, id, rule, true, None);
                    }
                }
                Work::ChooseForKeywords { k, pool, keywords } => {
                    let cards = if let Some(inp) = input.take() {
                        picked_cards(&inp)
                    } else if pool.len() == 1 {
                        pool
                    } else {
                        let player = self.controller;
                        let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
                        self.work
                            .push(Work::ChooseForKeywords { k, pool, keywords });
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::ChooseCards,
                            Primitive::PickN { min: 1, max: 1 },
                            options,
                        ));
                    };
                    self.add_continuous(
                        st,
                        k,
                        cards,
                        vec![ContinuousEffect::AddKeywords(keywords)],
                        true,
                        None,
                    );
                }
                Work::UntapChosen { what, n, must } => {
                    if let Some(inp) = input.take() {
                        Self::untap_set(st, picked_cards(&inp));
                        continue;
                    }
                    // CR 701.26b: only a tapped permanent can be untapped.
                    let pool: Vec<ObjectId> =
                        crate::layers::matching(st, &what, self.source, self.controller)
                            .into_iter()
                            .filter(|&o| st.object(o).tapped)
                            .collect();
                    let max = (n as usize).min(pool.len());
                    if max > 0 && st.in_game(self.controller) {
                        let controller = self.controller;
                        let options = pool
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect();
                        self.work.push(Work::UntapChosen { what, n, must });
                        return Break(Pause::Ask(
                            controller,
                            ChoiceKind::Untap,
                            Primitive::PickN {
                                min: if must { max } else { 0 },
                                max,
                            },
                            options,
                        ));
                    }
                }
                Work::Redirect { object, all } => {
                    self.resume_redirect(st, &mut input, object, all)?
                }
                Work::ReselectCopiedSpells {
                    original,
                    first_copy,
                } => {
                    // CR 608.2c, 707.10c. Triggered abilities wait.
                    // Process the original first, then its copies.
                    for object in st
                        .stack
                        .iter()
                        .skip(first_copy)
                        .rev()
                        .map(|s| s.id)
                        .chain([original])
                    {
                        self.work.push(Work::ChangeTargets {
                            object,
                            single: false,
                            chosen: Vec::new(),
                            fresh: false,
                            random_others: true,
                        });
                    }
                }
                Work::ChangeTargets {
                    object,
                    single,
                    chosen,
                    fresh,
                    random_others,
                } => self.resume_change_targets(
                    st,
                    &mut input,
                    targets::ChangeTargetsStep {
                        object,
                        single,
                        chosen,
                        chooser: if fresh {
                            targets::RetargetBy::NewCopy
                        } else {
                            targets::RetargetBy::Instruction
                        },
                        random_others,
                    },
                )?,
                Work::SpellControllerRetarget { object, chosen } => self.resume_change_targets(
                    st,
                    &mut input,
                    targets::ChangeTargetsStep {
                        object,
                        single: false,
                        chosen,
                        chooser: targets::RetargetBy::SpellController,
                        random_others: false,
                    },
                )?,
                Work::CheckEarthbend { first_id, ability } => {
                    let id = card_model::AbilityId::granted(self.card, ability);
                    if st.delayed.iter().any(|d| {
                        d.id >= first_id
                            && d.ability == id
                            && d.controller == self.controller
                            && d.source == self.source
                    }) {
                        crate::actions::bend(st, self.controller, crate::turn::Bend::Earth);
                    }
                }
                Work::BecomeRenowned => {
                    execute(
                        st,
                        GameAction::BecomeRenowned {
                            object: self.source,
                        },
                    );
                }
                Work::BecomeMonstrous { amount } => {
                    execute(
                        st,
                        GameAction::BecomeMonstrous {
                            object: self.source,
                            amount,
                        },
                    );
                }
                Work::NoteLife(ability) => {
                    if st
                        .objects
                        .get(&self.source)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                    {
                        let choice = crate::objects::LinkedChoice {
                            ability,
                            value: crate::objects::LinkedValue::LifeTotal(
                                st.player(self.controller).life,
                            ),
                        };
                        execute(
                            st,
                            GameAction::ChooseLinked {
                                source: self.source,
                                player: self.controller,
                                choice,
                            },
                        );
                    }
                }
                Work::NameSticker { reward, selected } => {
                    self.resume_name_sticker(st, &mut input, reward, selected)?
                }
                Work::TimeTravel { remaining, changes } => {
                    self.resume_time_travel(st, &mut input, remaining, changes)?
                }
                Work::AdjustCounters {
                    object,
                    kinds,
                    choose_one,
                    changes,
                } => {
                    self.resume_adjust_counters(st, &mut input, object, kinds, choose_one, changes)?
                }
                Work::AddExistingCounter {
                    target,
                    others,
                    fixed,
                    kinds,
                } => {
                    self.resume_add_existing_counter(st, &mut input, target, others, fixed, kinds)?
                }
                Work::MoveCounters(plan) => self.resume_move_counters(st, &mut input, plan)?,
                Work::RemoveAmongForResult {
                    k,
                    before,
                    chosen,
                    then,
                } => self.resume_remove_among(st, &mut input, k, before, chosen, then)?,
                Work::RemoveCounters {
                    from,
                    available,
                    total,
                    up_to,
                } => self.resume_remove_counters(st, &mut input, from, available, total, up_to)?,
                Work::CountDrawingOpponents {
                    before,
                    per_card,
                    counters,
                } => self.resume_count_drawing_opponents(st, before, per_card, counters)?,
                Work::DrawUpTo { player, max } => {
                    let n = match input.take() {
                        Some(inp) => match inp.response {
                            crate::decision::Response::Number(n) => n,
                            ref r => unreachable!("not a number: {r:?}"),
                        },
                        None if st.in_game(player) && max > 0 => {
                            self.work.push(Work::DrawUpTo { player, max });
                            return Break(Pause::Ask(
                                player,
                                ChoiceKind::DrawUpTo,
                                Primitive::PickNumber { min: 0, max },
                                Vec::new(),
                            ));
                        }
                        None => 0,
                    };
                    if n > 0 {
                        let events = Proposed::draws(player, n).into_iter().collect();
                        let apply = self.apply(st, events);
                        return Break(Pause::push(apply));
                    }
                }
                Work::PerPlayerRule {
                    players,
                    rule,
                    during_their_next_turn,
                } => {
                    for player in players {
                        // CR 611.2a. The lasting rule's controller
                        // determines the turn boundary. Store the other
                        // player independently of that duration.
                        let (controller, affected) = if during_their_next_turn {
                            (player, self.controller)
                        } else {
                            (self.controller, player)
                        };
                        execute(
                            st,
                            GameAction::AddLasting {
                                fixed_count: None,
                                source: self.source,
                                controller,
                                affected_player: Some(affected),
                                spell_name: None,
                                abilities: vec![card_model::AbilityId::granted(self.card, rule)],
                                about: None,
                                objects: Vec::new(),
                                while_source: false,
                                while_counter: None,
                                until_end_of_turn: false,
                                until_your_next_turn: during_their_next_turn,
                                until_your_turn_begins: !during_their_next_turn,
                                until_your_next_end_step: false,
                                until_end_of_combat: false,
                                while_controlled: false,
                            },
                        );
                    }
                }
                Work::CounterRecipients { kind, before } => {
                    // The intervening Apply can only add counters. No
                    // state-based actions have happened since this batch.
                    self.noted = before
                        .into_iter()
                        .filter_map(|(object, old)| {
                            let o = st.objects.get(&object)?;
                            (o.zone == Zone::Battlefield && o.counters_of(kind) > old).then_some(
                                NotedCard {
                                    object,
                                    at: Zone::Battlefield,
                                    findable: true,
                                    before: None,
                                    was_source: false,
                                },
                            )
                        })
                        .collect();
                }
                Work::PhaseTargets { k } => {
                    let options = self
                        .targeted_permanents(st, k)
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .collect();
                    self.phase_subset(st, &mut input, options, Work::PhaseTargets { k })?;
                }
                Work::PhaseProliferated { before } => {
                    // CR 614.6. Only positive placements count. This
                    // isolated batch adds counters and cannot remove
                    // any, with no state-based actions in between.
                    let player = self.controller;
                    let options: Vec<_> = before
                        .into_iter()
                        .filter_map(|(card, old)| {
                            let o = st.objects.get(&card)?;
                            (o.zone == Zone::Battlefield
                                && o.counters.values().copied().map(u64::from).sum::<u64>() > old
                                && crate::layers::controller_of(st, card) == player)
                                .then_some(OptionDesc::Card { card })
                        })
                        .collect();
                    self.phase_subset(
                        st,
                        &mut input,
                        options,
                        Work::PhaseProliferated { before: Vec::new() },
                    )?;
                }
                Work::RemainingProliferations(left) => {
                    if left > 1 {
                        self.work.push(Work::RemainingProliferations(left - 1));
                    }
                    if left > 0 {
                        self.work.push(Work::Proliferate);
                    }
                }
                Work::Proliferate => self.resume_proliferate(st, &mut input)?,
                Work::Explore {
                    remaining,
                    times,
                    replaced,
                } => self.resume_explore(st, &mut input, remaining, times, replaced)?,
                Work::ExploreGraveyard { player, card } => {
                    if !st.still_there(card) {
                        continue;
                    }
                    if let Some(inp) = input.take() {
                        if !picked_cards(&inp).is_empty() {
                            self.queue_moves(vec![move_to(card, CardDest::Graveyard)]);
                        }
                    } else {
                        self.work.push(Work::ExploreGraveyard { player, card });
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::ExploreGraveyard,
                            Primitive::PickN { min: 0, max: 1 },
                            vec![OptionDesc::Card { card }],
                        ));
                    }
                }
                Work::ChooseDamageRecipient { opponent, amount } => {
                    self.resume_choose_damage_recipient(st, &mut input, opponent, amount)?
                }
                Work::ChooseDamageSource(sources) => {
                    self.resume_choose_damage_source(st, &mut input, sources)?
                }
                Work::Soulbond => self.resume_soulbond(st, &mut input)?,
                Work::ConniveOrder { remaining } => {
                    self.resume_connive_order(st, &mut input, remaining)?
                }
                Work::ConniveAfterDraw { mut actor, applied } => {
                    actor.update(st);
                    let draws = self.connive_with_replacements(st, actor, 1, applied);
                    if !draws.is_empty() {
                        let apply = self.apply(st, draws);
                        return Break(Pause::push(apply));
                    }
                }
                Work::Connived { mut actor, count } => {
                    actor.update(st);
                    st.emit(Event::Connived {
                        object: actor.object,
                        player: actor.last.controller,
                        count,
                    });
                    crate::triggers::detect_connived(st, actor.object, &actor.last);
                }
                Work::Explored {
                    mut explorer,
                    revealed,
                } => {
                    // CR 701.20a. End the public reveal even if the card
                    // didn't move. It stays the same object in that case.
                    if let Some((card, _)) = revealed
                        && st.still_there(card)
                    {
                        st.emit(Event::NoLongerRevealed { cards: vec![card] });
                    }
                    explorer.update(st);
                    let land = revealed.map(|(_, land)| land);
                    st.emit(Event::Explored {
                        object: explorer.object,
                        player: explorer.last.controller,
                        land,
                    });
                    crate::triggers::detect_explored(st, explorer.object, &explorer.last, land);
                }
                Work::CopyOneEntrant => self.resume_copy_one_entrant(st, &mut input)?,
                Work::CombineCreatures {
                    kind,
                    groups,
                    chosen,
                } => self.resume_combine_creatures(st, &mut input, kind, groups, chosen)?,
                Work::CopyOtherSpellTarget => {
                    self.resume_copy_other_spell_target(st, &mut input)?
                }
                Work::ChooseCopyModel {
                    options,
                    optional,
                    until_end_of_turn,
                } => self.resume_choose_copy_model(
                    st,
                    &mut input,
                    options,
                    optional,
                    until_end_of_turn,
                )?,
                Work::CopyDifferentNames { options, chosen } => {
                    self.resume_copy_different_names(st, &mut input, options, chosen)?
                }
                Work::Populate {
                    permanent,
                    options,
                    gains,
                    tapped,
                    attacking,
                } => self.resume_populate(
                    st,
                    &mut input,
                    tokens::PopulateStep {
                        permanent,
                        options,
                        gains,
                        tapped,
                        attacking,
                    },
                )?,
                Work::Endure {
                    object,
                    player,
                    count,
                } => self.resume_endure(st, &mut input, object, player, count)?,
                Work::Fabricate { k, count } => self.resume_fabricate(st, &mut input, k, count)?,
                Work::Myriad => self.resume_myriad(st, &mut input)?,
                Work::TransformChoice { options } => {
                    self.resume_transform(st, &mut input, options, false)?
                }
                Work::TransformAny { options } => {
                    self.resume_transform(st, &mut input, options, true)?
                }
                Work::EmpowerJace { count } => self.resume_empower_jace(st, &mut input, count)?,
                Work::Amass {
                    k,
                    subtype,
                    count,
                    remember,
                } => self.resume_amass(st, &mut input, k, subtype, count, remember)?,
                Work::AmassType {
                    k,
                    subtype,
                    count,
                    army,
                } => self.resume_amass_type(st, k, subtype, count, army),
                Work::LifeDifferenceToken {
                    k,
                    players: [a, b],
                    token,
                } => {
                    let size = Amount::Fixed(st.player(a).life.abs_diff(st.player(b).life));
                    self.queue_effect(
                        k,
                        Effect::CreateSizedToken {
                            token,
                            who: PlayerRef::You,
                            count: Amount::Fixed(1),
                            stats: Box::new((size.clone(), size)),
                            tapped: false,
                            attacking: false,
                        },
                    );
                }
                Work::LifeLost { before } => {
                    self.life_lost = before
                        .iter()
                        .map(|&(p, life)| (life - st.player(p).life).max(0) as u32)
                        .sum();
                }
                Work::PlayerMay { k, player, effect } => {
                    self.resume_player_may(st, &mut input, k, player, effect)?
                }
                Work::AddManaCombination { player, of, count } => {
                    self.resume_add_mana_combination(st, &mut input, player, of, count)?
                }
                Work::AddManaOf {
                    player,
                    of,
                    count,
                    chooser,
                } => self.resume_add_mana_of(st, &mut input, player, of, count, chooser)?,
                Work::ChooseRemoval {
                    k,
                    pool,
                    one,
                    kind,
                    then,
                } => self.resume_choose_removal(
                    st,
                    &mut input,
                    counters::ChooseRemovalStep {
                        k,
                        pool,
                        one,
                        kind,
                        then,
                    },
                )?,
                Work::PowerFromRemoved { k, object, before } => {
                    if let Some(permanent) = st.objects.get(&object) {
                        let removed = before.into_iter().fold(0u32, |sum, (kind, n)| {
                            sum.saturating_add(n.saturating_sub(permanent.counters_of(kind)))
                        });
                        if removed > 0 {
                            let power = i32::try_from(removed).unwrap_or(i32::MAX);
                            self.queue_effect(
                                k,
                                Effect::Apply {
                                    what: ObjRef::This,
                                    effects: vec![ContinuousEffect::ModifyPT(power, 0)],
                                    until_end_of_turn: true,
                                },
                            );
                        }
                    }
                }
                Work::AfterEvolve { object, before } => {
                    if st.objects.get(&object).is_some_and(|o| {
                        o.zone == Zone::Battlefield
                            && o.counters_of(card_model::CounterKind::PlusOne) > before
                    }) {
                        crate::triggers::detect_evolved(st, object);
                    }
                }
                Work::CounterResult {
                    k,
                    kind,
                    before,
                    then,
                } => {
                    let removed = before.into_iter().fold(0u32, |n, (object, count)| {
                        n.saturating_add(
                            st.objects
                                .get(&object)
                                .filter(|o| matches!(o.zone, Zone::Battlefield | Zone::Exile))
                                .map_or(0, |o| count.saturating_sub(o.counters_of(kind))),
                        )
                    });
                    self.work.push(Work::Outcome(removed));
                    self.work.push(Work::Eval { k, effect: then });
                }
                Work::Outcome(_) | Work::ChosenRoll { .. } | Work::DiceCounts { .. } => {}
                Work::ChooseRoll { k, results, then } => {
                    let player = self.controller;
                    let Some(inp) = input.take() else {
                        self.work.push(Work::ChooseRoll { k, results, then });
                        let choices = results
                            .into_iter()
                            .enumerate()
                            .map(|(i, result)| OptionDesc::DieResult {
                                position: i as u8 + 1,
                                result,
                            })
                            .collect();
                        return Break(Pause::AskOne(player, ChoiceKind::ChooseDie, choices));
                    };
                    let Some(OptionDesc::DieResult { position, result }) = inp.picked_one() else {
                        unreachable!("validated die result")
                    };
                    st.emit(Event::DieChosen {
                        player,
                        position: *position,
                        result: *result,
                    });
                    self.work.push(Work::ChosenRoll {
                        chosen: *result,
                        other: results[usize::from(2 - *position)],
                    });
                    self.work.push(Work::Eval { k, effect: then });
                }
                Work::AttackRolls {
                    k,
                    rule,
                    sides,
                    players,
                    results,
                } => self.resume_attack_rolls(st, k, rule, sides, players, results)?,
                Work::EntryCounters { kind, total } => {
                    if total > 0 {
                        let Some(Frame::Apply(parent)) = st.frames.last_mut() else {
                            unreachable!("entry roll without a pending move")
                        };
                        let counters = match &mut parent.queue[0].event {
                            Proposed::Move { counters, .. }
                            | Proposed::TokenEnters { counters, .. } => counters,
                            _ => unreachable!("entry roll on a nonentry event"),
                        };
                        counters.push((kind, total));
                    }
                    // This subroutine has no stack object of its own. The
                    // parent move still owns the resolving permanent spell.
                    return Break(Pause::Finish(Flow::done()));
                }
                Work::RollDice {
                    k,
                    roll,
                    extra,
                    faces,
                } => self.resume_roll_dice(st, &mut input, k, roll, extra, faces)?,
                Work::ChooseCoinCount {
                    k,
                    min,
                    max,
                    won,
                    lost,
                } => self.resume_coin_count(st, &mut input, k, min..=max, won, lost)?,
                Work::StakedFlip {
                    k,
                    stake,
                    doublers,
                    coins,
                } => self.resume_staked_flip(st, &mut input, k, stake, doublers, coins)?,
                Work::OfferDoubleStakes { k, winner, next } => {
                    self.resume_double_stakes(st, &mut input, k, winner, next)?
                }
                Work::FlipUntilStop {
                    k,
                    player,
                    rewards,
                    wins,
                    doublers,
                    coins,
                } => self.resume_flip_until_stop(
                    st,
                    &mut input,
                    random::FlipStreakStep {
                        k,
                        player,
                        rewards,
                        wins,
                        doublers,
                        coins,
                    },
                )?,
                Work::NominateForDestruction { groups, chosen } => {
                    self.resume_nominate_for_destruction(st, &mut input, groups, chosen)?
                }
                Work::FlipForDestruction {
                    player,
                    faces,
                    doublers,
                } => self.resume_flip_for_destruction(st, &mut input, player, faces, doublers)?,
                Work::FlipCoin {
                    k,
                    player,
                    count,
                    no_call,
                    flipped,
                    wins,
                    doublers,
                    coins,
                    won_or_heads,
                    lost_or_tails,
                } => self.resume_flip_coin(
                    st,
                    &mut input,
                    random::FlipCoinStep {
                        k,
                        player,
                        count,
                        no_call,
                        flipped,
                        wins,
                        doublers,
                        coins,
                        won_or_heads,
                        lost_or_tails,
                    },
                )?,
                // CR 603.2h, 608.2c. Earlier instances already on the
                // stack still resolve, but no longer offer this action.
                Work::May { .. }
                    if self.ability.is_some_and(|a| {
                        st.actions_taken_this_turn.contains(&(
                            self.source,
                            st.catalog.printed_ability(a),
                            self.controller,
                        ))
                    }) => {}
                Work::TapForX { k, what, paid } => {
                    self.resume_tap_for_x(st, &mut input, k, what, paid)?
                }
                Work::May { k, effect } => self.resume_may(st, &mut input, k, effect)?,
                Work::AfterSacrificePayments { k, players, life } => {
                    let life = self.amount(st, k, &life);
                    if life > 0 {
                        self.work.push(Work::UnpaidLifeLoss { players, life });
                    }
                }
                Work::UnpaidLifeLoss { players, life } => {
                    let events: Vec<_> = players
                        .into_iter()
                        .filter(|&p| st.in_game(p))
                        .map(|player| Proposed::LoseLife {
                            player,
                            amount: life,
                        })
                        .collect();
                    if !events.is_empty() {
                        let apply = self.apply(st, events);
                        return Break(Pause::push(apply));
                    }
                }
                Work::EachPlayerChoose {
                    choice,
                    n,
                    order,
                    next,
                    chosen,
                } => self.resume_each_player_choose(
                    st,
                    &mut input,
                    each_player::EachPlayerChooseStep {
                        choice,
                        n,
                        order,
                        next,
                        chosen,
                    },
                )?,
                Work::ChooseCards {
                    spec,
                    order,
                    next,
                    chosen,
                    willing,
                    partial,
                    showing,
                } => self.resume_choose_cards(
                    st,
                    &mut input,
                    cards::ChooseCardsStep {
                        spec,
                        order,
                        next,
                        chosen,
                        willing,
                        partial,
                        showing,
                    },
                )?,
                Work::ExileUnchosen => {
                    let p = self.controller.index();
                    // CR 701.23f. A limit on what may be searched
                    // does not limit the separate exile instruction.
                    let mut rest = st.zones.libraries[p]
                        .iter()
                        .chain(&st.zones.graveyards[p])
                        .copied()
                        .filter(|&id| {
                            crate::copy::is_card(st.object(id))
                                && !self.noted.iter().any(|n| n.object == id)
                        })
                        .collect::<Vec<_>>();
                    // Do not expose the old library order through
                    // the order of the public moves.
                    rest.sort_unstable();
                    let moves = rest
                        .into_iter()
                        .map(|id| move_to(id, CardDest::Exile))
                        .collect();
                    self.work.push(Work::OrderFound);
                    self.queue_moves(moves);
                }
                Work::OrderFound => self.resume_order_found(st, &mut input)?,
                Work::ArrangeFound => {
                    let player = self.controller;
                    let cards = self
                        .noted
                        .iter()
                        .map(|n| n.object)
                        .filter(|id| {
                            st.objects
                                .get(id)
                                .is_some_and(|o| o.owner == player && o.zone == Zone::Library)
                        })
                        .collect();
                    self.work.push(Work::Place {
                        player,
                        by: player,
                        cards,
                        to: CardDest::LibraryTop,
                        random: false,
                        ordered: true,
                    });
                }
                Work::GrantSearch { found, granted } => {
                    self.resume_grant_search(st, &mut input, found, granted)?
                }
                Work::EndShown { cards } => {
                    // CR 701.20a: those that left are new objects (CR 400.7); the rest are
                    // hidden again unless still revealed for an activation.
                    let cards: Vec<ObjectId> = cards
                        .into_iter()
                        .filter(|c| !st.revealed_in_hand(*c))
                        .filter(|c| st.objects.get(c).is_some_and(|o| o.zone == Zone::Hand))
                        .collect();
                    if !cards.is_empty() {
                        st.emit(Event::NoLongerRevealed { cards });
                    }
                }
                Work::OfferCreation {
                    players,
                    token,
                    count,
                } => {
                    if count > 0 {
                        let events = players
                            .into_iter()
                            .filter(|p| st.in_game(*p))
                            .map(|p| Self::tokens(token, p, count, false, false))
                            .collect();
                        let apply = self.apply(st, events);
                        return Break(Pause::push(apply));
                    }
                }
                Work::Offer {
                    remaining,
                    accepted,
                    tokens,
                } => self.resume_offer(st, &mut input, remaining, accepted, tokens)?,
                Work::RepeatSearch => {
                    let Some(Work::ShuffleSearchers(players)) = self.work.last() else {
                        unreachable!("search reward before the final shuffle")
                    };
                    let n = players.iter().filter(|p| **p != self.controller).count();
                    for _ in 0..n {
                        self.land_search(vec![self.controller]);
                    }
                }
                Work::GiveLand { owner, cards } => {
                    self.resume_give_land(&mut input, owner, cards)?
                }
                Work::ShuffleSearchers(players) => {
                    let players = st
                        .apnap_order()
                        .into_iter()
                        .filter(|p| players.contains(p))
                        .collect();
                    self.work.push(Work::Shuffle { players });
                }
                Work::ReturnBeforeShuffle(player) => {
                    let card = if let Some(answer) = input.take() {
                        let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                            unreachable!()
                        };
                        *card
                    } else {
                        let options: Vec<_> = st
                            .zones
                            .battlefield
                            .iter()
                            .copied()
                            .filter(|&id| crate::layers::controller_of(st, id) == player)
                            .map(|card| OptionDesc::Card { card })
                            .collect();
                        if options.is_empty() {
                            continue;
                        }
                        self.work.push(Work::ReturnBeforeShuffle(player));
                        return Break(Pause::AskOne(player, ChoiceKind::ChooseCards, options));
                    };
                    self.work.push(Work::ShuffleNonlands(player));
                    self.queue_moves(vec![move_to(card, CardDest::Hand)]);
                }
                Work::Oubliette(mut chosen) => {
                    if let Some(answer) = input.take() {
                        let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                            unreachable!()
                        };
                        chosen.push(*card);
                    }
                    let options = self.oubliette_choices(st, &chosen);
                    if !options.is_empty() {
                        let player = self.controller;
                        self.work.push(Work::Oubliette(chosen));
                        return Break(Pause::AskOne(player, ChoiceKind::Sacrifice, options));
                    }
                    if chosen.is_empty() {
                        continue;
                    }
                    let events = chosen
                        .into_iter()
                        .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
                        .collect();
                    let apply = self.apply(st, events);
                    return Break(Pause::push(apply));
                }
                Work::DrawForRoom { left, cards } => self.resume_draw_for_room(st, left, cards)?,
                venture @ (Work::VentureUndercity(player) | Work::Venture(player)) => {
                    self.resume_venture_step(st, &mut input, venture, player)?
                }
                Work::ShuffleNonlands(player) => {
                    let mut owners = Vec::new();
                    let mut moves = Vec::new();
                    for &id in &st.zones.battlefield {
                        let c = chars(st, id);
                        if c.controller == player && !c.is(CardType::Land) {
                            let owner = st.object(id).owner;
                            if !owners.contains(&owner) {
                                owners.push(owner);
                            }
                            moves.push(move_to(id, CardDest::LibraryTop));
                        }
                    }
                    if !moves.is_empty() {
                        let mut players = st.apnap_order();
                        players.retain(|p| owners.contains(p));
                        self.work.push(Work::Shuffle { players });
                        self.queue_moves(moves);
                    }
                }
                Work::ShuffleSearch {
                    players,
                    found,
                    below,
                    hand_if,
                } => self.resume_shuffle_search(st, players, found, below, hand_if),
                Work::RevealByPermanentCount(counts) => self.reveal_by_permanent_count(st, counts),
                Work::EnterRevealedEnchantments(cards) => {
                    self.enter_revealed_enchantments(st, cards)
                }
                Work::OrderUnplacedCards { cards, ordered } => {
                    self.order_unplaced_cards(st, &mut input, cards, ordered)?
                }
                Work::Shuffle { players } => {
                    for player in players {
                        if st.in_game(player) {
                            execute(st, GameAction::Shuffle { player });
                        }
                    }
                }
                Work::ChooseLibraryEnds { groups, chosen } => {
                    self.resume_choose_library_ends(st, &mut input, groups, chosen)?
                }
                Work::OrderAtDepth {
                    player,
                    originals,
                    additional,
                    end,
                } => {
                    self.resume_order_at_depth(st, &mut input, player, originals, additional, end)?
                }
                Work::ChooseFound {
                    player,
                    found,
                    to,
                    decline_to_hand,
                } => {
                    self.resume_choose_found(st, &mut input, player, found, to, decline_to_hand)?
                }
                Work::Place {
                    player,
                    by,
                    cards,
                    to,
                    random,
                    ordered,
                } => self.resume_place(
                    st,
                    &mut input,
                    ordering::PlaceStep {
                        player,
                        by,
                        cards,
                        to,
                        random,
                        ordered,
                    },
                )?,
                Work::Meld {
                    primary,
                    partner,
                    kind,
                    result,
                } => self.resume_meld(
                    st,
                    &mut input,
                    card_model::MeldPair {
                        primary,
                        partner,
                        result,
                    },
                    permanents::MeldMode::Ordinary(kind),
                )?,
                Work::JoinMeld {
                    primary,
                    partner,
                    result,
                    other,
                } => self.join_meld(
                    st,
                    card_model::MeldPair {
                        primary,
                        partner,
                        result,
                    },
                    other,
                    false,
                )?,
                Work::MeldAttacking { pair, other: None } => {
                    self.resume_meld(st, &mut input, pair, permanents::MeldMode::Attacking)?
                }
                Work::MeldAttacking {
                    pair,
                    other: Some(other),
                } => self.join_meld(st, pair, other, true)?,

                Work::RepeatExileCast { k, limit } => {
                    self.resume_repeat_exile_cast(st, &mut input, k, limit)?
                }
                Work::RepeatLook {
                    count,
                    life,
                    looking,
                } => self.resume_repeat_look(st, &mut input, count, life, looking)?,
                Work::Scry {
                    players,
                    n,
                    surveil,
                    looking,
                } => {
                    self.plan_scry(
                        st,
                        players.into_iter().map(|player| (player, n)),
                        surveil,
                        looking,
                    );
                }
                Work::SurveilExtra {
                    mut counts,
                    mut pending,
                } => {
                    if let Some(inp) = input.take() {
                        let (i, extra) = pending.pop().expect("offered increase");
                        let (player, count) = &mut counts[i];
                        let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
                        if let Some(object) = self.object {
                            st.emit(Event::MayChosen {
                                player: *player,
                                object,
                                yes,
                            });
                        }
                        if yes {
                            *count = count.saturating_add(extra);
                        }
                    }
                    if let Some(&(i, additional)) = pending.last() {
                        let player = counts[i].0;
                        self.work.push(Work::SurveilExtra { counts, pending });
                        return Break(Pause::AskOne(
                            player,
                            ChoiceKind::SurveilExtra { additional },
                            vec![OptionDesc::Accept, OptionDesc::Decline],
                        ));
                    }
                    self.plan_scry(st, counts, true, Vec::new());
                }
                Work::ScryPlan {
                    piles,
                    player,
                    step,
                    surveil,
                } => self.resume_scry_plan(st, &mut input, piles, player, step, surveil)?,
                Work::SurveilKept { k, kept, then } => {
                    self.work.push(Work::Outcome(kept));
                    self.work.push(Work::Eval { k, effect: then });
                }
                Work::ScryDone { counts, surveil } => {
                    for (player, count) in counts {
                        crate::triggers::detect_scry(st, player, count, surveil);
                    }
                }
                Work::Manifest {
                    player,
                    how,
                    remaining,
                    looking,
                } => self.resume_manifest(st, &mut input, player, how, remaining, looking)?,
                Work::SearchForRemaining(targets) => {
                    // CR 400.7, 608.2c. Check the result of the exile
                    // batch without reapplying targeting restrictions.
                    let count = targets
                        .into_iter()
                        .filter(|id| st.zones.battlefield.contains(id))
                        .count();
                    if count > 0 {
                        let spec = ChooseSpec {
                            to: CardDest::Battlefield { tapped: true },
                            count: count as u32,
                            shuffle: true,
                            ..Self::land_search_spec()
                        };
                        self.begin_card_choices(vec![self.controller], spec);
                    }
                }
                Work::AfterLandOffers(offered) => {
                    // D-2133. “Each opponent who didn't” checks entries,
                    // not choices. Check before initiating any draws.
                    let draws: Vec<_> = st
                        .apnap_order()
                        .into_iter()
                        .filter(|&player| {
                            player != self.controller
                                && !offered.iter().any(|&(by, instance)| {
                                    by == player
                                        && st
                                            .zones
                                            .battlefield
                                            .iter()
                                            .any(|&id| st.object(id).card_instance == instance)
                                })
                        })
                        .map(|player| Proposed::Draw { player })
                        .collect();
                    if !draws.is_empty() {
                        let apply = self.apply(st, draws);
                        return Break(Pause::push(apply));
                    }
                }
                Work::AfterManifest {
                    player,
                    card,
                    looking,
                } => {
                    if st.still_there(card) {
                        execute(st, GameAction::CancelManifest { object: card });
                    }
                    // CR 701.62a. Keep only the looked-at cards still
                    // in that library. These moves do not mill cards.
                    let moves: Vec<_> = looking
                        .into_iter()
                        .filter(|id| {
                            st.objects
                                .get(id)
                                .is_some_and(|o| o.zone == Zone::Library && o.owner == player)
                        })
                        .map(|id| move_to(id, CardDest::Graveyard))
                        .collect();
                    if !moves.is_empty() {
                        self.queue_moves(moves);
                    }
                }
                Work::DreadRemainders(piles) => {
                    let moves: Vec<_> = piles
                        .into_iter()
                        .flat_map(|(_, cards)| cards)
                        .filter(|id| st.objects.get(id).is_some_and(|o| o.zone == Zone::Library))
                        .map(|id| move_to(id, CardDest::Graveyard))
                        .collect();
                    if !moves.is_empty() {
                        self.queue_moves(moves);
                    }
                }
                Work::ManifestedDread { player } => {
                    st.emit(Event::ManifestedDread { player });
                }
                Work::DivideThree { places, looking } => {
                    self.resume_divide_three(st, &mut input, places, looking)?
                }
                Work::DigGroups {
                    piles,
                    player,
                    category,
                    spec,
                } => self.resume_dig_groups(st, &mut input, piles, player, category, spec)?,
                Work::Dig {
                    player,
                    chooser,
                    n,
                    spec,
                    looking,
                } => self.resume_dig(
                    st,
                    &mut input,
                    looks::DigStep {
                        player,
                        chooser,
                        n,
                        spec,
                        looking,
                    },
                )?,
                Work::RevealedPowerLoss { card, last_power } => {
                    let power = if st
                        .objects
                        .get(&card)
                        .is_some_and(|o| o.zone == Zone::Library)
                    {
                        chars(st, card).power.unwrap_or(0)
                    } else {
                        last_power
                    };
                    if power > 0 {
                        let loss = Proposed::LoseLife {
                            player: self.controller,
                            amount: power as u32,
                        };
                        return Break(Pause::push(self.apply(st, vec![loss])));
                    }
                }
                Work::TakeRevealedCard(card) => {
                    if st
                        .objects
                        .get(&card)
                        .is_some_and(|o| o.zone == Zone::Library)
                    {
                        self.queue_moves(vec![move_to(card, CardDest::Hand)]);
                    }
                }
                Work::RevealCreatureFor(p) => self.reveal_creature_for(st, p),
                Work::RevealedForEntry(mut cards) => {
                    // CR 701.20a. If a card could not enter and
                    // remains in the hidden zone, its reveal ends here.
                    if !matches!(
                        self.work.last(),
                        Some(Work::Eval { effect, .. }) if matches!(effect.as_ref(), Effect::Shuffle {..})
                    ) {
                        cards.retain(|id| {
                            st.objects
                                .get(id)
                                .is_some_and(|o| matches!(o.zone, Zone::Library | Zone::Hand))
                        });
                        if !cards.is_empty() {
                            st.emit(Event::NoLongerRevealed { cards });
                        }
                    }
                }
                Work::Move { moves, checked } => {
                    self.resume_move(st, &mut input, moves, checked)?
                }
            }
        }
        Continue(())
    }
}
