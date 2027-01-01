# D-1118 — Find a pair with distinct names for an opponent to divide

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
101.2, 115.10, 118.12, 201.2, 603.5, 608.2c–d, 701.20, 701.23,
701.24, 709.4, 712.8. See [Kaldheim release notes, Burning-Rune Demon](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22),
[D-621](d621-divide-search.md) and [D-1117](d1117-name-exclusion.md).

* The search is optional at resolution. Declining or being unable to
  search means no reveal, movement or shuffle. A search that finds no
  cards still causes a shuffle.
* CR 701.23b permits failing to find in a hidden zone. We interpret
  the explicit “exactly two” and “different names” together as requiring
  a qualifying pair. A player can find two or none. The release notes
  confirm the front face rule and the optional shuffle, without an
  explicit ruling on partial finds. Do not offer a first card unless a
  legal second card exists. Preserve the private decision even for an
  empty pool and limit visibility to the player choosing in the search.
* Reveal the pair before the ability controller chooses an opponent.
  There is no target, so hexproof is immaterial. The opponent sees
  only this pair and picks one. Move the chosen card to hand and
  the other to the graveyard together before shuffling.

Invented games in `tests/forge_divide_pair.rs`.
