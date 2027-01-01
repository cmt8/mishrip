# D-317 — Two distinct targets with different restrictions

[CR 115.3, 608.2b](d113-several-targets.md), [CR 601.2c and
602.2](601-casting-602-activating-605-mana.md), [CR 122.5](122-counters.md)
and [D-316](d316-move-counters.md), effective 2026-11-06.

* The words “another target” in a transfer require two different
  permanents. Each slot has its own restrictions. In particular the
  first can require a permanent you control and the second can allow
  any permanent.
* A legal announcement needs a complete pair. Remove a candidate
  from the first slot if choosing it leaves the second slot empty.
  On resolution each target is checked against its own restriction.
  Moving a counter still requires two legal objects with a counter
  available on the first.
* In Forge the first record may target without pumping. The next
  MoveCounter then reads Source$ ParentTarget and TargetUnique$ True.
  Reject optional or multiple parent slots and other interpretations.
