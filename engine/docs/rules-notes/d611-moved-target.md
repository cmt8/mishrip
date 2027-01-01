# D-611 — A target's characteristics before a move

Comprehensive Rules effective November 6, 2026.
[CR 608.2b,c,h](d119-object-conditions.md),
[CR 400.7](d343-departure-cards.md),
[CR 202.3](d383-cast-mana-value.md) and
[Forge ChangeZone](../forge/effects.md).

- A single target that becomes illegal before resolution prevents
  the entire spell or ability from resolving. No conditional reward
  follows an illegal target.
- A question about what the target was uses its characteristics
  in the previous zone. Capture creature type in the graveyard
  and mana value on the battlefield. A copy of a permanent may
  have a different mana value from its card in hand. Do not
  inspect the hidden card created by returning the permanent.
- Resolve subsequent instructions in order. If the source of the
  ability has left, its controller may still gain life even though
  the instruction to put a counter on it cannot do anything.

Invented games in the harness test forge_moved_target.rs.
