# D-556 — Filtering the existing permanent target

See [one-object conditions](d119-object-conditions.md),
[several targets](d113-several-targets.md), and
[emblems](114-emblems.md), CR effective November 6, 2026.

* CR 115.1, 608.2b–c, 608.2h. An instruction about the target
  does not ask for a new target. Apply a type test to that object
  as the instruction is reached. When it fails, skip only that
  instruction. An illegal permanent target is unaffected even by
  a negative test if another legal target lets the ability resolve.
* CR 114, 613.1d, 613.4. An emblem grants an independent ability.
  A base power and toughness set by an animation applies before
  modifiers from counters already on the permanent.

Forge AbilityUtils.getDefinedCards splits Targeted at the dot,
collects card targets across the ability's choices, then applies
the suffix as a Card filter. Player choices contribute no objects.
