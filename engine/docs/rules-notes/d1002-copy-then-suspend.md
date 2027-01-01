# D-1002 — Copy a triggering spell before exiling it with suspend

Comprehensive Rules effective November 6, 2026.
[CR 707.10, 707.10c, 707.10f](707-spell-copies.md),
[CR 608.2c, 608.2h](608-resolution.md),
[CR 702.62a, 400.7](d1001-granted-suspend.md).

- Copy the spell and its choices without casting the copy.
  New targets require explicit permission. A permanent spell
  copy resolves as a token.
- A spell that left the stack in response still supplies its
  last known information for the copy. The later exile
  instruction requires the same spell still on the stack.
  Exiling it does not counter it.
- Grant suspend only to that card's new object in exile.

Invented games in `tests/forge_copy_then_suspend.rs`.
