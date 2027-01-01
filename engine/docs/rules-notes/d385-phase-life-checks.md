# D-385 — Intervening life checks at the beginning of a step

Comprehensive Rules effective November 6, 2026.
[CR 603.2b, 603.3a and 603.4](603-triggered-abilities.md),
[CR 608.2a](608-resolution.md) and
[Forge trigger conditions](../forge/triggers-statics-replacements-keywords.md).

- At the beginning of the indicated step, check the controller's
  life total. Only create the trigger if the comparison holds.
  Reaching a threshold later in the same step does not create a
  missed trigger.
- Check the same player's life again on resolution. Failing that
  check skips the entire effect. An intervening change in life
  that has since been reversed does not matter.
- Preserve inclusive lower and upper bounds, and distinguish an
  exact positive life total from a range. Keep other subjects,
  unbound variables and combined conditions outside this scope.

Invented games in `tests/forge_phase_life.rs`.
