# D-740 — Each player exiles down to a nonland card

Comprehensive Rules effective November 6, 2026.
[CR 400.7, 601.2, 608.2g](d473-counter-and-cast.md),
[CR 601.3e, 702.85](d171-cascade.md),
[CR 701.27](d226-transform-choices.md),
[March of the Machine release notes](https://magic.wizards.com/en/news/feature/march-of-the-machine-release-notes),
[Forge DigUntil and Play](../forge/effects.md).

- Exile the top card, then check the card in exile. For each
  player, stop at the first nonland even if no spell could be
  cast from it. An empty library supplies no more cards. Exiling
  is neither revealing in the library nor drawing.
- Offer only the actual nonland cards exiled this way. Let the
  ability's controller cast any number of the spells in any
  order, or stop at any point. A spell cast earlier may be a
  target of a later one. No spell resolves during this process.
- Check permission for a face independently. The alternative
  cost does not pay additional costs. An unspent X in the
  mana cost is zero. Leave all uncast cards in exile.
- Transforming the source does not change the source's identity
  or repeat the entry trigger. Combat damage dealt to a player
  can count for that player's poison trigger on the other face.

Invented games in the harness test forge_exile_nonlands.rs.
