# Dividing damage at a threshold (D-733)

- [CR 107.3a, 601.2b–d and 608.2b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  Announce X, choose the recipients, then assign the damage. Even the
  smallest assigned share must be positive. Up to two permits no
  recipients and X of zero permits only that option.
- The [Zendikar Rising release notes](https://magic.wizards.com/en/news/feature/zendikar-rising-release-notes-2020-09-10)
  confirm that crossing the threshold doubles the total *before*
  dividing. An odd share is legal. Losing a target loses its share.
- Forge's `DamageDealEffect` reads the assigned amounts for individual
  targets. The paired `NumDmg` and `DividedAsYouChoose` must refer to the
  same comparison on X, with X below the threshold and twice X otherwise.
  [D-174](d174-division.md) already records and copies the announced
  shares, so no new resolution-time choice is needed.
