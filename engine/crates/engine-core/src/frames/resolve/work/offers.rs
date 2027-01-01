//! CR 608.2d. Offer optional instructions and record which ones to carry out.

use super::*;

impl ResolveFrame {
    /// CR 608.2d, 701.20a. Stop at the first opponent who
    /// accepts. All opponents see the same card until it moves.
    pub(super) fn resume_top_for_damage(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        card: ObjectId,
        mut players: Vec<PlayerId>,
    ) -> Progress {
        if let Some(answer) = input.take() {
            let player = players.remove(0);
            let yes = matches!(answer.picked_one(), Some(OptionDesc::Accept));
            st.emit(Event::MayChosen {
                player,
                object: self.object.expect("started"),
                yes,
            });
            if yes {
                // CR 118.11–12. A replacement can modify the move
                // without undoing the choice to put the card away.
                self.work.push(Work::DamageFromRevealedCard {
                    player,
                    card: st.object(card).card_instance,
                    before: chars(st, card).mana_value(),
                });
                self.work.push(Work::RevealedForEntry(vec![card]));
                self.queue_moves(vec![move_to(card, CardDest::Graveyard)]);
                return Continue(());
            }
        }
        if let Some(&player) = players.first() {
            self.work.push(Work::OfferTopForDamage { card, players });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::MayAbility,
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        self.work.push(Work::RevealedForEntry(vec![card]));
        self.queue_moves(vec![move_to(card, CardDest::Hand)]);
        Continue(())
    }

    pub(super) fn damage_from_revealed_card(
        &mut self,
        st: &mut GameState,
        player: PlayerId,
        card: CardInstanceId,
        before: u32,
    ) -> Progress {
        let amount = st
            .objects
            .values()
            .find(|o| {
                o.card_instance == card
                    && o.face_down.is_none()
                    && matches!(
                        o.zone,
                        Zone::Graveyard | Zone::Exile | Zone::Command | Zone::Battlefield
                    )
            })
            .map_or(before, |o| chars(st, o.id).mana_value());
        if amount > 0 && st.in_game(player) {
            let hit = self.damage(st, DamageTarget::Player(player), amount);
            let frame = self.apply(st, vec![hit]);
            return Break(Pause::push(frame));
        }
        Continue(())
    }

    pub(super) fn resume_player_may(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        player: PlayerId,
        effect: Box<Effect>,
    ) -> Progress {
        match input.take() {
            None if st.in_game(player) && self.optional_instruction_allowed(st, k, &effect) => {
                let kind = if matches!(
                    effect.as_ref(),
                    Effect::CopySpell {
                        what: ObjRef::This,
                        ..
                    }
                ) {
                    ChoiceKind::MayCopySpell {
                        is_copy: st.objects.get(&self.source).is_some_and(|o| o.spell_copy),
                    }
                } else {
                    ChoiceKind::MayAbility
                };
                self.work.push(Work::PlayerMay { k, player, effect });
                return Break(Pause::AskOne(
                    player,
                    kind,
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                ));
            }
            // CR 800.4a: a player who has left the game decides nothing.
            None => {}
            Some(inp) => {
                let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
                st.emit(Event::MayChosen {
                    player,
                    object: self.object.expect("started"),
                    yes,
                });
                if yes {
                    if matches!(
                        effect.as_ref(),
                        Effect::CopySpell {
                            copier: Some(PlayerRef::TargetOrController(_)),
                            what: ObjRef::This,
                            ..
                        }
                    ) {
                        self.queue_copy(st, k, *effect, Some(player));
                    } else {
                        self.work.push(Work::Eval { k, effect });
                    }
                }
            }
        }
        Continue(())
    }

    pub(super) fn resume_may(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        effect: Box<Effect>,
    ) -> Progress {
        match input.take() {
            None if st.in_game(self.controller)
                && self.optional_instruction_allowed(st, k, &effect) =>
            {
                let controller = self.controller;
                let kind = match *effect {
                    Effect::TapOrUntap { what } => {
                        let Some(object) = self.obj(st, k, what) else {
                            return Continue(());
                        };
                        ChoiceKind::TapOrUntap {
                            object,
                            untap: st.object(object).tapped,
                        }
                    }
                    Effect::IfDone { ref first, .. }
                        if matches!(
                            first.as_ref(),
                            Effect::CopySpell {
                                what: ObjRef::This,
                                ..
                            }
                        ) =>
                    {
                        ChoiceKind::MayCopySpell {
                            is_copy: st.objects.get(&self.source).is_some_and(|o| o.spell_copy),
                        }
                    }
                    _ => ChoiceKind::MayAbility,
                };
                self.work.push(Work::May { k, effect });
                return Break(Pause::AskOne(
                    controller,
                    kind,
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                ));
            }
            None => {}
            Some(inp) => {
                let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
                st.emit(Event::MayChosen {
                    player: inp.decision.player,
                    object: self.object.expect("started"),
                    yes,
                });
                if yes {
                    // Commit before performing the instruction. It may
                    // itself cause another matching event.
                    if let Some(ability) = self.ability
                        && st.catalog.ability(ability).action_once_each_turn()
                    {
                        execute(
                            st,
                            GameAction::NoteActionTaken {
                                source: self.source,
                                ability,
                                player: self.controller,
                            },
                        );
                    }
                    self.work.push(Work::Eval { k, effect });
                }
            }
        }
        Continue(())
    }

    pub(super) fn resume_offer(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut remaining: Vec<PlayerId>,
        mut accepted: Vec<PlayerId>,
        tokens: Option<TokenReward>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let player = inp.decision.player;
            let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            st.emit(Event::MayChosen {
                player,
                object: self.object.expect("resolving offer"),
                yes,
            });
            if yes {
                accepted.push(player);
            }
        }
        remaining.retain(|p| st.in_game(*p));
        if !remaining.is_empty() {
            let player = remaining.remove(0);
            self.work.push(Work::Offer {
                remaining,
                accepted,
                tokens,
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::MayAbility,
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        if accepted.is_empty() {
            return Continue(());
        }
        if let Some(TokenReward { token, count, draw }) = tokens {
            let n = accepted.len() as u32;
            // Last in, first out. The reward occurs after all
            // accepting opponents have received their tokens.
            self.work.push(Work::OfferCreation {
                players: vec![self.controller],
                token,
                count: count.saturating_mul(n),
            });
            if draw {
                self.queue_effect(
                    0,
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(n),
                    },
                );
            }
            let players: Vec<_> = st
                .apnap_order()
                .into_iter()
                .filter(|p| accepted.contains(p))
                .collect();
            self.work.push(Work::OfferCreation {
                players: players.clone(),
                token,
                count,
            });
            if draw {
                let events = players
                    .into_iter()
                    .map(|player| Proposed::Draw { player })
                    .collect();
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
        } else {
            self.work.push(Work::RepeatSearch);
            self.land_search(accepted);
        }
        Continue(())
    }
}
