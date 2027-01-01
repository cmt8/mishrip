# D-1178 Casting from the top with a mana value minimum

[CR 107.3, 118.9, 202.3, 305.1–2, 401.5, 601.2b–f, 601.3a, 708.4 and 712.8c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [limited permanent spells](d1222-limited-permanent-cast.md) and [zone allowances](d518-zone-spell-allowances.md).

- Forge's ValidAfterStack checks the proposed spell. Evaluate the chosen face or face-down spell. Count every X at its announced value. No amount of additional mana paid can bring a fixed mana value up to the minimum. Reducing the price leaves the mana value alone.
- Use a lower bound specific to this casting permission. Combine it with other requirements, including parity, the number of distinct targets, whether X is payable, and any upper limit. A second permission does not inherit the lower bound.
- The accompanying permission to play a land still needs a legal land play. Neither permission is spent by use. After a top card moves, the caster cannot look at the new one until the cast finishes. The opponent does not learn either hidden card from the decision.
