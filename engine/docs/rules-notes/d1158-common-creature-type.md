# D-1158 Count the largest group sharing one creature type

[CR 106.1b, 205.3m, 605.3b, 608.2h, 613.1d and 702.73a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [Kaldheim release notes](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22) and [Forge list expressions](../forge/script-format.md).

Count each creature type independently, then take the maximum without choosing a type. Two different types never form one larger group just because a creature has both. Creatures with every creature type count once toward every candidate. A creature without any creature types contributes nothing. Use the current creatures and types when the amount is evaluated, including the source if it qualifies.

For a tap ability that produces any one color, the choice applies to the whole amount. Keep other activation costs outside this mana count because paying a cost might remove a creature before resolution. See `forge_common_creature_type`.

CR 605.2 permits activation with priority even when no creatures qualify. Offer a plain tap for zero without a color choice. This contribution cannot fund a spell and produces no mana.
