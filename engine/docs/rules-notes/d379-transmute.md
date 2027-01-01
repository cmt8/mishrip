# D-379 — Transmute

[CR 202.3, 602.1–2, 701.23b, 702.53](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[casting and activation](601-casting-602-activating-605-mana.md).

- The card in hand supplies a sorcery-speed activated ability. Discard
  it as a cost. Countering the ability does not undo that payment.
  No spell is cast. Discarding to activate this ability is not cycling.
- Match the mana value of the discarded card, independent of the cost
  paid to activate it. The supported printed abilities use the card's
  own front-face mana cost in hand. A card without a mana cost has
  mana value zero. A split half with a separate activated ability is
  already rejected by the importer.
- Search for at most one matching card. Reveal a found card, move it
  to hand and shuffle. The controller may fail to find even if a match
  exists. Use the standard library search so restrictions, search
  replacements, visibility and shuffling follow the same path.
