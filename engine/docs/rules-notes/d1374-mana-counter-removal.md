# D-1374 — Removing counters after producing mana

[CR 117.1d, 118.3, 122.1, 601.2g–h, 605.1a, 605.3b, 608.2c, 609.3, 701.27, 712.11a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [D-535](d535-last-counter-mana.md).

- A nontargeted tap ability granting mana remains a mana ability
  with a subsequent counter-removal instruction. Resolve it
  immediately, adding mana first and then removing as many of the
  stated counters as possible from the original source.
- Removing counters this way is an effect. The ability remains
  available at zero and still supplies its mana.
- During casting or activation, finish the mana ability before
  paying an outer cost. A counter removed by that ability cannot
  also pay that outer cost. The planner must reserve accordingly.
- A permanent entering transformed with counters receives them
  on the entering object. Once the stated counter count reaches
  zero, evaluate any separate transformation activation with
  its own tap and timing restrictions.
