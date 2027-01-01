# D-384 — Additional triggers for spell casts, copies and spell sources

Comprehensive Rules effective November 6, 2026.
[CR 603.2c–d and 603.3](603-triggered-abilities.md),
[CR 601.2i](601-casting-602-activating-605-mana.md),
[CR 707.10](707-spell-copies.md),
[CR 603.2d in D-073](614-doublers-603.2d-additional-triggers.md),
[stack sources](d341-spell-cast-this.md) and
[Forge Panharmonicon](../forge/triggers-statics-replacements-keywords.md).

- Separate the **cause** of the event from the **source** of
  each triggered ability. When a player casts or copies a spell
  of a specified type, a static ability can add an occurrence
  of a qualifying permanent's triggered ability. Check the
  caster or copier and the trigger source's controller separately.
- Copying a spell on the stack is a copy event only. Casting a
  spell is a single event even when a trigger can watch either.
  Copying a triggered or activated ability is neither. A trigger
  on becoming a target watches a different event.
- A spell's own cast ability triggers from the stack. Require
  explicit coverage of that zone before adding an occurrence.
  A permanent already on the battlefield can add a trigger for
  another permanent or a spell. The static ability of the spell
  being cast does not yet function on the battlefield.
- Each applicable effect adds one occurrence. They do not
  recursively multiply one another. Apply any once-per-turn
  limit first. Exclude delayed and reflexive triggers. Order and
  resolve occurrences independently, with the same event facts.

Invented games in `tests/forge_additional_spell_triggers.rs`.
