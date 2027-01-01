# X in a permanent's own enters trigger (D-161)

- [CR 107.3m](614-616-replacement-prevention.md) and
  [601.2b](601-casting-602-activating-605-mana.md). Capture the
  announced X from the spell when it becomes a permanent. Its own
  enters trigger can use that value, even after the source leaves.
  Do not count the mana actually spent. Multiple X symbols all
  refer to the one announced value.
- [603.2–3](603-triggered-abilities.md) and [704](704-sba.md).
  Capture on triggering, before state-based actions, ordering or
  choosing targets. Additional occurrences each keep the same value.
  The permanent's own mana value still treats X as zero.
- [707.10](707-spell-copies.md). Copying the permanent spell copies
  the announced choice. Copying its resulting triggered ability also
  preserves that X. A later return of that card from another zone
  doesn't bring the old X along.

See [Forge expressions](../forge/script-format.md) and the invented
games in `crates/harness/tests/forge_entry_x.rs`.
