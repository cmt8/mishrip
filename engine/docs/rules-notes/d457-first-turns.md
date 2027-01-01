# D-457 — Entering during a player's first turns

Comprehensive Rules effective November 6, 2026.
[CR 103.8](d451-opening-draw.md),
[CR 500.7](d189-extra-turns.md),
[CR 614.10, 616.1](d441-extra-turn-skips.md),
[CR 614.1c–d, 614.12](614.12-enters-tapped-unless.md)
and [Forge replacement fields](../forge/triggers-statics-replacements-keywords.md).

- Count each player's turns when they actually begin. Include
  the opening turn for the starting player, even when that
  turn has no draw step. Count extra turns for the player
  taking them. A turn skipped before it starts never counts.
- For "your first ... turns", the entering permanent's
  prospective controller must be taking the current turn.
  Their count includes the current turn. Another player's
  turn never qualifies, even if the prospective controller
  has yet to take a turn.
- When this exception holds, the permanent's own replacement
  does nothing. Other effects may still make it enter tapped.

Invented games in `tests/forge_first_turns.rs`.
