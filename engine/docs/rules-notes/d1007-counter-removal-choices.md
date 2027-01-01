# D-1007 — Remove one counter from each of any number of permanents

Read [CR 122 and 608](d150-remove-counters.md),
[CR 715](715-sagas.md), [counter removal results](d984-counter-removal-results.md)
and [Forge RemoveCounter](../forge/effects.md).

- CR 115.10, 608.2c–d (2026-11-06). “Each of any number” lets
  the controller choose a subset, including none, while resolving.
  This is not targeting. Determine which permanents qualify then,
  including control and whether a counter can be removed.
- CR 608.2f,h, 609.3. Remove one of the stated kind per chosen
  permanent simultaneously, then count the removals that happened.
  No counter on a different permanent or of another kind contributes.
  With zero removals the next instruction still reads that zero.
- CR 715.2b. A Saga's chapter ability triggers on a lore counter
  being put on it. Removing a counter does not trigger a chapter.
  A later addition can reach that chapter again.
