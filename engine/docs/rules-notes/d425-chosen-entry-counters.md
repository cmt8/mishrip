# D-425 — Choosing a type and entering with counters

Rules effective November 6, 2026. See [entry choices and linked
abilities](614.12a-607.2d-chosen-type-color.md),
[entry counters](122-counters.md) and [replacement order](614-616-replacement-prevention.md).

* CR 614.12, 614.12a and 109.5. The prospective controller makes
  the choice while modifying how the permanent enters. Use that
  answer before it enters. Count matching permanents already on the
  battlefield, excluding everything entering in this batch.
* CR 205.3m, 702.73, 607.2d. A creature with all creature types
  counts once for the type chosen. A later continuous effect linked
  to that choice applies to matching creatures as they change.
* CR 122.6a and 616.1. The amount determined during entry remains
  fixed. Other applicable replacements can then change it. A
  continuous effect counting counters uses the actual number now
  on that permanent.

Forge ChooseTypeEffect.java stores the choice before running the
subability. CountersPutEffect.java handles its ETB flag by adding
the counters to the entry rather than after resolution.
