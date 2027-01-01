# D-606 — A creature is exiled from the battlefield

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.6c, 603.10a](603-triggered-abilities.md),
[CR 400.7, 608.2h](d343-departure-cards.md),
[CR 614.6](d598-without-dying.md),
[Forge Exiled](../forge/triggers-statics-replacements-keywords.md).

- Moving from the battlefield to exile is a departure. Check
  type and the presence of the source immediately beforehand.
  Each exiled creature in a group supplies a separate trigger,
  including tokens and the source itself unless excluded.
- Use the actual destination after replacements. A creature
  exiled in place of dying qualifies. Moving from a graveyard
  to exile does not. A later return cannot undo the event.
- If an instruction needs that creature's power, use its last
  known power on the battlefield. A returned permanent is a
  different object, with its own base values and counters.

Invented games in `tests/forge_exiled_creature.rs`.
