# D-258 — Two damage instructions in one event

[CR 120.4 and 603.2c](d121-damage.md), [CR 608.2b–c,h](608-resolution.md)
and [CR 700.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A spell or ability can deal damage to a chosen target and to another
  recipient at the same time. Determine both amounts and recipients
  before applying the event. If both describe one recipient of damage
  from one source, apply prevention and replacement to the total.
  Different recipients still have independent replacement choices.
- Check each target at resolution. If one of two targets has become
  illegal, the other can still receive damage. With no legal targets
  remaining the whole spell or ability fails to resolve, including any
  damage to its controller and any later instructions.
- [Forge's damage table](../forge/effects.md) adds amounts by source
  and target. Only compile an explicit pair starting with DamageMap
  and closed by DamageResolve. No intervening effects, nested tables
  or independent conditions. Continue with any later instructions
  after applying that batch, without an intervening priority window.
