//! CR 601.2g–h, 702.153. Check power after counters spent on mana
//! and the spell's own creature counter, before any sacrifice.
use super::{
    CostChoice, CounterKind, GameState, ManaWay, ObjectId, PayGoal, Payee, PlanInput, PlayerId,
    plan, sacrifice_candidates,
};
use crate::frames::cast::{after_counter, casualty_candidates};
use alloc::{boxed::Box, rc::Rc, vec, vec::Vec};

/// Short-lived planner input. Only a spell combining one counter
/// with a sacrifice needs a private snapshot.
#[derive(Clone, Debug)]
pub(super) struct CounterSacrifices {
    state: Rc<GameState>,
    player: PlayerId,
    source: ObjectId,
    reserved: Option<ObjectId>,
    printed: Option<CostChoice>,
    granted: Vec<ObjectId>,
    choices: Option<Vec<(ObjectId, CounterKind, u32)>>,
}

impl CounterSacrifices {
    pub(super) fn from_goal(
        st: &GameState,
        p: PlayerId,
        goal: &PayGoal,
        choices: Vec<(ObjectId, CounterKind, u32)>,
    ) -> Option<Box<Self>> {
        if !matches!(goal.payee, Some(Payee::Spell(_) | Payee::SpellFace(..))) {
            return None;
        }
        let printed = goal.sac.as_ref().filter(|_| !goal.non_sacrifice_choice);
        if printed.is_none() && goal.casualties == 0 {
            return None;
        }
        Some(Box::new(Self {
            state: Rc::new(st.clone()),
            player: p,
            source: goal.sac_source,
            reserved: goal.sacrifice,
            printed: printed.cloned(),
            granted: Vec::new(),
            choices: Some(choices),
        }))
    }

    fn printed_candidates(&self, st: &GameState) -> Option<Vec<ObjectId>> {
        self.printed
            .as_ref()
            .map(|ch| sacrifice_candidates(st, self.player, ch, self.source, self.reserved, true))
    }

    fn granted_candidates(&self, st: &GameState) -> Vec<ObjectId> {
        casualty_candidates(st, self.player, self.source, self.reserved)
    }

    /// Commit a kind and holder. This keeps the same counter
    /// reserved while the ordinary solver matches the remaining costs.
    pub(super) fn payable(&self, inp: &PlanInput) -> Option<bool> {
        let choices = self.choices.as_ref()?;
        let mut trial = inp.clone();
        Some(choices.iter().any(|&(holder, kind, _)| {
            let pay = trial.counters.as_mut().expect("counter");
            pay.sacrifices.as_mut().expect("sacrifices").choices = None;
            pay.kind = Some(kind);
            pay.on = vec![(
                holder,
                u64::from(self.state.object(holder).counters_of(kind)),
            )];
            let projected = after_counter(&self.state, holder, kind);
            if let (Some(ids), Some((_, candidates))) =
                (self.printed_candidates(&projected), &mut trial.sac)
            {
                if trial.sacrifice_names.is_some() {
                    trial.sacrifice_names = Some(super::SacrificeNames::new(&projected, &ids));
                }
                *candidates = ids;
            }
            if let Some((_, candidates)) = &mut trial.casualties {
                *candidates = self.granted_candidates(&projected);
            }
            plan(&trial)
        }))
    }

    pub(super) fn reserve_granted(&mut self, chosen: &[ObjectId]) {
        self.granted.extend_from_slice(chosen);
    }

    /// Mana activations may lower power again. Retest the already
    /// selected granted payments and restrict the remaining printed
    /// sacrifice candidates to those that still qualify.
    pub(super) fn after_mana(
        &self,
        holder: ObjectId,
        kind: CounterKind,
        ways: &[&ManaWay],
        uses: &[u32],
    ) -> Result<Option<Vec<ObjectId>>, ()> {
        let mut preview = None;
        for (way, &count) in ways.iter().zip(uses) {
            if let Some(mut cost) = way.counters
                && let Some(source) = cost.object
                && count > 0
            {
                let st = preview.get_or_insert_with(|| after_counter(&self.state, holder, kind));
                let available = st.object(source).counters_of(cost.kind);
                cost.n = cost.spent(count).min(available);
                cost.pay(st, self.player);
            }
        }
        let Some(st) = preview else { return Ok(None) };
        if !self.granted.is_empty() {
            let candidates = self.granted_candidates(&st);
            if !self.granted.iter().all(|id| candidates.contains(id)) {
                return Err(());
            }
        }
        Ok(self.printed_candidates(&st))
    }
}
