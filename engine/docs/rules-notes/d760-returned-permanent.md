# D-760 — Check the permanent that was returned

Comprehensive Rules effective November 6, 2026.
[CR 400.7, 608.2b–c, 608.2h](608-resolution.md),
[CR 108.3, 110.2](d617-return-control.md),
[Forge ChangeZone and link conditions](../forge/effects.md).

- An instruction may ask about the permanent as it was on the
  battlefield. Store the pre-move characteristics, controller
  and whether the original object was the source. Returning
  the source never satisfies a condition requiring another
  permanent. The new card in hand is never consulted.
- A returned stolen permanent was controlled by the player who
  controlled it before the move, even though the owner receives
  it. A target that becomes illegal can prevent the instruction
  from resolving. Choosing no target leaves no returned object.
- An instruction to return a land you control is a choice on
  resolution. If only the arriving land qualifies, it must be
  returned. The following surveil uses the public departure
  information without revealing a card in hand.

Invented games in the harness test forge_returned_permanent.rs.
