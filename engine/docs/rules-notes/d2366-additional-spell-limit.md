# D-2366 — Limit further casts from resolution onward

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Throne of Eldraine release notes, Irencrag Feat](https://magic.wizards.com/en/news/feature/throne-eldraine-release-notes-2019-09-20)
and [Forge checks](../forge/script-format.md).

- CR 608.2c, 611.2a, 611.2d. When the effect starts, record how many
  spells its controller has already cast this turn, including its source
  if cast. Count subsequent casts only. The rule ends during cleanup
  (CR 514.2). Another resolution starts its own independent count.
- CR 101.2, 601.2i, 601.3. The effect is a restriction. Combine it
  with any existing limits. It does not give permission to cast a
  spell. Once reached it prevents further casting, even during another
  spell's resolution or after a spell gets countered.
- CR 707.10, 707.12, 305.1, 602.2. Copying a spell onto the stack
  doesn't use a cast. Casting a copy of a card does. Lands and
  activated abilities remain available subject to their usual rules.
- Use the existing record of completed casts to implement the Forge
  command-zone rule. Its static watcher records each spell cast by
  that player from then on. The condition tests the number of those
  records against its threshold (default GE1).
