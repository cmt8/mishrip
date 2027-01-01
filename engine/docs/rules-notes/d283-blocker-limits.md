# D-283 — Minimum and maximum blockers per attacker

Comprehensive Rules effective November 6, 2026. See the extracts for
[509.1a–c, 702.111b and 734.1](508.1-509.1-declarations.md)
and [requirements](508.1cd-509.1bc-701.15-requirements.md).
Tests in `crates/harness/tests/forge_blocker_limits.rs` and
`crates/engine-core/src/declaration.rs`.

- CR 509.1a–c. Check restrictions on the entire declaration of
  blockers before maximizing the requirements it satisfies. An
  attacker may remain unblocked unless a requirement would force a
  legal block. One blocker may normally block only one attacker.
- CR 702.111b. Menace sets a lower bound of two if the creature
  is blocked. A stricter lower bound supersedes it. Intersect all
  lower and upper bounds. If no positive count satisfies every
  restriction, no block is possible, even if an effect would
  otherwise require a creature to block.
- CR 509.1b, 509.1h. The legal count is checked at declaration.
  A later change in a restriction, or a creature leaving combat
  after the declaration, doesn't reopen the decision.

For a partial choice without duties, find enough unused blockers
to satisfy outstanding minima on the attackers already being
blocked. With requirements, solve a capacitated flow enforcing
every upper bound. Split each unresolved lower bound when the
relaxed optimum blocks that attacker with too few creatures.
One branch skips the attacker and the other requires the full
minimum. Only group attackers with identical bounds and duties.

For "unless all creatures defending player controls block it", the
minimum is the entire defending creature count, including those that
cannot block. It only restricts positive counts. It creates no duty
to block. Each defending player uses their own board in multiplayer.
