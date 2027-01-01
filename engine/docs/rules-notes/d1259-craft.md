# D-1259. Craft with a fixed number of like materials

[CR 702.167a–c, 602.2, 601.2f–h, 400.7j, 707.10, 712.8, 712.11a,
111.8 and 903.9a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See also [exile payments](d1246-token-exile-cost.md).

- Craft is a sorcery-speed activated ability of a permanent. Its price
  includes the printed cost, exiling that permanent, and exiling the
  specified materials. A simple type or subtype can describe permanents
  the activating player controls and cards in their graveyard, mixed
  freely. The source and each material must be distinct. Paying with a
  token or a permanent owned by another player is legal.
- Mana abilities resolve before the material choice. Tapping a material
  for mana is legal. Sacrificing one for mana may supply a matching card
  in the graveyard. Do not rely on a token, a card going to an opponent's
  graveyard, or a move that could be redirected.
- The ability tracks the new exile object of its source. On resolution it
  returns that card transformed under its owner's control. It cannot
  return a token or a card without a transformable back face. A commander
  moved to the command zone first, or a card that left and reentered
  exile, is a different object. A copy uses the same payment, so the
  first resolving copy can return the card only once. Countering the
  activation never refunds the exiled cards.
- Back-face references to exiled materials need their own links under
  702.167c. They are outside this first group, as are variable or mixed
  material descriptions.
