# D-937 Two cascade instances on qualifying casts

See [CR 105.2c, 202.3, 601.2i, 603.2, 611.3, 702.85 and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[D-171](d171-cascade.md) and [D-767](d767-cascade-grants.md).

- Determine color and mana value on the stack, including the
  chosen value of X. Check both the caster and the origin.
  A direct spell copy was not cast. A cast from exile or
  the command zone was not from the caster's hand.
- Each instance of cascade triggers separately. Another printed
  or granted instance adds another trigger. An earlier trigger
  can cast a spell that resolves before the next instance.
- The abilities already on the stack survive the granting
  permanent leaving or the original spell being countered.
  Resolve each with the mana value of the spell that supplied it.
