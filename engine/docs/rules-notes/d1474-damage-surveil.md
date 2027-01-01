# D-1474. Surveil by damage to one player

CR 120.9, 510.2, 603.2c. For a trigger watching its source deal
combat damage to a player, use the amount actually dealt by that
source to that player. Other combatants, other players and the
source's current power do not contribute. Store the amount on the
trigger even if the source changes or leaves.

The ability controller surveils. The player dealt damage is only
the recipient in the damage event. Name that player in the
description for this precise binding so the Oracle cross-check
continues to reject a fixed number, a different player or an
unrelated reference. See [D-853](d853-damage-to-that-player.md).
