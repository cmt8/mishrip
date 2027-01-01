# D-583 — Each declaration and the beginning of one inserted combat

Comprehensive Rules effective November 6, 2026.
[CR 500.6–12, 505.1, 508.1, 508.4](d194-extra-phases.md),
[CR 603.4](603-triggered-abilities.md), [CR 603.7](603-delayed.md),
[CR 613.1g, 613.4c](d392-affected-counts.md),
[CR 400.7, 608.2h](608.2h-its-controller-that-player.md)
and [Forge AddPhase](../forge/effects.md).

- Count how many times this creature was declared as an attacker.
  Attacking the same player again counts again. Entering attacking
  does not count. Keep distinct attackers and total declarations
  separate. An object that changes zones no longer has that history.
  Apply the modifier to each qualifying creature separately in layer 7c.
- For an intervening condition about your main phase, require
  both the correct active player and a main phase at the event
  and on resolution. Additional main phases count too.
- Insert the combat after the current phase. When several grants
  refer to that same phase, take the last one first.
  A delayed ability for a particular inserted combat triggers only
  as that combat begins. Other inserted combats and the regular
  combat do not trigger it. A second grant can have its own trigger.
- The delayed ability retains its source and controller, even if
  the permanent granting the combat leaves before it starts.
  It uses the stack. Check which creatures the ability's controller
  controls when the untap instruction resolves.

Invented games in `tests/forge_declared_attacks_per_combat.rs`.
