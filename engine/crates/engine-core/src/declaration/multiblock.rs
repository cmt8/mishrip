//! D-667. Multiple answer slots for one blocker are interchangeable.
//! Collapse each run to one flow node with the remaining capacity.
//! An edge to an attacker always has capacity one, even for an
//! unrestricted blocker. See docs/rules-notes/d667-additional-blocks.md.
use super::*;

impl Creature {
    pub(super) fn blocks_once(&self) -> u32 {
        self.duties
            .iter()
            .filter(|d| matches!(d, Duty::BlocksIfAble { .. }))
            .count() as u32
    }
}

/// The remaining alternatives of one blocker. Remove fixed pairs,
/// scoring them once before building the flow.
#[derive(PartialEq, Eq)]
struct Blocker {
    remaining: usize,
    active: bool,
    first: u32,
    choices: Vec<(usize, u32)>,
}

struct Blocks<'a> {
    rules: &'a Rules,
    forced: &'a [Group],
    counts: Vec<u32>,
    fixed_score: u32,
    blockers: Vec<Blocker>,
    paid: bool,
    require_pair: bool,
}

impl Rules {
    pub(super) fn multiple(&self) -> bool {
        self.kind == Kind::Blockers
            && self
                .creatures
                .windows(2)
                .any(|p| p[0].creature == p[1].creature)
    }

    pub(super) fn multi_flow(
        &self,
        at: &dyn Fn(usize) -> Option<Answer>,
        forced: &[Group],
        t: &Tally,
        require_pair: bool,
    ) -> Option<(u32, Vec<u32>)> {
        let paid = self.paid_blocks().is_some();
        let mut counts = vec![0; self.attackers.len()];
        let mut fixed_score = 0;
        let mut blockers = Vec::new();
        let mut start = 0;
        for slots in self.creatures.chunk_by(|a, b| a.creature == b.creature) {
            let c = &slots[0];
            let mut used = vec![false; c.choices.len()];
            let mut b = Blocker {
                remaining: slots.len(),
                active: false,
                first: c.blocks_once(),
                choices: Vec::new(),
            };
            for i in start..start + slots.len() {
                if let Some(answer) = at(i) {
                    b.remaining -= 1;
                    if let Some(k) = answer {
                        if core::mem::replace(used.get_mut(k)?, true) {
                            return None;
                        }
                        counts[self.attacker_index(c, k)?] += 1;
                        fixed_score += c.choices[k].obeys - if b.active { b.first } else { 0 };
                        b.active = true;
                    }
                }
            }
            start += slots.len();
            if c.alone && !require_pair {
                if b.active {
                    return None;
                }
                continue;
            }
            if b.remaining > 0 {
                for (k, x) in c.choices.iter().enumerate() {
                    if !used[k] {
                        b.choices
                            .push((self.attacker_index(c, k)?, x.obeys - b.first));
                    }
                }
            }
            if b.active {
                b.first = 0;
            }
            if b.active || !b.choices.is_empty() {
                blockers.push(b);
            }
        }
        let board = Blocks {
            rules: self,
            forced,
            counts,
            fixed_score,
            blockers,
            paid,
            require_pair,
        };
        board.solve(t)
    }
}

