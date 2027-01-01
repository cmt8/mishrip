# D-614 — Delayed damage for the cards still in exile

Comprehensive Rules effective November 6, 2026.
[CR 603.7b–e, 400.7](603-delayed.md),
[CR 608.2h](608-resolution.md),
[CR 120](d121-damage.md),
[Forge Dig, DelayedTrigger, DamageAll](../forge/effects.md).

- Remember the individual exiled objects when the delayed
  trigger is created. Its source and controller remain fixed,
  including if the permanent leaves before the next end step.
- The play permission ends at that step's beginning. The delayed
  ability triggers separately, once, and can be answered normally.
  A card that has left and returned has a new identity.
- At resolution count only those exact cards still in exile.
  Unrelated cards in exile never count. Damage to all opponents
  is simultaneous. A zero count leaves a trigger but deals no
  damage.

Invented games in the harness test forge_still_exiled.rs.
