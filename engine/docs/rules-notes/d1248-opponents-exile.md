# D-1248. Return one creature another player exiled

[CR 101.4, 113.7a, 122.6, 400.7, 603.4, 607.2a, 608.2c–d, 701.21a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026) and the
[Edge of Eternities release notes](https://magic.wizards.com/en/news/feature/edge-of-eternities-release-notes).
See also [D-977](d977-linked-departure.md).

- The death trigger looks back. Each opponent who can choose a
  creature they control does so in APNAP order. Then all of the
  selected creatures are exiled together. These choices do not target.
- The source's other printed ability sees only the cards exiled
  by the linked ability of that particular permanent. Count neither
  exiled tokens nor cards that have since moved.
- The end-step check asks whether at least one player controls
  no creatures. Check at the start of the step and on resolution.
  The qualifying player need not be the same both times.
- Sacrifice the source if possible. The following instruction does
  not depend on success. Choose one eligible creature card on
  resolution and put it onto the battlefield under the ability
  controller's control. Additional counters are part of entry.

Invented cases in `tests/forge_opponents_exile.rs`.
