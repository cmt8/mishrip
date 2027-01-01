# D-1212. Shuffle before exiling a card with a play permission

[CR 118.9a, 305.2, 400.7, 406.3, 608.2c, 611.2a,
701.24a, 702.40a and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- Each instance of a spell resolves independently. Shuffle that
  player's library before identifying its top card. Exile the card
  face up if one exists.
- Storm counts earlier casts, not earlier copies put on the stack.
  A copy can resolve before the original. Each creates its own
  permission for the card it exiled.
- An until-end-of-turn permission does not instruct an immediate
  play. Observe timing rules, land-play limits and other costs.
  Casting without paying the mana cost is an alternative cost.
- If a card leaves exile, its new object is outside that permission.
  A card still exiled at the end of the turn stays there.
