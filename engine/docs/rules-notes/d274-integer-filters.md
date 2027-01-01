# D-274 — Intersecting power, toughness and mana value filters

Comprehensive Rules effective November 6, 2026. See the extracts for
[208.3](402-305-401.5-rules-about-players.md),
[613.1, 613.4 and 208.2a](613-layers.md),
[202.3](d190-mana-value-filters.md), [508.1c](506-511-combat-keywords.md)
and [608.2b, 608.2h](608-resolution.md). See also
[Forge filters](../forge/script-format.md) and
`crates/harness/tests/forge_integer_filters.rs`.

- CR 208.2a, 208.3, 613.4. Use the actual characteristic after
  applicable effects and counters. A missing characteristic cannot
  satisfy the comparison, even for equality to zero. Effects changing
  combat damage assignment have no bearing on this comparison.
- CR 508.1c, 608.2b,h. Test a declaration restriction on the current
  board, and target legality both when choosing targets and on
  resolution. A one-shot effect that creates a temporary bonus checks
  which creatures qualify when that effect resolves.
- CR 202.3. Compare mana value independently of the other characteristics.
  Each plus-separated predicate in one Forge alternative must hold.
  Intersect inclusive bounds, using checked arithmetic for strict
  inequalities. An equality constrains both ends of the interval.
  Reject contradictory ranges, out-of-range endpoints and a mix of
  constant and resolution-time bounds on the same mana value.
