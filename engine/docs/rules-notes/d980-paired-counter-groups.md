# D-980 — Put different counters on two groups of permanents

Read [CR 122](122-counters.md), [paired counters](d761-paired-counters.md),
[counter prohibitions](d819-permanent-counter-prohibitions.md) and
[Forge PutCounterAll](../forge/effects.md).

- CR 608.2c,h and 614.16 (2026-11-06). One instruction places
  counters on both sets simultaneously. A permanent in both groups
  gets both kinds. A prohibition or replacement for one kind leaves
  the other placement intact.
- CR 115.10 and 400.7. Neither group targets. Determine each group
  at resolution. StrictlyOther excludes the source object from that
  group alone.
- Forge ValidCards2 and CounterType2 describe the second group.
  CounterNum2 defaults to the first group's amount.
