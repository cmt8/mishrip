# D-1490. Count permanent cards for a graveyard target

[CR 110.4a, 202.3, 601.2c, 608.2b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Compare mana value to the number of permanent cards in the spell controller’s graveyard. Count the prospective target itself, lands and other permanent cards exactly once each. An instant, a sorcery or a card in a different graveyard contributes nothing.
- A nonland permanent restriction applies only to the target. Check eligibility when choosing or changing targets and again on resolution. Losing another permanent card can make a target illegal even though it remains in the same graveyard.
- A spell with no legal targets remaining leaves the stack without resolving.
