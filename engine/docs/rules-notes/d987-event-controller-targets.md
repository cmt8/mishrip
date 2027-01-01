# D-987 — Targets controlled by the player named by an event

Read [event players](d213-event-controller.md), [defending players](d202-combat-relations.md),
[CR 608](608-resolution.md) and [Forge targeting](../forge/effects.md).

- CR 508.5, 603.2, 603.3d (2026-11-06). Keep the player dealt
  damage, the defender of an attacker, or the player whose step began
  separate from the controller of the triggered ability. A damage
  event grouped by recipient can identify one player. A group
  spanning several recipients cannot.
- CR 601.2c, 608.2b. At both checks of the target, require current
  control by that player. An optional target may be omitted, even
  if the trigger has another effect. If chosen and then illegal as
  the only target, the trigger does nothing.
- Forge TargetsWithDefinedController qualifies every alternative
  in ValidTgts. Keep graveyards, players and mixed alternatives
  out of this battlefield filter.
