# D-594 — The creature a delayed damage trigger watches

Comprehensive Rules effective November 6, 2026.
[CR 603.7a–d, 514.2](d106-reflexive-and-lasting-triggers.md),
[CR 510, 702.4](506-511-combat-keywords.md),
[CR 120, 603](d121-damage.md).

- A spell can identify one permanent when it resolves and
  watch that same object deal combat damage this turn. A later
  control change leaves the delayed ability's controller intact.
  A new object after a zone change is outside its scope.
- The spell creates a delayed triggered ability. It gives no
  ability to the creature and causes no damage itself. A hit to
  a player or planeswalker qualifies. Damage to a blocker and
  noncombat damage do not.
- Each separate damage step can trigger the ability, using
  the actual amount dealt in that step. It expires at cleanup.

Invented games in `tests/forge_remembered_dealer.rs`.
