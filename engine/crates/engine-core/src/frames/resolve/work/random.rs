//! CR 705–706. Retain individual rolls and coin flips through decisions.

use super::*;

pub(super) struct FlipCoinStep {
    pub(super) k: usize,
    pub(super) player: PlayerId,
    pub(super) count: Option<u32>,
    pub(super) no_call: bool,
    pub(super) flipped: u32,
    pub(super) wins: u32,
    pub(super) doublers: u32,
    pub(super) coins: Vec<Coin>,
    pub(super) won_or_heads: Box<Effect>,
    pub(super) lost_or_tails: Box<Effect>,
}

pub(super) struct FlipStreakStep {
    pub(super) k: usize,
    pub(super) player: PlayerId,
    pub(super) rewards: Vec<Effect>,
    pub(super) wins: u32,
    pub(super) doublers: u32,
    pub(super) coins: Vec<Coin>,
}

impl ResolveFrame {
    pub(super) fn resume_attack_rolls(
        &mut self,
        st: &mut GameState,
        k: usize,
        rule: u16,
        sides: u16,
        players: Vec<PlayerId>,
        results: Vec<u32>,
    ) -> Progress {
        if let Some(&player) = players.get(results.len()) {
            let roll = Box::new(card_model::DiceRoll {
                highest_only: false,
                each_with_doubles: false,
                count: 1,
                tally: None,
                sides,
                modifier: Amount::Fixed(0),
                subtract: false,
                difference: false,
                choose: false,
                rows: Vec::new(),
                otherwise: None,
                then: None,
            });
            self.work.push(Work::AttackRolls {
                k,
                rule,
                sides,
                players,
                results,
            });
            let apply = self.apply(
                st,
                vec![Proposed::RollDice {
                    player,
                    k,
                    roll,
                    extra: 0,
                }],
            );
            return Break(Pause::push(apply));
        }
        let Some(&highest) = results.iter().max() else {
            return Continue(());
        };
        if !st.still_there(self.source) {
            return Continue(());
        }
        for (player, value) in players.into_iter().zip(results) {
            if value != highest || player == self.controller {
                continue;
            }
            execute(
                st,
                GameAction::AddLasting {
                    fixed_count: None,
                    source: self.source,
                    controller: self.controller,
                    affected_player: Some(player),
                    spell_name: None,
                    abilities: vec![card_model::AbilityId::granted(self.card, rule)],
                    about: Some(self.source),
                    objects: Vec::new(),
                    while_source: false,
                    while_counter: None,
                    until_end_of_turn: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                    until_end_of_combat: true,
                    while_controlled: false,
                },
            );
        }
        Continue(())
    }

    pub(super) fn resume_roll_dice(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        roll: Box<card_model::DiceRoll>,
        extra: u32,
        mut faces: Vec<(u32, u32)>,
    ) -> Progress {
        let player = match self.work.last() {
            Some(Work::AttackRolls {
                players, results, ..
            }) => players[results.len()],
            _ => self.controller,
        };
        let count = match roll.tally.as_deref() {
            Some(Amount::Fixed(n)) => *n,
            _ => u32::from(roll.count),
        };
        if faces.is_empty() {
            for position in 1..=count.saturating_add(extra) {
                let crate::actions::ActionResult::Random(value) = execute(
                    st,
                    GameAction::Random {
                        below: u32::from(roll.sides),
                    },
                ) else {
                    unreachable!("random draw")
                };
                faces.push((position, value + 1));
            }
        }
        // CR 706.6. Ignore one die per replacement, then the lower
        // die if the instruction itself asks for the higher of two.
        // A tied lowest face is a choice even when the outcomes agree.
        let keep = if roll.highest_only && roll.tally.is_none() {
            1
        } else {
            count
        };
        while faces.len() > keep as usize {
            let lowest = faces.iter().map(|&(_, n)| n).min().unwrap();
            let position = if let Some(inp) = input.take() {
                let Some(OptionDesc::IgnoreDie { position, .. }) = inp.picked_one() else {
                    unreachable!("validated die choice")
                };
                *position
            } else {
                let choices: Vec<_> = faces
                    .iter()
                    .filter(|&&(_, n)| n == lowest)
                    .map(|&(position, face)| OptionDesc::IgnoreDie { position, face })
                    .collect();
                if choices.len() > 1 {
                    self.work.push(Work::RollDice {
                        k,
                        roll,
                        extra,
                        faces,
                    });
                    return Break(Pause::AskOne(player, ChoiceKind::IgnoreLowest, choices));
                }
                faces.iter().find(|&&(_, n)| n == lowest).unwrap().0
            };
            faces.retain(|&(i, _)| i != position);
            st.emit(Event::DieIgnored {
                player,
                position,
                face: lowest,
            });
        }
        // CR 706.6. The table retains one highest die after any
        // replacement choices. Equal highest faces are interchangeable.
        if roll.highest_only
            && roll.tally.is_some()
            && let Some(&(keep, _)) = faces.iter().max_by_key(|(_, face)| *face)
        {
            faces.retain(|&(position, face)| {
                if position == keep {
                    return true;
                }
                st.emit(Event::DieIgnored {
                    player,
                    position,
                    face,
                });
                false
            });
        }
        let natural = faces.into_iter().map(|(_, n)| n).collect();
        self.finish_roll(st, k, player, *roll, natural);
        Continue(())
    }

