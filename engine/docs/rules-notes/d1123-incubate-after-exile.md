# D-1123 — Counting permanents exiled before incubation

[CR 608.2c, 614.6, 701.53, 704.4, 704.5d and 713.8e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [March of the Machine release notes, Sunfall](https://magic.wizards.com/en/news/feature/march-of-the-machine-release-notes)
and [D-219](d219-incubate.md).

* Count permanents this instruction actually exiled. Use the objects
  that left the battlefield. A creature token counts even though it
  will cease to exist in the next state-based check. An animated
  permanent counts even if its card in exile is not a creature.
* A melded permanent leaving contributes one permanent, despite
  producing two cards in exile. A prior unrelated exile or a move
  replaced with a different destination contributes nothing.
* Incubating zero still creates the token with its transform ability.
  Apply token and counter replacements to the resulting incubation.

Tests in `forge_incubate` exercise the zero case, simultaneous moves,
copies, ordinary tokens, meld and replacements.
