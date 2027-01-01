# D-597 — Destroy the creature that dealt damage to you

Comprehensive Rules effective November 6, 2026.
[CR 120.4, 120.9, 603.2c, 608.2h](d121-damage.md),
[CR 400.7, 701.8, 702.12](d544-destroyed-values.md),
[regeneration](701-regenerate.md).

- Damage to the controller by a creature gives a trigger for
  each such creature. The amount can be combat or noncombat
  damage. Damage prevented entirely gives no trigger.
- Identify the creature from the damage event. A creature that
  left before dealing damage is judged by its last known
  characteristics. The trigger still happens. Its instruction
  cannot touch the card in another zone or a later object.
- Destroy the same permanent at resolution, even if its control
  or type changed. The instruction has no target. Indestructible,
  regeneration and other normal destruction rules still apply.

Invented games in `tests/forge_destroy_dealer.rs`.
