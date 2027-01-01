# D-603 — The controller of a source that dealt damage

Comprehensive Rules effective November 6, 2026.
[CR 120.4, 120.9, 603.2c](d121-damage.md),
[CR 608.2h](608-resolution.md),
[CR 701.21, 609.3](d547-annihilator.md),
[CR 800.4](800.4-leaving-the-game.md).

- A trigger worded “whenever a source deals damage to this
  creature” triggers separately for each source. Keep the
  amount actually dealt by that source to that recipient.
  Prevented damage does not count.
- At resolution identify the current controller of that source.
  Use its last known information if it is gone. In particular,
  a spell normally leaves the stack before this trigger resolves
  and an activated ability's source may have been sacrificed
  already as a cost.
- The identified player chooses that many permanents to
  sacrifice from among the ones they currently control. Use
  as many as possible. The ability has no target and can resolve
  even after lethal damage to the creature caused it to die.

Invented games in `tests/forge_damage_controller.rs`.
