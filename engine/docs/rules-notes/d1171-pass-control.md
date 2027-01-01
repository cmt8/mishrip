# D-1171 Pass a permanent to a neighboring player

CR 101.4, 109.5, 400.7, 608.2c, 611.2a, 613.1b and 800.4 (2026-11-06). Seating advances to the left. The other adjacent seat is on the right. Pick the next remaining player on that side as the instruction resolves, independent of extra turns. The ability’s controller determines “your right” even if someone else gains control of the source before resolution. Earlier instructions still happen if the permanent has left.

Forge’s `GainControl` with `Defined$ Self` and `NewController$ NextPlayerToYourRight` or `NextPlayerToYourLeft` neither targets nor offers a decision. Limit this form to a permanent source. Reject duration, untap or target parameters. Test the die result and tokens before the transfer, elimination in response, both directions, removal and a different controller in `forge_neighbor_control`.
