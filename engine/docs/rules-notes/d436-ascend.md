# D-436 — Ascend and the city's blessing

Rules effective November 6, 2026. See
[CR 702.131](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[resolution](608-resolution.md) and
[immediate game designations](d244-day-night.md).

* CR 702.131a, 608.2b–c. On an instant or sorcery, ascend is
  evaluated during resolution before the other printed instructions.
  A countered spell or one with no remaining legal targets never
  grants the designation.
* CR 702.131b. On the battlefield, ascend is a static ability.
  Check for it on the actual layered permanents whenever their
  controller has ten or more permanents. The tenth one can be the
  permanent with ascend. An intervening state-based action or loss
  of that ability does not take away a designation already acquired.
* CR 702.131c–d. The designation is public, independent for each
  player and lasts all game. Reapply continuous effects before
  evaluating triggers. In a simultaneous batch, finish all changes
  before checking for ascend. During resolution, check before the
  next instruction, even when no player is about to receive priority.

Forge CardFactoryUtil.java and AbilityUtils.java use separate
permanent and spell checks. CardTraitBase.java checks a trigger's
Blessing flag against the controller. AbilityUtils.java selects
the corresponding branch of each Count$Blessing.A.B expression.
