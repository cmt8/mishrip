# D-545 — Copy choices limited by actual casting payment

Rules effective November 6, 2026. See [payment totals](d290-mana-spent.md),
[entry replacements](614-616-replacement-prevention.md) and
[copy rules](707-copies.md).

* CR 400.7d, 601.2f–i. The permanent spell retains the actual
  mana spent, including fixed symbols and repeated colors. A
  discount can make the total smaller than the announced X.
  An object entering without being cast has no casting payment.
* CR 614.12a, 707.5. As the permanent enters, its prospective
  controller may copy a qualifying current battlefield object.
  This choice does not target. Resolve the mana value bound
  against actual payment before offering anything.
* CR 707.9. Apply the indicated type and keyword exceptions as
  part of copying, before entry replacements on the copied card.

Forge CloneEffect.java filters the candidates using Choices.
AbilityUtils.java uses CastTotalManaSpent for the spell's payment.
