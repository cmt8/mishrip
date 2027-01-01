# D-1144 Adding mana after placing a counter on the source

Comprehensive Rules, November 6, 2026. See [activation and mana](601-casting-602-activating-605-mana.md),
[counter costs](d993-counter-cost-mana.md) and [resolution](608-resolution.md).

- CR 605.1a, 605.2, 605.3a–b. No target, no loyalty symbol,
  and the ability could produce mana. Resolve immediately even
  when adding zero. Counter triggers wait for normal priority.
- CR 608.2c, 608.2h, 122.6. Tap as the cost. Put the counter
  on the permanent as an effect, then read its current counter
  count. All mana has one chosen color.
- CR 101.2, 609.3, 614.5, 616.1. If placement is prohibited,
  any earlier counters still count. Affected players order
  competing replacements. Effect-only multipliers apply here.
- For payment, forecast the counter event after tapping on an
  isolated state. Use the minimum available across replacement
  orders. If the order search exceeds the budget, count only
  existing counters. Floating mana first remains available.

The Forge chain must use one named, nonkeyword counter kind
both for placement and for the amount of the mana instruction.
Invented examples in `forge_counter_then_mana.rs`.
