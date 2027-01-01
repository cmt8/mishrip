# D-572 — Effects on sets of permanents

See [regeneration](701-regenerate.md), [goad](d351-static-goad.md),
[counters](122-counters.md), and
[CR 115.1, 608.2b–c, 701.15, 701.19](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* An instruction referring to each matching permanent evaluates the
  set as it resolves. It does not target those permanents. Hexproof
  or shroud on a creature does not remove it from the group.
* Regenerating several permanents creates a separate shield for each
  object. Each can replace that object's next destruction this turn.
  Creatures arriving later are outside the group.
* Goading creatures controlled by a target player targets only the
  player. If still legal, use that player's current creatures and
  attribute the goad to the ability's controller.
* A counter instruction acting on a set adds counters simultaneously
  through the ordinary replacement process.

Forge RegenerateEffect, GoadEffect and PutCounterEffect distinguish
objects specified by Defined from the targets selected for the spell
or ability. Valid names a battlefield filter in these instructions.
