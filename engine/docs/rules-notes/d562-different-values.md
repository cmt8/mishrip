# D-562 — Any number of targets with different mana values

See [CR 115.7d–e and 202.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[variable groups](d192-variable-targets.md), [target rechecks](608-resolution.md)
and [copies](d552-opponent-targets.md).

* CR 107.3, 202.3, 601.2b–c. Choose X before the targets. Check the
  card in its graveyard, using only the front face for a modal
  double-faced card. X in that card's own mana cost is zero.
  Among the eligible cards, a mana value already selected is unavailable
  for any later choice. The caster may choose no targets.
* CR 115.7, 707.10. A copy has the same X and the same number of
  targets. Check new choices against the final set. Keeping a
  now-illegal original target is allowed.
* CR 608.2b. Recheck each chosen target. A departed card is no longer
  legal but does not prevent the others from returning. No choices
  differ from having made choices that all became illegal.
* CR 400.6, 603.6a. Return the legal cards in a single event.

Forge TargetRestrictions reads TargetsWithDifferentCMC.
SpellAbility checks the mana value of each candidate against the
other targets. The maximum supplied by Count$ValidGraveyard can
exceed the actual number of eligible cards after the X test.
