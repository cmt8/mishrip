# D-213. A permanent controlled by the player named by a trigger

Comprehensive Rules effective 2026-11-06. See [triggers](603-triggered-abilities.md),
[resolution](608-resolution.md), [relationships on the battlefield](d202-combat-relations.md)
and [hand counts](d195-draws-and-hand-counts.md).

* **603.2, 603.2b–c, 603.3a.** A trigger's controller is distinct
  from the active player at a step, the player dealt damage or the
  player who cast a particular spell. Retain the latter player as
  a fact of the triggering event even after that source leaves.
* **603.3d, 601.2c, 608.2b.** For a target that player controls,
  check the target's current controller both when choosing and
  when resolution begins. Two alternatives matching the same
  permanent still provide only one option.
* **603.4, 608.2a, 608.2c, 608.2h.** An intervening condition
  about that player's permanents or hand size is checked at both
  trigger and resolution. A condition in the instructions is
  checked only when reached. Quantities and affected sets use
  the current permanents controlled by that player.
* **611.2c.** An effect granting control of all such permanents
  works on the set as it resolves. Objects qualifying later do
  not change control.

Tests use invented cards in forge_event_controller.rs.
