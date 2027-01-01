# D-591 — Count the opponents who actually drew

Comprehensive Rules effective November 6, 2026.
[CR 121.2, 121.2c, 608.2h](d113-each-player-draws.md),
[CR 614.6](d313-draw-replacements.md),
[CR 101.2, 121.4](d438-draw-limits.md)
and [2022 release notes](https://magic.wizards.com/en/news/feature/commander-legends-battle-baldurs-gate-release-notes-2022-06-01).

- The opponents draw in active-player order. Complete the draws
  and any replacements before determining the controller's count.
- Count a player once if they drew at least one card during the
  instruction. A draw replaced by several draws still qualifies
  only once. A skipped draw, an empty library, or a replacement
  that draws no card does not qualify.
- Prior draws during that turn are immaterial. Snapshot only the
  public draw counters, never card identities or hidden zones.
  Each subsequent draw uses its normal replacements and limits.
  State-based actions wait until the resolution finishes.

Invented games in `tests/forge_drawers.rs`.
