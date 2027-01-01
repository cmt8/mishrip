# D-552 — One target for each opponent

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [variable groups](d192-variable-targets.md),
[resolution](608-resolution.md),
[public choices](d169-public-choices.md)
and [target legality](d280-targeting.md).

* CR 115.3, 601.2c, 603.3d. For each opponent, choose the
  required or optional target controlled by that player. A card
  in a graveyard belongs to the graveyard of its owner. The
  player is not targeted. A required group needs a legal option
  for every opponent. An optional group can include none.
* CR 115.7, 707.10. Preserve which opponent each target is for
  even as a spell is copied or targets are changed. A new target
  must meet the restrictions for that opponent.
* CR 608.2b. Check each chosen target at resolution, including
  control by that same player. Ignore illegal targets. A spell or
  ability with one or more targets and no legal ones fails to resolve.
* CR 608.2 and its Blatant Thievery example. Perform the instruction
  on all qualifying objects together. A single gain of control
  applies a single continuous effect to all of them.
* CR 610.3. For exile until the source leaves, link each actual
  exile to that object. If it has already left, exile none.

Forge TargetRestrictions.java marks TargetsForEachPlayer separately
from the ordinary quantity and from TargetsWithDifferentControllers.
The supported bound counts opponents, with a matching opponent
restriction on every candidate.
