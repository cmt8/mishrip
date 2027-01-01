# D-330 — Each other player and graveyard target selection

[CR 102.3, 115.1, 608.2c and 701.21a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
November 6, 2026. In a free-for-all each other player is an opponent.
Forge PlayerProperty compares Other to the source's controller. Apply
this in player instructions, including effects over several players.
Use the ability's controller even when that player is not active. This
equivalence would need revisiting if teams are supported.

[Forge's AI keys](../forge/script-format.md) include AITgtOwnCards.
Only ChangeZoneAi reads that key in the pinned code. It influences
what the computer considers and imposes no targeting restriction.
An actual ownership restriction in ValidTgts still narrows the set.
