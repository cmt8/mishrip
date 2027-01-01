# D-449 — An entrance trigger acting on its own source

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.4, 603.5 and 603.6a](603-triggered-abilities.md),
[CR 608.2 and 609.3](608-resolution.md),
[CR 400.7](d175-cast-zones.md) and
[Forge trigger conditions](../forge/triggers-statics-replacements-keywords.md).

- A printed battlefield entrance trigger checks the objects
  after the event, including its own source. A plain test
  that the source is present on the battlefield adds no
  condition to this event.
- Where the instruction is solely to untap that permanent,
  put counters on it or also give it evasion, the permanent
  must still be the original object. A zone change makes it
  a new object. Losing control alone does not.
- CR 108.1. For a [reviewed input](d250-reviewed-imports.md)
  specifying an unconditional self alternative in the current
  wording, check the source even when it lacks the other type.
  If both alternatives match, trigger only once.
- Keep true intervening conditions distinct from this
  redundant script qualifier. No other zone, count, subject
  or instruction is inferred from a bare source check.

Invented games in `tests/forge_entrant_source.rs`.
