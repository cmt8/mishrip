# D-451 — Skip the ordinary opening draw step in a two-player game

Comprehensive Rules effective November 6, 2026.
[CR 103.8a and 103.8c](../decisions.md#d-004-formats-are-configuration-from-day-one-m0--spec-change),
[CR 500.6, 500.8–12, 502–504](d194-extra-phases.md),
[CR 603.2b](603-triggered-abilities.md),
[CR 614.7 and 614.10](614-616-replacement-prevention.md)
and [printed draw-step skips](d445-draw-step.md).

- CR 103.8a. “In a two-player game, the player who plays
  first skips the draw step of their first turn.” No player
  receives priority in that step. A beginning-of-draw-step
  ability cannot trigger. An instruction to draw a card at
  another time is unaffected.
- The rule changes the ordinary turn schedule. A printed
  replacement watching the beginning of an already skipped
  step has no event to replace. Competing printed skips
  do not present a choice for that absent step.
- Keep the draw step in an added beginning phase. Preserve
  normal draws in later turns and on multiplayer opening
  turns with three or more players under CR 103.8c.
- An absent active player in a continuing multiplayer game
  performs no turn-based draw under CR 800.4j. The step
  itself can still begin.

See `tests/rules_m0.rs`, `tests/forge_draw_step_skip.rs`
and `tests/forge_extra_phases.rs`.
