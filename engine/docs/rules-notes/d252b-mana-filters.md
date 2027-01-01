# D-252b — Repeatable mana filters

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 605 and the payment planner](605-mana-abilities-costs-and-yields.md)
and [counter payments](d252-mana-counters.md).

> 605.3c Once a player begins to activate a mana ability, that ability can’t be activated again until it has resolved.

- CR 118.3, 601.2g–h and 605.3a–b. An ability that costs mana and
  produces one mana may be used more than once in the same payment.
  Each activation pays its own cost in full and resolves immediately
  before the next. The selection of mana for a generic component can
  matter even when all the units in the pool are unrestricted.
- CR 302.6, 602.5 and 605.3a. A cost solely in mana has no tap symbol.
  A creature may pay it on the turn it enters or after tapping, and it
  may be the source of an outer ability with a tap cost.
- CR 601.2f, 602.2b. A cost reduction can remove the entire generic
  payment. The filter is still repeatable. While planning a payment
  the engine needs at most one conversion per symbol in the outer
  requirement. As in D-066 it does not count the proceeds of a planned
  conversion toward another activation's cost. Mana already in the pool
  is available as usual.
  If a fully discounted conversion permits any X and the spell sets no
  separate bound, automatic X choices count the finite resources only.
  Float any additional mana before announcing that spell.
- The order of choices for automatic payment must make progress even
  if converting the same mana back to itself is legal. Prefer finite
  resources until the pool can cover the payment through filters. Then
  choose a conversion minimizing the remaining conversions
  needed. Use the same ordering for each choice of generic units.

Invented games in [forge_mana_filters.rs](../../crates/harness/tests/forge_mana_filters.rs).
