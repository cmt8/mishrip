# D-1238 — A permanent chosen from everyone's milled cards

Comprehensive Rules effective November 6, 2026.
See [CR 110.2a, 608.2d, 701.17c](d949-milled-entry.md),
[CR 202.3 and 702.139](d1220-companion-decks.md) and the
[Ikoria release notes](https://magic.wizards.com/en/news/feature/ikoria-lair-behemoths-and-commander-2020-edition-release-notes-2020-04-10)
for the mill and mana value rulings.

- Each player mills as many of the requested cards as possible.
  After the mill, choose one eligible card from the combined group,
  including cards put into face-up exile by a replacement. Check
  mana value and card type where the card arrived. Zero is even.
- The choice is mandatory when possible. Apply entry prohibitions
  first. The ability controller chooses and controls the permanent,
  even when its owner is an opponent. Its owner does not change.
- The companion deck restriction is separate. Registering it checks
  the starting deck, including the commanders. Entry imposes no
  restriction on the opponent's deck or other cards milled.

Invented games in `tests/forge_each_milled_entry.rs`.
