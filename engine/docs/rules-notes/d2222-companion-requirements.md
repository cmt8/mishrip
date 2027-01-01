# D-2222 — Remaining companion requirements

[CR 100.2, 103.2b, 201.2–3, 202.3, 205.2, 604.3, 702.73,
702.139, 709.4, 712.8, 903.5 and 903.11](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Ikoria release notes](https://magic.wizards.com/en/news/feature/ikoria-lair-behemoths-and-commander-2020-edition-release-notes-2020-04-10)
for the deck tests, and [D-1220](d1220-companion-decks.md) for the
current special action and format scope.

- Check the starting deck, including commanders, only when the player
  has registered an outside companion. As elsewhere in this deck
  validator, format ban lists are independent of checking the ability.
  In particular this does not lift the [Commander companion restriction](https://magic.wizards.com/en/news/announcements/commander-banned-and-restricted-february-9-2026).
- A restriction on nonlands ignores every land. Mana value outside the
  stack takes X as zero, combines split halves and uses the front face
  for double-faced cards. For different names check the ordinary names
  of starting cards. A shared card type must occur on every nonland
  simultaneously. Pairwise overlap does not suffice.
- A creature restriction counts changeling everywhere. Each creature
  can satisfy the condition with a different subtype. Additional types
  do not matter. An anthem for other creatures matching any listed
  subtype affects each once and excludes its source even if that
  source gains an additional matching type.
