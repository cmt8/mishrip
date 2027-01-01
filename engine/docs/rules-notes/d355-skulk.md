# D-355 — Skulk

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[combat restrictions](508.1cd-509.1bc-701.15-requirements.md)
and [power comparisons](d305-greatest-power.md).

* CR 702.118a–c. Skulk forbids a blocker whose power is greater
  than the attacker's. Additional copies impose no further restriction.
* CR 107.1b, 509.1b and 613.4. Use signed powers after all layers
  as blockers are declared. An equal-power creature can block. A
  subsequent change in power does not undo the declaration.

Forge CardFactoryUtil.java builds a CantBlockBy rule for the
keyword using the attacker's current power. A keyword check in
the engine's evasion pass covers both printed and granted skulk.
