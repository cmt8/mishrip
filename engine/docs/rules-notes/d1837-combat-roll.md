# D-1837 Compare the die result to combat damage with a named exception

[CR 120.9, 510.2, 608.2h, 701.10e and 706.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-181](d181-roll-dice.md) cover the comparison.

* One combat damage batch gives one trigger for the equipped source.
  Use the damage actually dealt and the identity of that dealer. Damage
  prevented entirely does not trigger the roll.
* The final die result must be strictly greater than the damage, or
  exactly equal to the named number. Forge caps the damage threshold
  one below that number. This works for an unmodified die, but the
  explicit equality also handles a result increased above that number.
* Apply ordinary counter doubling to the original dealer on resolution.
  An absent dealer cannot receive counters. Reject incompatible result
  bindings, caps, groupings, sources and comparisons.