impl Blocks<'_> {
    /// CR 509.1b–d. A table-wide limit, or a budget divided by a
    /// uniform price, limits distinct creatures. Unless it binds,
    /// the usual single flow suffices. Otherwise try sets of eligible
    /// blockers. Permitting a creature does not force it to block.
    fn solve(&self, t: &Tally) -> Option<(u32, Vec<u32>)> {
        let n = self.blockers.len();
        let limit = self.rules.block_limit().map_or(n, |m| m as usize).min(n);
        let mut allowed: Vec<_> = self.blockers.iter().map(|b| b.active).collect();
        let spare = limit.checked_sub(allowed.iter().filter(|&&a| a).count())?;
        if limit == n {
            allowed.fill(true);
            return self.relax(&allowed, t);
        }
        // Identical optional blockers are interchangeable. Enumerate
        // how many of each, never permutations of the same set.
        let mut classes: Vec<Vec<usize>> = Vec::new();
        for (i, b) in self.blockers.iter().enumerate().filter(|(_, b)| !b.active) {
            if let Some(group) = classes.iter_mut().find(|g| self.blockers[g[0]] == *b) {
                group.push(i);
            } else {
                classes.push(vec![i]);
            }
        }
        self.choose(&classes, spare, &mut allowed, t)
    }

    fn choose(
        &self,
        classes: &[Vec<usize>],
        spare: usize,
        allowed: &mut [bool],
        t: &Tally,
    ) -> Option<(u32, Vec<u32>)> {
        if spare == 0 {
            return self.relax(allowed, t);
        }
        let (group, rest) = classes.split_first()?;
        let min = spare.saturating_sub(rest.iter().map(Vec::len).sum());
        let mut best = None;
        for n in (min..=spare.min(group.len())).rev() {
            for &i in &group[..n] {
                allowed[i] = true;
            }
            let trial = self.choose(rest, spare - n, allowed, t);
            for &i in &group[..n] {
                allowed[i] = false;
            }
            if let Some((score, counts)) = trial
                && best.as_ref().is_none_or(|(value, _)| *value < score)
            {
                best = Some((score, counts));
                if self.paid {
                    break;
                }
            }
        }
        best
    }

    /// Same relaxation as Rules::flow. Reward the first assignment of
    /// a creature for "blocks if able" and each distinct pair for its
    /// own duties. The enclosing search handles conditional minimums.
    fn relax(&self, allowed: &[bool], t: &Tally) -> Option<(u32, Vec<u32>)> {
        t.flow();
        let n = self.blockers.len();
        let (src, sink) = (0, 1 + n + self.counts.len());
        // D-1816. Count a blocker with several choices only once.
        // First assignments of previously unused creatures go through
        // a shared edge. Reward filling its lower bound just as for
        // required minima on attackers, then remove that reward.
        let active = self.blockers.iter().filter(|b| b.active).count();
        let need = if self.require_pair {
            2usize.saturating_sub(active)
        } else {
            0
        } as i64;
        let first = if need > 0 { sink + 1 } else { src };
        let mut g = Flow::new(sink.max(first) + 1);
        let weight = |w: u32| if self.paid { 0 } else { i64::from(w) };
        let big = 1
            + self
                .blockers
                .iter()
                .map(|b| weight(b.first) + b.choices.iter().map(|&(_, w)| weight(w)).sum::<i64>())
                .sum::<i64>()
            + self
                .rules
                .attackers
                .iter()
                .map(|a| weight(a.must_be_blocked))
                .sum::<i64>();
        if need > 0 {
            g.edge(src, first, need, -big);
            g.edge(src, first, n as i64, 0);
        }
        let mut cap = 0;
        for (i, b) in self.blockers.iter().enumerate() {
            if !allowed[i] || b.remaining == 0 {
                continue;
            }
            cap += b.remaining as i64;
            g.edge(
                if b.active { src } else { first },
                1 + i,
                1,
                -weight(b.first),
            );
            if b.remaining > 1 {
                g.edge(src, 1 + i, b.remaining as i64 - 1, 0);
            }
            for &(j, w) in &b.choices {
                g.edge(1 + i, 1 + n + j, 1, -weight(w));
            }
        }
        let mut value = weight(self.fixed_score);
        let mut counts = self.counts.clone();
        for (j, a) in self.rules.attackers.iter().enumerate() {
            let assigned = counts[j];
            let max = if self.forced[j] == Group::None {
                0
            } else {
                a.max_blockers.unwrap_or(n as u32)
            };
            let room = max.checked_sub(assigned)?;
            let min = if self.forced[j] == Group::Blocked || assigned > 0 {
                a.minimum().saturating_sub(assigned)
            } else {
                0
            };
            if min > room {
                return None;
            }
            if assigned > 0 {
                value += weight(a.must_be_blocked);
            }
            if room == 0 || a.minimum() > max {
                continue;
            }
            let bonus = if assigned == 0 {
                weight(a.must_be_blocked)
            } else {
                0
            };
            let node = 1 + n + j;
            g.edge(node, sink, 1, -bonus - if min > 0 { big } else { 0 });
            if min > 1 {
                g.edge(node, sink, i64::from(min - 1), -big);
            }
            if room > min.max(1) {
                g.edge(node, sink, i64::from(room - min.max(1)), 0);
            }
            value -= big * i64::from(min);
        }
        // Unused assignments cost nothing.
        g.edge(src, sink, cap, 0);
        value -= g.run(src, sink, cap).1;
        if need > 0 {
            if g.inflow(first) < need {
                return None;
            }
            value -= big * need;
        }
        for (j, count) in counts.iter_mut().enumerate() {
            *count += g.inflow(1 + n + j) as u32;
            if (self.forced[j] == Group::Blocked || self.counts[j] > 0)
                && *count < self.rules.attackers[j].minimum()
            {
                return None;
            }
        }
        Some((u32::try_from(value).ok()?, counts))
    }
}
