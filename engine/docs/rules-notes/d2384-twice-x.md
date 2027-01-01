# D-2384. A private look or a counter with twice-X payment

- [CR 107.3a, 107.3i, 601.2b–c, 700.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  Choose one mode and one X while casting. Only the counter mode
  requires a target. The same X controls both occurrences in a
  twice-X payment. Preserve its mana symbol in the payment plan.
- CR 118.5, 118.12a, 608.2b, 608.2g, 701.5. The target spell's
  controller can pay the entire amount as the counter resolves,
  including zero. A player may decline even when the amount is zero.
  An illegal sole target prevents resolution and the payment offer.
- CR 401.2, 608.2c, 609.3. The caster alone sees the top X cards
  or all that remain. Take up to the specified count without
  revealing them. Put the others on the bottom in random order.
- Forge DigEffect at 3d5c95bc, lines 369–398, uses LibraryPosition
  for the first destination only when that destination is a deck.
  A zero position with an explicit hand destination has no effect
  on that move or on the separate position of the remaining cards.