    /// CR 608.2d. Nominating an indestructible permanent is legal.
    /// Exclude it only from the random destruction. Replacements
    /// apply after selection and do not cause another draw.
    pub(super) fn resume_nominate_for_destruction(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        mut chosen: Vec<ObjectId>,
    ) -> Progress {
        if groups.is_empty() || !st.in_game(self.controller) {
            return Continue(());
        }
        if let Some(answer) = input.take() {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!()
            };
            chosen.push(*card);
        }
        if let Some((opponent, cards)) = groups.get(chosen.len()) {
            let kind = ChoiceKind::NominateForDestruction {
                opponent: *opponent,
            };
            let options = cards
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work
                .push(Work::NominateForDestruction { groups, chosen });
            return Break(Pause::AskOne(self.controller, kind, options));
        }
        let eligible = chosen
            .iter()
            .copied()
            .filter(|&id| !crate::layers::chars(st, id).has(Keyword::Indestructible))
            .collect();
        let selected = crate::actions::pick_at_random(st, eligible, 1).pop();
        st.emit(Event::RandomPermanentChosen {
            player: self.controller,
            nominees: chosen,
            selected,
        });
        let Some(object) = selected else {
            return Continue(());
        };
        let movement = Proposed::moving(object, Zone::Graveyard, MoveCause::Destroy);
        Break(Pause::push(self.apply(st, vec![movement])))
    }

    /// CR 705.2. All alternatives are visible before retaining faces.
    /// No player wins an uncalled flip. Only after recording every
    /// result do we propose one simultaneous destruction batch.
    pub(super) fn resume_flip_for_destruction(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        mut faces: Vec<(ObjectId, Option<bool>)>,
        doublers: u32,
    ) -> Progress {
        let tails = if let Some(answer) = input.take() {
            answer
                .picked()
                .into_iter()
                .map(|o| {
                    let OptionDesc::Card { card } = o else {
                        unreachable!()
                    };
                    *card
                })
                .collect::<alloc::collections::BTreeSet<_>>()
        } else {
            let mut options = Vec::new();
            for (card, face) in &mut faces {
                *face = Coin::flip(st, doublers);
                if face.is_none() {
                    options.push(OptionDesc::Card { card: *card });
                }
            }
            if !options.is_empty() {
                self.work.push(Work::FlipForDestruction {
                    player,
                    faces,
                    doublers,
                });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::ChooseTails,
                    Primitive::PickN {
                        min: 0,
                        max: options.len(),
                    },
                    options,
                ));
            }
            Default::default()
        };
        let mut moves = Vec::new();
        for (object, face) in faces {
            let heads = face.unwrap_or_else(|| !tails.contains(&object));
            let coin = Coin {
                heads: Some(heads),
                called_heads: None,
            };
            if !coin.record(st, player) {
                moves.push(Proposed::moving(
                    object,
                    Zone::Graveyard,
                    MoveCause::Destroy,
                ));
            }
        }
        if moves.is_empty() {
            Continue(())
        } else {
            Break(Pause::push(self.apply(st, moves)))
        }
    }

    /// CR 608.2d. The controller announces the count before making
    /// any calls. Use the ordinary flip batch for all later decisions.
    pub(super) fn resume_coin_count(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        range: core::ops::RangeInclusive<u8>,
        won: Box<Effect>,
        lost: Box<Effect>,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let Some(answer) = input.take() else {
            let (min, max) = range.into_inner();
            self.work.push(Work::ChooseCoinCount {
                k,
                min,
                max,
                won,
                lost,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCoinCount,
                Primitive::PickNumber {
                    min: u32::from(min),
                    max: u32::from(max),
                },
                Vec::new(),
            ));
        };
        let crate::decision::Response::Number(n) = answer.response else {
            unreachable!()
        };
        st.emit(Event::NumbersRevealed {
            object: self.source,
            choices: vec![(player, n)],
        });
        self.queue_effect(
            k,
            Effect::FlipCoin {
                who: card_model::PlayerRef::You,
                count: Some(n),
                no_call: false,
                won_or_heads: won,
                lost_or_tails: lost,
            },
        );
        Continue(())
    }

    /// CR 608.2c, 705.2. The next flip is contingent on winning
    /// this one. Do not pre-sample any later results or cap the
    /// streak at the number of available rewards.
    pub(super) fn resume_flip_until_stop(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        FlipStreakStep {
            k,
            player,
            mut rewards,
            mut wins,
            doublers,
            mut coins,
        }: FlipStreakStep,
    ) -> Progress {
        if !st.in_game(player) {
            return Continue(());
        }
        if input
            .as_ref()
            .is_some_and(|i| matches!(i.decision.kind, ChoiceKind::ContinueFlipping { .. }))
        {
            let decision = input.take().expect("continue or stop");
            if matches!(decision.picked_one(), Some(OptionDesc::Decline)) {
                rewards.truncate(wins as usize);
                self.queue_effect(k, Effect::Seq(rewards));
                return Continue(());
            }
        }
        let (kind, options) =
            if let Some(kind) = Coin::choose(st, &mut coins, doublers, 1, false, input.take()) {
                (kind, vec![OptionDesc::Heads, OptionDesc::Tails])
            } else {
                if !coins.pop().expect("one retained coin").record(st, player) {
                    return Continue(());
                }
                wins = wins.saturating_add(1);
                (
                    ChoiceKind::ContinueFlipping {
                        wins,
                        rewards: rewards.len() as u32,
                    },
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                )
            };
        self.work.push(Work::FlipUntilStop {
            k,
            player,
            rewards,
            wins,
            doublers,
            coins,
        });
        Break(Pause::AskOne(player, kind, options))
    }

    /// CR 705.2. Every accepted round is a fresh flip from the
    /// controller, including replacements and their retained result.
    pub(super) fn resume_staked_flip(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        stake: u32,
        doublers: u32,
        mut coins: Vec<Coin>,
    ) -> Progress {
        let player = self.controller;
        let Some(other) = self.player(st, k, PlayerRef::Target(0)) else {
            return Continue(());
        };
        if !st.in_game(player) {
            return Continue(());
        }
        if let Some(kind) = Coin::choose(st, &mut coins, doublers, 1, false, input.take()) {
            self.work.push(Work::StakedFlip {
                k,
                stake,
                doublers,
                coins,
            });
            return Break(Pause::AskOne(
                player,
                kind,
                vec![OptionDesc::Heads, OptionDesc::Tails],
            ));
        }
        let won = coins.pop().expect("one retained coin").record(st, player);
        // The printed order is always the controller's change first,
        // even if one of the two changes is prevented. Work is LIFO.
        self.work.push(Work::OfferDoubleStakes {
            k,
            winner: if won { player } else { other },
            next: stake.saturating_mul(2),
        });
        for (who, gain) in [(PlayerRef::Target(0), !won), (PlayerRef::You, won)] {
            let amount = Amount::Fixed(stake);
            self.queue_effect(
                k,
                if gain {
                    Effect::GainLife { who, amount }
                } else {
                    Effect::LoseLife { who, amount }
                },
            );
        }
        Continue(())
    }

    pub(super) fn resume_double_stakes(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        winner: PlayerId,
        next: u32,
    ) -> Progress {
        if !st.in_game(winner) {
            return Continue(());
        }
        let Some(answer) = input.take() else {
            self.work.push(Work::OfferDoubleStakes { k, winner, next });
            return Break(Pause::AskOne(
                winner,
                ChoiceKind::DoubleStakes { next },
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        };
        if matches!(answer.picked_one(), Some(OptionDesc::Accept)) {
            let event = Proposed::StakedFlip {
                k,
                player: self.controller,
                stake: next,
                doublers: 0,
            };
            return Break(Pause::push(self.apply(st, vec![event])));
        }
        Continue(())
    }

    pub(super) fn resume_flip_coin(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        FlipCoinStep {
            k,
            player,
            count,
            no_call,
            mut flipped,
            mut wins,
            doublers,
            mut coins,
            won_or_heads,
            lost_or_tails,
        }: FlipCoinStep,
    ) -> Progress {
        if !st.in_game(player) {
            return Continue(());
        }
        // Ordinary flips retain their individual call/draw
        // order. Only replacements need grouped choices.
        let batch = if doublers == 0 { 1 } else { count.unwrap_or(1) };
        if let Some(kind) = Coin::choose(st, &mut coins, doublers, batch, no_call, input.take()) {
            self.work.push(Work::FlipCoin {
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
            });
            return Break(Pause::AskOne(
                player,
                kind,
                vec![OptionDesc::Heads, OptionDesc::Tails],
            ));
        }
        let mut yes = false;
        for coin in coins.drain(..) {
            yes = coin.record(st, player);
            flipped += 1;
            wins += u32::from(yes);
        }
        if count.map_or(yes, |n| flipped < n) {
            self.work.push(Work::FlipCoin {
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
            });
        } else {
            // Reverse stack order. Evaluate each nonempty
            // group's branch once, including any subchain.
            for (n, effect) in [(flipped - wins, lost_or_tails), (wins, won_or_heads)] {
                if n > 0 {
                    self.work.push(Work::Outcome(n));
                    self.work.push(Work::Eval { k, effect });
                }
            }
        }
        Continue(())
    }
}
