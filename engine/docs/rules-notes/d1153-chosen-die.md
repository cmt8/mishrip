# D-1153 Choosing one of two dice and using both results

See [rolling dice](d181-roll-dice.md), [ignoring dice](d1150-extra-dice.md)
and [resolution](608-resolution.md).

- CR 706.2, 706.4 and 706.6. Choose one of two final results.
  Ignored dice cannot be selected. Number the remaining dice
  in roll order so that equal outcomes are distinguishable.
- CR 608.2c–d. Announce the choice during resolution. Use the
  selected and unselected values for their respective instructions.
  Neither value is the sum of the roll.
- CR 603.2c, 603.3. The retained rolls trigger normally.
  No triggers go on the stack between the two instructions.

Forge uses distinct ChosenSVar and OtherSVar names for this
branch. Reject collisions, other batch sizes, and combinations
with a table or difference. See `forge_chosen_die.rs`.
