# D-724 — Destroy creatures stronger than a single target

Read [CR 608.2b, 608.2h](608-resolution.md),
[power and toughness](613-layers.md),
[CR 107.1b](d305-greatest-power.md) and
[destruction](701-regenerate.md).

* The chosen creature is the spell's only target. If it is no
  longer legal as resolution begins, nothing is destroyed.
* Use its current power at resolution, including counters and
  temporary modifiers. A negative power is a valid comparison
  value. Creatures whose power equals that value do not qualify.
* Inspect each creature once before proposing destruction of the
  entire matching group. Only the chosen target must be targetable.
  Normal destruction replacements can apply to group members.

Forge ValidCards compares each creature with a Targeted power
expression while ValidTgts independently requires one creature.
