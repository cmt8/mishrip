# D-560 — A creature targeted to measure its power

See [one-object conditions](d119-object-conditions.md) and
[targeted amounts](d558-targeted-amounts.md), CR effective November 6,
2026.

* CR 115.1, 601.2c, 603.3d. A target named only to supply a value
  still has to be chosen on the stack. An optional instruction does
  not make the target optional.
* CR 608.2b,h, 107.1b. An illegal sole target prevents resolution.
  Otherwise measure the object when the effect is applied. Life
  and card quantities cannot be negative. This is one quantity
  even when a player draws several cards in succession.

Forge's target-only Pump stores the target for the following Draw
or GainLife. The Targeted expression reads from that choice.
