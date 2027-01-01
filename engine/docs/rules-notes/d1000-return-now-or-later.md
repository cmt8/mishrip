# D-1000 — Optional return before a delayed return

Comprehensive Rules effective November 6, 2026.
[CR 400.7, 608.2b–d](608-resolution.md),
[CR 111.8, 603.7a–c, 614.6](d589-exile-return.md),
[CR 122.6, 614.12](d999-move-entry-counters.md).

Choose on resolution, after exiling the permanent. No choice if
nothing was exiled or the object is a token that cannot return.
Returning it now and setting up the later trigger are exclusive.
Only the latter waits for the next end step and carries the entry
counters. Neither branch targets the card again. A change of
zones in the meantime makes the delayed ability lose track of it.

Invented games in `tests/forge_return_choice.rs`.
