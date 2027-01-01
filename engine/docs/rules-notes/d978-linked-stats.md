# D-978. Count linked cards for a creature's power and toughness

[CR 109.4, 115.3, 208.3, 400.7, 602.2b, 604.3, 607.2a, 608.2b, 613.4a, 702.122](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- Cards in a graveyard do not have controllers. In a graveyard
  target group constrained to a single graveyard, choosing a card
  limits further targets to cards with the same owner. Choose
  distinct cards, including none when the minimum is zero.
- Recheck legality when the ability resolves. The linked ability
  counts cards still in exile from all activations of the paired
  ability of this object. Do not count a card that left and returned.
- Apply the characteristic-defining ability in layer 7a. A Vehicle
  on the battlefield has no power or toughness while it is not a
  creature. Becoming a creature reveals the current values. In
  another zone a new object has no links. A copy begins with none.
