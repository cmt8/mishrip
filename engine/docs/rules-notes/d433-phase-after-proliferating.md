# D-433 — Phasing out selected recipients of proliferation

Rules effective November 6, 2026. See [proliferate](d101-rule-counters.md),
[counter replacements](d424-counter-sources.md), [phasing](d108-phasing.md)
and [resolution](608-resolution.md).

* CR 701.34a. First choose any eligible permanents or players
  without targeting. Propose one additional counter of each
  existing kind on each chosen object or player.
* CR 614.6, 608.2c–d. Finish all counter replacements before
  choosing any subset of the permanents you control that actually
  gained a counter this way. A placement reduced to zero does
  not qualify. A recipient appears only once even if it gained
  several kinds of counters. Players never qualify for phasing.
* CR 702.26a–d,g. Phase out the chosen permanents together, with
  attached objects phasing out indirectly. Objects retain their
  counters and identities when they phase in again.

Forge GameEntityCounterTable.java checks RememberPut after applying
the replacements and only for a positive placement. PhasesEffect.java
uses AnyNumber for the second, independent selection.
