# D-243 — Spells cast last turn

Rules effective November 6, 2026. The linked local notes contain the
rule extracts. See also the [Shadows over Innistrad release notes,
Werewolves](https://magic.wizards.com/en/news/feature/shadows-over-innistrad-release-notes-2016-03-30)
and [Forge trigger fields](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_werewolf.rs`.

- [CR 603.2b, 603.4](603-triggered-abilities.md). At the beginning
  of each upkeep, the original Werewolf conditions are intervening
  ifs, rechecked on resolution. The history is for the entire previous
  turn even if this permanent was absent then. An extra turn counts as
  a turn in play order ([CR 500.7](d189-extra-turns.md)).
- The front condition requires no player to have cast a spell. The
  reverse requires at least two spells by a single player. One each
  by two players satisfies neither. Include nonactive players and
  [players who have left the game, CR 800.4i](800.4-leaving-the-game.md).
- [CR 601.2i](d123-cast-targets.md) and [CR 707.10](707-spell-copies.md).
  Count completed casts, including a spell that was later countered.
  A copy put directly on the stack has no cast event.
- [CR 701.27c,d,g](701.27-transform.md). Transforming keeps the same
  object and honors any intervening transformation since that ability
  was stacked. A single-faced copy cannot transform.
- The separate day and night rule [CR 502.2, 732.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  uses only the previous active player's spell count. Keep both
  values before clearing the cast records of the preceding turn.
