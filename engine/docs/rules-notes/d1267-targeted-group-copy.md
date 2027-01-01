# D-1267. Other creatures copy one target

See [D-1055](d1055-matching-copies.md),
[copy rules](707-copies.md) and
[CR 115.1, 205.4, 608.2b–c, 611.2c, 707.2–4 and 707.9b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- Choose the target when casting or activating. Recheck it before
  resolution. It can be the target of a previous instruction of
  the same ability. No other creature becomes a target.
- When applying the copy instruction, determine the matching
  battlefield creatures and exclude the targeted object. Earlier
  instructions may have changed the battlefield.
- Take copiable values once. A counter on the target stays there.
  If the exception removes legendary, each resulting copy lacks
  that supertype as part of its own copiable values. The chosen
  original is unaffected. End the temporary copy effect at cleanup.
