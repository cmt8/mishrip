# D-305 — Comparing creature power

[Wizards, Commander Masters release notes, Selvala, Heart of the Wilds](https://magic.wizards.com/en/news/feature/commander-masters-release-notes).
See [603](603-triggered-abilities.md), [608](608-resolution.md),
[613](613-layers.md) and [power filters](d274-integer-filters.md).
Tests in `crates/harness/tests/forge_greatest_power.rs`.

- CR 603.4, 608.2a, 608.2c. An intervening “if” must hold on triggering
  and resolution. A condition on a draw instruction is evaluated only
  as resolution reaches it, before offering the choice to draw.
- CR 608.2h, 400.7. For the entering creature, use current information
  or the power and controller it had immediately before it left. A
  creature returning to the battlefield is a separate competitor.
- CR 107.1b, 208.3, 208.5, 613.4. Compare signed power after all
  applicable effects. A creature with no value has power zero.
  A noncreature permanent has no power. To have the greatest power,
  tying for greatest suffices. To exceed each other creature, a tie
  fails. If there are no creatures then nobody controls a creature
  with the greatest power.
