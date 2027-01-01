//! CR 601.2b,f–i, 702.153b. See docs/rules-notes/d2374-granted-casualty.md.
use super::*;
use card_model::Trigger;

pub(crate) fn casualty_candidates(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    reserved: Option<ObjectId>,
) -> Vec<ObjectId> {
    let price = card_model::casualty_cost(1);
    sacrifice_candidates(
        st,
        p,
        price.sacrifice.as_ref().expect("casualty"),
        source,
        reserved,
        true,
    )
}

impl CastFrame {
    pub(super) fn casualty_stage(&self, st: &GameState, prop: &Proposal) -> CastStage {
        if self
            .stack_cast_grant(st, &Trigger::CastThisCasualty, 0)
            .is_some()
        {
            CastStage::GrantedCasualty(0)
        } else {
            prop.color_stage()
        }
    }

    pub(super) fn sacrifice_stage(prop: &Proposal) -> CastStage {
        if prop.casualties > 0 {
            CastStage::ChooseCasualty
        } else {
            CastStage::ChooseAdditionalSacrifice
        }
    }

    /// CR 118.10. This permission may ask for another sacrifice
    /// besides the spell's printed price and granted casualty.
    pub(super) fn additional_fits(
        &self,
        st: &GameState,
        prop: &Proposal,
        id: ObjectId,
        reserved: &[ObjectId],
    ) -> bool {
        !reserved.contains(&id) && self.ordinary_costs_fit(st, prop, reserved, Some(id))
    }

    fn ordinary_costs_fit(
        &self,
        st: &GameState,
        prop: &Proposal,
        reserved: &[ObjectId],
        additional: Option<ObjectId>,
    ) -> bool {
        for stage in [
            CastStage::ChooseSacrifice,
            CastStage::ChoosePermanentExile,
            CastStage::ChooseReturn,
        ] {
            if let Some((_, n, mut pool)) =
                move_choice(st, self.player, &self.source, prop, stage, self.x)
            {
                pool.retain(|id| !reserved.contains(id) && Some(*id) != additional);
                if pool.len() < n
                    || (n > 0
                        && stage == CastStage::ChooseSacrifice
                        && prop.extra.distinct_sacrifice_names
                        && super::super::mana::SacrificeNames::new(st, &pool)
                            .next_choices(&pool, n, &[])
                            .is_empty())
                {
                    return false;
                }
            }
        }
        true
    }

    /// CR 601.2h. For a proposed counter payment, test the entire
    /// remaining sacrifice cost against the resulting characteristics.
    pub(super) fn sacrifices_fit(&self, st: &GameState, prop: &Proposal) -> bool {
        if prop.casualties > 0 {
            !self.casualty_choices(st, prop).is_empty()
        } else {
            self.ordinary_costs_fit(st, prop, &[], None)
        }
    }

    /// Pick only creatures that leave a legal way to finish every
    /// remaining movement. A printed casualty N may be more restrictive.
    pub(super) fn casualty_choices(&self, st: &GameState, prop: &Proposal) -> Vec<OptionDesc> {
        let mut pool =
            casualty_candidates(st, self.player, cost_source(&self.source), prop.sacrifice);
        pool.retain(|id| !self.pay_sacrifice.contains(id));
        let additional = move_choice(
            st,
            self.player,
            &self.source,
            prop,
            CastStage::ChooseAdditionalSacrifice,
            self.x,
        );
        let need = prop.casualties - self.pay_sacrifice.len();
        let mut reserved = self.pay_sacrifice.clone();
        let mut choices = Vec::new();
        for &card in &pool {
            let others: Vec<_> = pool.iter().copied().filter(|&id| id != card).collect();
            let can_finish = super::super::mana::any_group(&others, need - 1, |rest| {
                reserved.truncate(self.pay_sacrifice.len());
                reserved.push(card);
                reserved.extend_from_slice(rest);
                match &additional {
                    Some((_, _, ids)) => ids
                        .iter()
                        .any(|&id| self.additional_fits(st, prop, id, &reserved)),
                    None => self.ordinary_costs_fit(st, prop, &reserved, None),
                }
            });
            if can_finish {
                choices.push(OptionDesc::Card { card });
            }
        }
        choices
    }
}

impl CastFrame {
    /// The granted costs were picked individually, in payment order.
    /// A printed group or another permission has separate restrictions,
    /// so offer a choice of how to interleave those payments.
    pub(super) fn casualty_payments(&self, prop: &Proposal) -> Option<Frame> {
        if prop.casualties == 0 {
            return None;
        }
        let single = prop.casualties + usize::from(prop.additional_sacrifice().is_some());
        let (individual, batch) = self.pay_sacrifice.split_at(single);
        let mut groups: Vec<_> = individual.iter().map(|&id| vec![id]).collect();
        if let Some(id) = prop.sacrifice {
            groups.push(vec![id]);
        }
        if !batch.is_empty() {
            groups.push(batch.to_vec());
        }
        // Use a stack so each successive payment is constant time.
        groups.reverse();
        Some(Frame::SacrificeCosts {
            player: self.player,
            order: groups.len() > prop.casualties,
            groups,
        })
    }
}

/// CR 601.2h, 702.153b. Never collapse separate prices into a
/// simultaneous sacrifice, even when their controllers are the same.
pub(crate) fn sacrifice_costs(
    st: &GameState,
    player: PlayerId,
    mut groups: Vec<Vec<ObjectId>>,
    order: bool,
    input: Option<Input>,
) -> Flow {
    if order {
        let Some(answer) = input else {
            let options = groups
                .iter()
                .rev()
                .map(|ids| match ids.as_slice() {
                    [card] => OptionDesc::Card { card: *card },
                    _ => OptionDesc::Pile { cards: ids.clone() },
                })
                .collect();
            return Flow::ask(
                Frame::SacrificeCosts {
                    player,
                    groups,
                    order,
                },
                player,
                ChoiceKind::OrderSacrificeCosts,
                Primitive::Order,
                options,
            );
        };
        groups.reverse();
        groups = answer
            .order()
            .iter()
            .rev()
            .map(|&i| core::mem::take(&mut groups[i]))
            .collect();
    }
    let payment = groups.pop().expect("pending sacrifice");
    let events = payment
        .into_iter()
        .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Sacrifice))
        .collect();
    let mut frames = Vec::new();
    if !groups.is_empty() {
        frames.push(Frame::SacrificeCosts {
            player,
            groups,
            order: false,
        });
    }
    frames.push(Frame::Apply(ApplyFrame::new(st, events)));
    Flow::Continue(frames)
}
