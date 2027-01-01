//! Agents. Every agent implements `engine_core::Agent` and sees only a `PlayerView`
//! (CLAUDE.md invariant 6). Randomness comes from the agent's own seeded `GameRng`, never
//! from the game's RNG and never from `thread_rng` (invariants 1, 7).

extern crate alloc;

mod heuristic;
pub use heuristic::HeuristicAgent;

use engine_core::decision::{PendingDecision, Primitive, Response};
use engine_core::rng::GameRng;
use engine_core::{Agent, PlayerView};

/// A free replicate payment admits any representable number of
/// copies. Keep both testing agents' stacks finite in practice.
const FREE_REPLICATES: u32 = 3;

fn sampled_max(kind: &engine_core::ChoiceKind, min: u32, max: u32) -> u32 {
    if max == u32::MAX
        && matches!(
            kind,
            engine_core::ChoiceKind::PayOptionalCost(card_model::OptionalCostKind::Replicate(_))
        )
    {
        return FREE_REPLICATES.max(min);
    }
    max
}

/// Samples shape-valid responses uniformly, passing on deep stacks,
/// limiting free replicate payments and avoiding excessive repetitions
/// of the same activated ability (D-242).
#[derive(Clone, Debug)]
pub struct RandomAgent {
    rng: GameRng,
    turn: u32,
    activations: alloc::collections::BTreeMap<(engine_core::ObjectId, card_model::AbilityId), u8>,
}

/// The stack depth from which [`RandomAgent`] only passes.
pub const DEEP_STACK: usize = 8;

/// Maximum uses of a single nonmana ability on one object in one
/// turn by this agent. Has no effect on the engine's legal actions.
pub const REPEAT_ACTIVATIONS: u8 = 8;

impl RandomAgent {
    pub fn new(seed: u64) -> Self {
        RandomAgent {
            rng: GameRng::from_seed_u64(seed),
            turn: 0,
            activations: Default::default(),
        }
    }

    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.rng.below(hi - lo + 1)
    }
}

impl Agent for RandomAgent {
    fn decide(&mut self, view: &PlayerView, d: &PendingDecision) -> Response {
        let n = d.options.len();
        // An ability that costs nothing can be activated without end. A player choosing at
        // random between "pass" and "again" makes the stack a random walk that may never
        // come back down, so with a deep stack this agent lets it resolve.
        if d.kind == engine_core::ChoiceKind::Priority
            && view.stack.len() >= DEEP_STACK
            && let Some(pass) = d
                .options
                .iter()
                .position(|o| matches!(o, engine_core::OptionDesc::Pass))
        {
            return Response::Pick(vec![pass]);
        }
        match &d.prim {
            Primitive::PickN { min, max } => {
                let max = (*max).min(n);
                let k = self.range(*min as u64, max as u64) as usize;
                let mut idx: Vec<usize> = (0..n).collect();
                self.rng.shuffle(&mut idx);
                idx.truncate(k);
                idx.sort_unstable();
                // Two or more free activations make the random walk
                // drift upwards. Even at the stack cap the agent can
                // otherwise refill it thousands of times in one step.
                if d.kind == engine_core::ChoiceKind::Priority
                    && let [i] = idx.as_slice()
                    && let engine_core::OptionDesc::ActivateAbility { source, ability } =
                        d.options[*i]
                {
                    if self.turn != view.turn_number {
                        self.activations.clear();
                        self.turn = view.turn_number;
                    }
                    let uses = self.activations.entry((source, ability)).or_default();
                    if *uses >= REPEAT_ACTIVATIONS
                        && let Some(pass) = d
                            .options
                            .iter()
                            .position(|opt| matches!(opt, engine_core::OptionDesc::Pass))
                    {
                        return Response::Pick(vec![pass]);
                    }
                    *uses = uses.saturating_add(1);
                }
                Response::Pick(idx)
            }
            Primitive::PickNumber { min, max } => {
                let limit = sampled_max(&d.kind, *min, *max);
                Response::Number(self.range(u64::from(*min), u64::from(limit)) as u32)
            }
            Primitive::Allocate {
                total,
                per_min,
                per_max,
            } => {
                let mut v = per_min.clone();
                let mut left = total - per_min.iter().sum::<u32>();
                while left > 0 {
                    let open: Vec<usize> = (0..n).filter(|&i| v[i] < per_max[i]).collect();
                    let i = open[self.rng.below(open.len() as u64) as usize];
                    v[i] += 1;
                    left -= 1;
                }
                Response::Allocate(v)
            }
            Primitive::Order => {
                let mut idx: Vec<usize> = (0..n).collect();
                self.rng.shuffle(&mut idx);
                Response::Order(idx)
            }
        }
    }
}
