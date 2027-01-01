# D-437 — Harness and infinity abilities

Rules effective November 6, 2026. See
[CR 701.64, 702.186](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* CR 701.64a–b, 400.7, 707.2. A harnessed permanent keeps its
  designation until it leaves, even after an ability loss or a
  change of control. A fresh copy does not inherit the designation.
  Harnessing it again changes nothing.
* CR 702.186, 613.1f. The ∞ symbol represents a static ability
  granting the named ability while harnessed. Apply the grant
  in the ability layer, so ordinary ability removal can suppress it.
* CR 113.7a, 603.4. Once triggered, the granted ability is
  independent of its source. Losing the designation does not
  cancel a trigger already on the stack.

Forge AlterAttributeEffect.java sets the designation and
CardProperty.java reads it. The phase scripts check it at trigger
time only. A conditional grant gives the same trigger timing and
also exposes the ability only on a harnessed permanent.
