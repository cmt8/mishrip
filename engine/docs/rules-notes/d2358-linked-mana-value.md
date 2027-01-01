# D-2358 — A Saga that remembers the mana value of an exiled card

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Assassin's Creed release notes, The Aesir Escape Valhalla](https://magic.wizards.com/en/news/feature/assassins-creed-release-notes).

- CR 715.2, 115.1d, 608.2d. The first chapter makes a mandatory choice
  of a permanent card in the controller's graveyard during resolution.
  There is no target. If the graveyard has no eligible card, nothing
  is exiled and no life is gained.
- CR 202.3, 107.3g, 608.2h. Read the mana value of the chosen card in
  exile. Treat X in its mana cost as zero. That chapter's life gain
  refers to its own exile, including when another copy of the chapter
  has resolved independently.
- CR 607.2a, 607.3, 608.2b. The later chapter checks its creature
  target again on resolution and uses the sum of mana values of
  cards still in exile from the first chapter of this Saga. It counts
  all linked cards if the original ability was copied.
- CR 113.7a, 400.7, 607.2a, 715.4. The final chapter simultaneously
  returns the Saga and all surviving linked cards to their respective
  owners' hands. An old trigger still finds its linked cards after
  its source leaves. A newly returned Saga is a different object.
  If the source is still present after the final chapter leaves the
  stack the normal Saga state-based action applies.
