# D-630. Draws based on a sacrifice

[CR 107.1b, 205.4, 601.2h, 608.2h and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-164](d164-sacrifice-amounts.md). Use the sacrificed
permanents' last battlefield characteristics at payment. Legendary
is a supertype and can change. A spell copy uses the same paid
sacrifices. A test for exactly one match must distinguish two matches
from one even when one is the most common cost.

Limit equality comparisons to unsigned counts of the sacrifices.
Signed power or toughness could be negative before the final result
is used. For an ordinary draw based on power, retain the existing
zero floor. Forge DrawEffect reads IfDesc only for getStackDescription,
so a display hint cannot change which cards are drawn. Continue
checking all cost, number, recipient and condition fields.
