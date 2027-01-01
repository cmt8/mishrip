# D-716 — Changing the number of times to proliferate

Read the existing extracts for [CR 701.34a](d101-rule-counters.md),
[replacements](614-616-replacement-prevention.md),
[the player giving counters](d424-counter-sources.md) and
[phasing the recipients](d433-phase-after-proliferating.md).

* CR 614.5, 616.1. Replace the instruction before the affected
  player makes any selections. Each doubling ability applies once,
  including when more than one copy of the ability applies.
* CR 608.2c, 701.34a. Each proliferation involves an independent
  choice of any number of eligible permanents and players. For
  each choice finish all replacements on the resulting counters
  before the next choice. The same object may be chosen again.
* CR 614.6. A following instruction referring to permanents that
  got counters this way sees the union of recipients across these
  proliferations. Check controller and positive placements after
  all the choices.

Forge CountersProliferateEffect resolves the Num replacement first
and performs that many separate proliferation choices.
