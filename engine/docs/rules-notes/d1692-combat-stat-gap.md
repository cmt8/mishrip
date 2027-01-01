# D-1692. Creature spell discounts and triggered stat differences

See [CR 107.1b, 208, 508.1, 509.1, 601.2a,f, 603.2, 608.2h and 613.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) (effective 2026-11-06), [creature comparisons](d1062-toughness-above-power.md) and [absolute differences](d1152-entering-stat-difference.md).

- A cost reduction uses the proposed creature spell's characteristics on the stack. Compare signed values. A battlefield-only modifier on creatures does not affect the spell. A tie gives no discount. Only a generic part of the cost can be reduced by a generic discount.
- Attack and block triggers refer to the particular creature declared. Determine the difference between its power and toughness when the ability resolves. Retain negative values in the subtraction and use the absolute value for both stat changes. A permanent that left the battlefield cannot receive the bonus, including after a return as a new object.
