# D-2223 — Damage from a source with odd mana value

[CR 120.4, 202.3e, 510.1, 608.2h and 614.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Ikoria release notes](https://magic.wizards.com/en/news/feature/ikoria-lair-behemoths-and-commander-2020-edition-release-notes-2020-04-10)
for Obosh.

- Check the controller and mana value of the source of the proposed
  damage. A departing source can supply last known characteristics.
  X contributes its announced value on the stack and zero elsewhere.
  A mana value of zero is even.
- Modify the damage that would be dealt after combat assignment, for
  both players and permanents. Use the existing replacement handling
  for interactions with other effects modifying the same damage.
- Restrict this translation to the source filter on damage. A filter
  for a proposed spell during casting calls for separate treatment of X.
