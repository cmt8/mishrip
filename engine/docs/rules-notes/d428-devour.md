# D-428 — Devour

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [sacrifice](d176-sacrifice.md), [replacement order](614-616-replacement-prevention.md)
and [counter placement](122-counters.md).

* CR 702.82a,c and 701.21a. The entering permanent's controller
  may sacrifice any number of creatures they control or, for
  devour with a quality, that many eligible permanents. Zero is
  legal. The permanent enters with N +1/+1 counters for each
  sacrifice. The sacrificed permanents leave before the entrant
  is on the battlefield.
* CR 614.13a. Exclude all objects entering or leaving a zone as
  part of this same event. The controller cannot choose a permanent
  already sacrificed to a previous devour replacement.
* CR 118.11, 614.5 and 616.1. Changing a sacrificed permanent's
  destination does not change the count. Re-evaluate replacements
  on the entrant after the sacrifices. For example, a counter
  doubler that was sacrificed no longer applies.
* CR 509.1b. A blocker restriction comparing power to that of the
  source uses the current power at declaration. The name of the
  script variable supplying it has no bearing on the comparison.

Forge Devour.java parses the amount and optional quality.
CardFactoryUtil.java constructs a Moved replacement for the host
and an optional sacrifice leading to a count times the amount.
References to past devouring (CR 702.82b) require separate support.
