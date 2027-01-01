//! CR 303.4, 608.2b. Return permanents with attachments, attach
//! equipment and handle Auras entering outside a spell resolution.

use super::*;

impl ResolveFrame {
    pub(super) fn eval_reanimate_aura(
        &mut self,
        st: &mut GameState,
        k: usize,
        targeted: bool,
        tapped: bool,
        enchant: u16,
        leave: u16,
    ) -> Vec<Proposed> {
        let Some(source) = self.obj(st, k, ObjRef::This) else {
            return Vec::new();
        };
        let (card, change) = if targeted {
            (
                self.obj(st, k, ObjRef::Target(0)),
                ContinuousEffect::AddTypes {
                    card_types: Vec::new(),
                    subtypes: vec!["Aura".into()],
                    land_types: Vec::new(),
                },
            )
        } else {
            (
                st.object(source).attached_to,
                ContinuousEffect::LoseGraveyardEnchant,
            )
        };
        self.add_continuous(
            st,
            k,
            vec![source],
            vec![change, ContinuousEffect::GrantAbilities(vec![enchant])],
            false,
            None,
        );
        let Some(card) = card.filter(|id| {
            st.objects
                .get(id)
                .is_some_and(|o| o.zone == Zone::Graveyard)
        }) else {
            return Vec::new();
        };
        // CR 400.7j. Note only a successful entry. The
        // single-use trigger carries that link even if
        // protection prevents the attachment (CR 702.16c).
        self.queue_effect(k, Effect::AttachThis { to: ObjRef::Noted });
        self.queue_effect(
            k,
            Effect::DelayedTrigger {
                ability: leave,
                window: card_model::DelayWindow::Next,
                player: None,
                amount: None,
                objects: Some(ObjRef::Noted),
                one: true,
                every_time: false,
            },
        );
        // Track just this card through settle(). No fresh
        // tokens made by replacement effects belong to it.
        self.noted = vec![NotedCard {
            object: card,
            at: Zone::Graveyard,
            findable: false,
            before: None,
            was_source: false,
        }];
        let mut mv = Proposed::moving(card, Zone::Battlefield, MoveCause::Rule);
        if let Proposed::Move {
            controller,
            tapped: enters_tapped,
            ..
        } = &mut mv
        {
            *controller = Some(self.controller);
            *enters_tapped = tapped;
        }
        self.queue_moves(vec![mv]);
        Vec::new()
    }

    pub(super) fn eval_return_with_attachments(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        // CR 608.2b. Capture the complete legal group before
        // the first instruction can change target restrictions.
        let card = |i| match self.target_at(st, k, i)? {
            Target::Object(id) => Some(id),
            _ => None,
        };
        let first = card(0);
        let cards = (1..self.targets[k].len())
            .filter_map(card)
            .collect::<Vec<_>>();
        if !cards.is_empty() {
            self.work.push(Work::ReturnAttachments {
                host: first.map(|id| st.object(id).card_instance),
                cards,
            });
        }
        if let Some(id) = first {
            self.return_targets(vec![id], None, &[], None, false);
        }
        Vec::new()
    }

    pub(super) fn eval_return_departed_aura(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        let (Some(aura), Some(host)) = (
            self.obj(st, k, ObjRef::DepartedAura { owned: false }),
            self.obj(st, k, ObjRef::Noted),
        ) else {
            return Vec::new();
        };
        self.return_aura_on_host(st, aura, host)
            .into_iter()
            .collect()
    }

    pub(super) fn graveyard_attachment(&self, st: &GameState, k: usize) -> Option<ObjectId> {
        self.obj(st, k, ObjRef::ThisCard).filter(|&id| {
            let o = st.object(id);
            o.zone == Zone::Graveyard && o.owner == self.controller
        })
    }

    /// CR 303.4i, 400.7. The entrant or chosen target must
    /// still be a legal host for the original graveyard object.
    pub(super) fn return_graveyard_aura(
        &self,
        st: &GameState,
        k: usize,
        host: ObjRef,
    ) -> Option<Proposed> {
        let aura = self.graveyard_attachment(st, k)?;
        let host = self.obj(st, k, host)?;
        self.return_aura_on_host(st, aura, host)
    }

    fn return_aura_on_host(
        &self,
        st: &GameState,
        aura: ObjectId,
        host: ObjectId,
    ) -> Option<Proposed> {
        if !st.in_game(self.controller) || st.object(host).zone != Zone::Battlefield {
            return None;
        }
        let mut mv = Proposed::moving(aura, Zone::Battlefield, MoveCause::Rule);
        if let Proposed::Move { controller, .. } = &mut mv {
            *controller = Some(self.controller);
        }
        // CR 303.4i. This instruction specifies the host, so
        // check enchant and protection without choosing a target.
        let target = Target::Object(host);
        if !crate::replacement::aura_hosts(st, &mv)
            .is_some_and(|(_, hosts)| hosts.contains(&target))
        {
            return None;
        }
        if let Proposed::Move { attach_to, .. } = &mut mv {
            *attach_to = Some(target);
        }
        Some(mv)
    }

    /// CR 701.3c, 613.7m. All eligibility checks use the same board.
    /// Commit in the chosen relative timestamp order.
    pub(super) fn move_player_auras(st: &mut GameState, player: PlayerId, auras: &[ObjectId]) {
        for &aura in auras {
            execute(st, GameAction::AttachToPlayer { aura, player });
            execute(st, GameAction::NewTimestamp { object: aura });
        }
    }

    pub(super) fn eval_attach_to_another_opponent(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        // CR 303.4j, 701.3b–c. Choose before checking the
        // attachment. An illegal result gives no second roll.
        let Some(aura) = self.obj(st, k, ObjRef::This) else {
            return Vec::new();
        };
        let host = st.object(aura).attached_player;
        let mut pool = self.players_apnap(st, k, PlayerRef::EachOpponent);
        pool.retain(|&player| Some(player) != host);
        if !pool.is_empty() {
            let crate::actions::ActionResult::Random(i) = execute(
                st,
                GameAction::Random {
                    below: pool.len() as u32,
                },
            ) else {
                unreachable!("random opponent")
            };
            let player = pool[i as usize];
            let c = crate::layers::chars(st, aura);
            if crate::attach::can_move_to_player(st, aura, &c, player) {
                Self::move_player_auras(st, player, &[aura]);
            }
        }
        Vec::new()
    }

    pub(super) fn eval_attach_one_equipment(
        &mut self,
        st: &mut GameState,
        k: usize,
        to: ObjRef,
        from_source: bool,
        optional: bool,
    ) -> Vec<Proposed> {
        let hosts: Vec<_> = self
            .objs(st, k, to)
            .into_iter()
            .filter(|id| {
                st.objects
                    .get(id)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            })
            .collect();
        if !hosts.is_empty() {
            self.work.push(Work::ChooseEquipment {
                hosts,
                from_source,
                optional,
            });
        }
        Vec::new()
    }
}
