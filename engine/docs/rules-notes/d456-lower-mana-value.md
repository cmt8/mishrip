# D-456 — Target a card with lower mana value than a departed permanent

Comprehensive Rules effective November 6, 2026.
[CR 202.3](d190-mana-value-filters.md),
[CR 603.3d, 603.6c and 603.10a](d112-zone-change-triggers.md),
[CR 608.2b and 608.2h](608-resolution.md),
[CR 115.7](d163-one-graveyard.md) and
[Forge zone-change triggers](../forge/triggers-statics-replacements-keywords.md).

- Each permanent put into a graveyard from the battlefield
  can produce a separate trigger. Use the mana value of that
  particular permanent just before the event, even if it was
  a copy. A permanent entering the graveyard as a different
  object does not change that last known value.
- Choose the graveyard card as the trigger goes on the stack.
  Its owner, card type and current mana value must satisfy
  the target restriction. A tie fails. Nothing has a mana
  value below zero.
- Reuse the same comparison for retargeting and resolution,
  including a copy of the triggered ability. A target that
  leaves and returns is a new object. If the sole target is
  illegal on resolution, do nothing.

Invented games in `tests/forge_lower_mana_value.rs`.
