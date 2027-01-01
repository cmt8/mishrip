# D-212. Targets named again in a later instruction

Comprehensive Rules effective 2026-11-06. See [several
targets](d113-several-targets.md), [fight](d133-fight.md),
[object conditions](d119-object-conditions.md), [resolution](608-resolution.md)
and [moving a card and finding it again](608.2c-400.7j-those-cards.md).

* **115.3, 601.2c.** Target slots are chosen for the spell or
  ability. Later instructions referring to the same creature or
  player do not ask the controller to choose it again.
* **608.2b–c.** Check target legality as resolution begins. The
  other instructions still work if a separate target became
  illegal. A target may gain shroud or change controller during
  the resolution without stopping later instructions about it.
* **608.2h.** Information about a particular permanent comes
  from its current characteristics or its last known information,
  including the controller of a creature destroyed earlier.
* **400.7j, 614.6.** After a move to a public zone, a later
  instruction in the same effect can find the moved object.
  Use the engine's existing note of the actual movement. Never
  assume that an intended move happened.

Forge AbilityUtils and SpellAbility walk back from a subability
to the nearest ancestor targeting the relevant kind of object.
Do not use a new target of this link, or an unchosen optional
slot that might fall back to an earlier link.

Invented tests in forge_parent_targets.rs.

[122.1](122-counters.md) and [202.3b](712-double-faced-cards.md).
Use the actual counters of the object as the effect reads them.
A permanent's last known mana value includes a transforming card's
front-face cost even if the back face has no printed mana cost.
