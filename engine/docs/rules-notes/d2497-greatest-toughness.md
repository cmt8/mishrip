# D-2497. Greatest toughness at resolution

See [CR 107.1b, 603.4, 608.2h and 613.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [D-568](d568-conditional-grants.md) and the [Abzan Beastmaster ruling dated 2014-11-24](https://www.mtg.wtf/card/frf/119/Abzan-Beastmaster).

- A condition within the draw instruction is evaluated as the instruction resolves. The ability triggers when the upkeep starts even if another player currently has the largest creature.
- Compare each creature's current toughness after continuous effects. At least one of the controller's creatures must attain the maximum. A tie succeeds. An empty battlefield fails.
- Require both grouped maxima to use the same characteristic, compare with greater than or equal, and retain the nonempty control check. `forge_greatest_toughness` exercises the timing, control, tie, and empty-battlefield cases.
