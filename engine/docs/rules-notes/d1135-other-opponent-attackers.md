# D-1135 Other attackers attacking an opponent

[CR 102.3, 506.4, 508.4](d1084-attacking-opponent.md),
[CR 608.2c](608-resolution.md),
[Forge PumpAll](../forge/effects.md).

- A trigger from an Aura retains the attacker that triggered it
  even if the Aura later moves to a different creature or leaves.
- At resolution a creature must still be attacking a player who is
  an opponent of the ability's controller. Attacking a planeswalker
  or battle never qualifies. Neither the controller of the creature
  nor the defender of the original attack determines that test.
- The effect modifies the creatures selected at resolution through
  the stated duration (CR 611.2c). They keep the modification after
  combat. Creatures attacking later do not gain it.

Invented games in `tests/forge_other_opponent_attackers.rs`.
