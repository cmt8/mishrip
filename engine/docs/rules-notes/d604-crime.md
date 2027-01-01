# D-604 — Committing a crime

Comprehensive Rules effective November 6, 2026.
[CR 700.13](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 601.2c,i, 602.2b](601-casting-602-activating-605-mana.md),
[CR 603.3d](603-triggered-abilities.md),
[CR 707.10](707-copies.md) and
[Outlaws of Thunder Junction release notes](https://magic.wizards.com/en/news/feature/outlaws-of-thunder-junction-release-notes).

- Check the initial targets as chosen. Qualifying targets are
  opponents, their permanents or stack objects, and cards in
  their graveyards. Use the controller of a permanent, spell
  or ability and the owner of a card in a graveyard.
- Capture one yes-or-no result for all the targets of that
  announcement. Multiple qualifying targets, even in different
  modes or belonging to different opponents, count once.
- Detect the event when casting or activating is complete, or
  after a triggered ability is put onto the stack. Use the same
  timing as cast triggers. Do not wait for resolution. The
  spell or ability can later be countered or lose every target.
- Changing targets never creates or cancels a crime. Putting
  a copy on the stack without casting or activating it does
  not qualify, even when the copy gets new targets.

Invented games in `tests/forge_crime.rs`.
