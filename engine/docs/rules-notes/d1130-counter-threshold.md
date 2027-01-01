# D-1130 State triggers for a positive counter threshold

[CR 603.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 603.2–4](603-triggered-abilities.md),
[CR 608.2c](608-resolution.md),
[prior state checks](d612-no-counters.md),
[Forge Always](../forge/triggers-statics-replacements-keywords.md).

- Trigger as soon as the source has enough counters of the given
  kind. This includes arriving with that many, skipping past the
  threshold, or meeting it during another resolving ability.
- Track the trigger by source object and ability. Once it triggers,
  suppress duplicates until it leaves the stack. If it is countered
  and the state persists, trigger again. A later change in count
  does not undo the first trigger.
- Resolve the instructions in order. A win uses the normal game
  outcome rules. Sacrifice followed by an unconditional loss of life
  still affects each opponent if the permanent has left the battlefield
  and cannot be sacrificed. An explicit “if you do” would need
  a separate condition.

Invented games in `tests/forge_counter_threshold.rs`.
