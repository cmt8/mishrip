# D-762 — Counters on this permanent or cards in hand

Comprehensive Rules effective November 6, 2026.
[CR 122.1–2](122-counters.md),
[CR 603.4, 608.2c,h](d309-variable-conditions.md),
[CR 104.1, 104.2b](d193-game-end.md),
[Forge numeric comparisons](../forge/script-format.md).

- A check on the win instruction is made when that instruction
  resolves. The trigger goes on the stack even if neither
  threshold has been reached. Another trigger can increase the
  counter count or hand size before it resolves.
- Count individual counters of every kind on the source, using
  its last known information if it left. The new object in its
  destination is a different object.
- The alternative uses the current number of cards in the
  controller's hand. The two counts are never added. Meeting
  either threshold is sufficient. Meeting both wins only once.

Invented games in the harness test forge_counter_or_hand.rs.
