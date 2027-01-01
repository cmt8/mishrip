# D-316 — Moving counters between permanents

Rules effective 2026-11-06. The full rules file is absent from this
checkout. These readings use the existing dated extracts.

* [CR 122.1, 122.2, 122.5, 122.6 and 122.8](122-counters.md).
  Removing from the first permanent and placing on the second are
  parts of one instruction. Both must be possible for that counter.
  Never take counters from a missing object or put them back on the
  same one. A leave trigger that copies the old counters is a different
  instruction, covered by [D-315](d315-copy-departed-counters.md).
* [CR 115.3 and 608.2b](d113-several-targets.md). Announce an ordered
  pair of distinct targets when required, even if neither has a counter.
  If one becomes illegal the other stays legal but no counters move
  between them.
* [CR 608.2c–d](608-resolution.md). The controller chooses how many and
  which kinds to move during resolution, including zero for any number.
  Recipients selected at this point are not targets. Leave the battlefield
  unchanged until all portions of one distribution have been chosen.
* [CR 614.16 and 616.1](614-616-replacement-prevention.md). The number of
  counters of a kind put on one recipient at once includes those moved from
  different objects. Apply placement replacements once to that total.
  Additional counters do not increase the quantity removed.

Forge [MoveCounter](../forge/effects.md), CountersMoveEffect.java,
uses its first of two targets as the source. A single target can
supply either end when the other is explicit. ValidDefined supplies a
set of recipients and ValidSource a set of donors. Unsupported conditions
on the transfer or its result must remain blockers.
