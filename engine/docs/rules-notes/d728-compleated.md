# D-728 — Compleated

Read [CR 702.150a, 306.5b, 614.12, 616.1, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the Phyrexian mana notes](d139-phyrexian-mana.md)
and [the Phyrexia release notes](https://magic.wizards.com/en/news/feature/phyrexia-all-will-be-one-release-notes).

* Count only the two-life choices for Phyrexian mana symbols while
  casting this spell. Ordinary additional costs and permissions to
  pay life for other mana do not count. Mana value stays unchanged.
* A copy of a spell put directly on the stack was never cast.
  An object entering by another means has no such payment either.
* The intrinsic loyalty replacement adds the printed loyalty. Once
  the entry event includes positive loyalty counters, compleated
  can reduce the number by two per qualifying symbol. Apply once
  to that event. A counter multiplier can apply before or after this
  reduction at the entering permanent controller's choice. Stop at
  zero and leave other counters unchanged.
* Check the entering permanent's prospective abilities. Subsequent
  additions of loyalty counters do not revisit the cast.

Forge CardFactoryUtil maps Compleated to the PhySpent amount.
ReplaceMoved checks for positive loyalty counters on entry.
