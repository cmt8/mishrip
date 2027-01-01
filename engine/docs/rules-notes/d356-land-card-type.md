# D-356 — Enchanted permanents becoming colorless lands

CR effective 2026-11-06. See [205.1a and 305.7](d119-type-setting.md),
[613.1 and 613.6](613-layers.md),
[305.6](113-abilities-given.md) and [D-155](d155-card-types.md).

* Apply the card type change first. Keep supertypes and counters.
  Remove subtypes that no longer have a supporting card type.
  Making a land into a land without specifying a land subtype
  leaves its existing land types intact.
* If a basic land type is specified in place of the old land types,
  apply that operation to the resulting land. It loses abilities
  from its own text, copied characteristics and old land types and
  receives the mana ability for the new land type. External grants
  in layer six still apply.
* CR 105.2c and 613.1e. Colorless means no colors. An explicit
  instruction to lose all abilities acts in layer six, suppressing
  intrinsic mana abilities too. An ability the same instruction
  grants is available afterward.

Forge StaticAbilityContinuous.java handles RemoveCardTypes and
RemoveLandTypes separately. SetColor is independent of both.
