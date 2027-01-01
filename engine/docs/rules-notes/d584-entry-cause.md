# D-584 — An entry caused by a different ability

Comprehensive Rules effective November 6, 2026.
[CR 603.2, 603.4, 603.6a](603-triggered-abilities.md),
[CR 400.7, 608.2h](608.2h-its-controller-that-player.md),
[CR 202.3](d190-mana-value-filters.md),
[CR 707.10–10b](707-copies.md)
and [Forge ChangesZone](../forge/triggers-statics-replacements-keywords.md).

- For a new permanent entering under your control, compare the
  **cause of this entry** to the triggered ability on the permanent
  watching the event. Its source object and the particular ability
  of that object must both match. A second permanent with identical
  text or another ability on the same permanent is independent.
- The cause of an entry is a fact of that event. If it was caused
  by this ability, nothing triggers. If it was caused by a different
  ability, that remains true on resolution. Removing the source does
  not change the cause of a past entry.
- Use the same source and ability for multiple resolutions, including
  copies on the stack. This follows Forge's NotThisAbility comparison
  against the root ability's trigger (TriggerChangesZone.performTest)
  and the source identity of CR 707.10b.
- Evaluate the entering permanent's mana value when looking for a
  matching card in hand. Use its last known characteristics if it
  has left. Zero allows a zero-value permanent, including a land.
  A hidden-zone choice may be declined. Only the player making the
  choice sees the matches. Putting a land onto the battlefield this
  way does not consume a land play.

Invented games in `tests/forge_entry_cause.rs`.
