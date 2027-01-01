//! CR 101.4, 608.2c–d. All players are designated in one choice.
//! Each group makes its own choices in APNAP order.

use super::*;
use card_model::FriendOrFoe;

impl ResolveFrame {
    fn begin_friend_redraw(
        &mut self,
        st: &mut GameState,
        friends: Vec<PlayerId>,
        foes: Vec<PlayerId>,
    ) -> Progress {
        if !foes.is_empty() {
            self.work.push(Work::DamageFoesByHand(foes));
        }
        if friends.is_empty() {
            return Continue(());
        }
        let moves = Self::discard_participating_hands(st, &friends);
        let counts = friends.into_iter().map(|p| (p, 0)).collect();
        self.work.push(Work::DrawForFriendDiscards(counts));
        if moves.is_empty() {
            Continue(())
        } else {
            Break(Pause::push(self.apply(st, moves)))
        }
    }

    pub(super) fn draw_for_friend_discards(
        &mut self,
        st: &mut GameState,
        counts: Vec<(PlayerId, u32)>,
    ) -> Progress {
        let draws: Vec<_> = counts
            .into_iter()
            .filter(|(p, _)| st.in_game(*p))
            .filter_map(|(p, n)| Proposed::draws(p, n.saturating_add(1)))
            .collect();
        if draws.is_empty() {
            Continue(())
        } else {
            Break(Pause::push(self.apply(st, draws)))
        }
    }

    pub(super) fn damage_foes_by_hand(
        &mut self,
        st: &mut GameState,
        foes: Vec<PlayerId>,
    ) -> Progress {
        let hits: Vec<_> = foes
            .into_iter()
            .filter(|&p| st.in_game(p))
            .filter_map(|p| {
                let n = st.zones.hands[p.index()].len() as u32;
                (n > 0).then(|| self.damage(st, DamageTarget::Player(p), n))
            })
            .collect();
        if hits.is_empty() {
            Continue(())
        } else {
            Break(Pause::push(self.apply(st, hits)))
        }
    }

    pub(super) fn resume_choose_friends(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        rule: FriendOrFoe,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let order = st.apnap_order();
        let Some(answer) = input.take() else {
            let max = order.len();
            let options = order
                .into_iter()
                .map(|player| OptionDesc::Player { player })
                .collect();
            self.work.push(Work::ChooseFriends(rule));
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseFriends,
                Primitive::PickN { min: 0, max },
                options,
            ));
        };
        // Ignore selection order. Earlier public choices are visible
        // to later players, while library finds stay private.
        let selected = answer.picked();
        let (friends, foes): (Vec<_>, Vec<_>) = order.into_iter().partition(|&p| {
            selected
                .iter()
                .any(|o| matches!(o,OptionDesc::Player{player} if *player==p))
        });
        st.emit(Event::FriendsAndFoes {
            player,
            friends: friends.clone(),
            foes: foes.clone(),
        });

        // The LIFO queue defers all foe decisions until the friends
        // have finished their moves, replacements and any shuffles.
        match rule {
            FriendOrFoe::RedrawOrDamage => return self.begin_friend_redraw(st, friends, foes),
            FriendOrFoe::GrowOrTap => {
                self.begin_player_choices(PlayerChoice::KeepUntapped, 1, foes);
                return self.grow_friendly_creatures(st, &friends);
            }
            FriendOrFoe::CopyOrReturn => {
                self.begin_player_choices(PlayerChoice::ReturnCreature, 1, foes);
                self.begin_player_choices(PlayerChoice::CopyCreature, 1, friends);
            }
            FriendOrFoe::SearchOrSacrifice => {
                self.queue_foe_sacrifices(foes, vec![CardType::Artifact, CardType::Enchantment]);
                self.queue_friend_choices(
                    friends,
                    CardZone::Library,
                    CardType::Land,
                    CardDest::Battlefield { tapped: true },
                );
            }
            FriendOrFoe::RecoverOrSacrifice => {
                self.queue_foe_sacrifices(foes, vec![CardType::Creature]);
                self.queue_friend_choices(
                    friends,
                    CardZone::Graveyard,
                    CardType::Creature,
                    CardDest::Hand,
                );
            }
        }
        Continue(())
    }

    fn grow_friendly_creatures(&mut self, st: &GameState, friends: &[PlayerId]) -> Progress {
        let counters: Vec<_> = st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter_map(|object| {
                let c = crate::layers::chars(st, object);
                (c.is(CardType::Creature) && friends.contains(&c.controller)).then_some(
                    Proposed::PutCounters {
                        from_effect: true,
                        by: Some(c.controller),
                        object,
                        kind: card_model::CounterKind::PlusOne,
                        count: 1,
                    },
                )
            })
            .collect();
        if counters.is_empty() {
            Continue(())
        } else {
            Break(Pause::push(self.apply(st, counters)))
        }
    }

    fn queue_foe_sacrifices(&mut self, foes: Vec<PlayerId>, sacrifice: Vec<CardType>) {
        if !foes.is_empty() {
            let cards = vec![Selector {
                types: sacrifice,
                ..Default::default()
            }];
            self.begin_player_choices(
                PlayerChoice::SacrificeFrom {
                    cards,
                    up_to: false,
                    greatest_mana_value: false,
                },
                1,
                foes,
            );
        }
    }

    fn queue_friend_choices(
        &mut self,
        friends: Vec<PlayerId>,
        from: CardZone,
        what: CardType,
        to: CardDest,
    ) {
        if !friends.is_empty() {
            self.begin_card_choices(
                friends,
                ChooseSpec {
                    from,
                    cards: vec![Selector {
                        types: vec![what],
                        ..Default::default()
                    }],
                    count: 1,
                    counts: Vec::new(),
                    must: from == CardZone::Graveyard,
                    to,
                    reveal: false,
                    shuffle: from == CardZone::Library,
                    optional: false,
                    share_land_type: false,
                    selection: None,
                    by: Chooser::Owner,
                    shown: card_model::HandShown::No,
                    discard: false,
                    search_also: Vec::new(),
                    from_all: false,
                    gain_control: false,
                    exile_face_down: false,
                },
            );
        }
    }
}
