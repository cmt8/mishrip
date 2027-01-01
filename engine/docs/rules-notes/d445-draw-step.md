# D-445 — Skipping a controller's draw step

Comprehensive Rules effective November 6, 2026.
[CR 614.10–10b, 616.1](614-616-replacement-prevention.md),
[CR 603.2b](603-triggered-abilities.md),
[CR 504.1](d195-draws-and-hand-counts.md) and
[Forge replacements](../forge/triggers-statics-replacements-keywords.md).

- "Skip your draw step" replaces the step before it starts.
  The instruction affects the current controller of the
  permanent on the battlefield. If there are several possible
  replacements, the active player chooses which to apply.
- A skipped step has no beginning, turn-based draw, priority
  or end. No ability triggers for that step. Actions tied to
  the next such step continue waiting.
- Other instructions can still draw cards. Entering during
  a draw step is too late to skip the step already in progress.
  Any regular skip of the first draw step in a two-player game
  remains part of the existing turn schedule.

Invented games in `tests/forge_draw_step_skip.rs`.
