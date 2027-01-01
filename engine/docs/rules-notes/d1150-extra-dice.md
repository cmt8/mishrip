# D-1150 Rolling additional dice and ignoring the lowest

See [CR 706](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[rolling dice](d181-roll-dice.md), [mana rolls](d1137-mana-roll.md)
and [replacement effects](614-616-replacement-prevention.md).

* CR 614.1a, 614.5, 616.1. A replacement affects one instruction
  to roll dice, even when that instruction rolls several. Apply
  each replacement once in the order chosen by the roller. Adding
  two dice also means ignoring the two lowest results.
* CR 706.1, 706.2, 706.6. "If that player was instructed to ignore
  the lowest roll and multiple results are tied for the lowest,
  the player chooses one of those rolls to be ignored." Keep the
  original positions of the tied dice. All dice in a supported
  batch have the same number of sides and the same modifier.
* CR 603.2c, 706.3–4, 706.6. Only retained faces count for the
  natural and modified results, the table, and triggered abilities.
  An instruction to roll again starts a fresh roll with the
  original count, subject to replacements again.

Forge's RollDice replacement adjusts both Number and Ignore.
Require both increments in order for the roller's own dice.
Other choosers, conditional replacements, planar dice and swaps
need separate handling. See `forge_extra_dice.rs`.
