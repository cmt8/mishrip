# D-1001 — Granting suspend to a card exiled by an effect

Comprehensive Rules effective November 6, 2026.
[CR 701.6a, 614.15](d279-counter-destinations.md),
[CR 702.62a–d, 603.4, 400.7](d210-suspend.md),
[CR 611.2c, 613.1f](613-layers.md).

- Changing a countered spell's destination does not bypass a
  prohibition on countering it. Counter the spell first. Only
  the actual move to exile carries the time counters and allows
  the grant. A copy of a spell is not a card (CR 707.10).
- Check the card in exile, not the old spell or permanent. Grant
  suspend only if absent. The grant belongs to the new object
  and does not give a cost or a special action in hand.
- Use the card owner's upkeep and the separate trigger when the
  last counter is removed. The latter may be declined. A land
  can be played on its owner’s turn if a land play is left. A creature
  spell cast this way gains haste until control changes.

Invented games in `tests/forge_granted_suspend.rs`.
