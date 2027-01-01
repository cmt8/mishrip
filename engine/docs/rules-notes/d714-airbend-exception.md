# D-714 — Airbend all except a chosen target

Read [the rules for airbend](d713-airbend.md), [CR 608.2b–c](608-resolution.md)
and [the casting restrictions](118.9-alternative-costs.md).

* Announce either zero or one target creature. Choosing none does
  not make resolution illegal. Airbend every creature in that case.
* If the player chose a target and it is illegal as resolution begins,
  the spell has no legal targets. No creature is exiled and no
  subsequent restriction is created.
* Otherwise exile all the other creatures in one instruction.
  The permission to cast the resulting cards cannot override a
  prohibition from casting outside the hand. When the prohibition
  ends, remaining exiled objects retain their own permissions.

Forge uses an empty Pump as the target holder, then excludes it
with Creature.NotDefinedTargeted.
