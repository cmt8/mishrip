# D-1219. Exile a card, modify the source and play the card

[CR 113.7a, 202.3, 400.7, 603.3a, 608.2c, 608.2h, 611.2a,
613.4c, 903.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- A static ability can grant a commander an upkeep trigger by
  ownership. Its controller when it triggers controls the ability.
  The ability on the stack is independent of both permanents.
- Follow instructions in order. Exiling one card sets up a reference
  to the new card in exile. Reading its mana value for a temporary
  power or toughness bonus does not change that reference. Fix the
  bonus on resolution even if the player later plays the card.
- If the source is gone, still exile the card and offer the play
  permission. Without an exiled card there is no value to add and
  no card to play. The permission observes normal timing, costs
  and land limits and expires this turn.
