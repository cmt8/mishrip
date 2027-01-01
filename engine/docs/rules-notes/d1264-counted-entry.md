# D-1264. Entry counters counted as a cast trigger resolves

See [D-1263](d1263-delayed-entry.md) and
[CR 109.5, 205.3, 601.2i, 608.2h, 611.2d, 614.12 and 702.73a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- For the first spell of a kind each turn, count previous casts,
  including countered spells, by their characteristics when cast.
- The trigger creates a replacement effect with a variable number
  of additional counters. Evaluate the count when the trigger resolves.
  Later changes in control or creature types cannot update that number.
- Count controlled permanents matching any listed creature type.
  A permanent with both types counts only once. Changeling qualifies.
  With none, there is no addition to the entry event.
