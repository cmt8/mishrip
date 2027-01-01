# D-345 — Reading a player's life and library during resolution

Comprehensive Rules, November 6, 2026. See
[resolving](608-resolution.md), [hidden zones](400-hidden-information.md),
[triggered abilities](603-triggered-abilities.md) and
[counting player information](d195-draws-and-hand-counts.md).

- CR 107.1b, 119.3, 608.2c,h. Compute life loss from that
  player's current total when reaching the instruction. Rounding
  belongs to each individual expression. A negative amount of
  life loss becomes zero.
- CR 120.3, 603.2–3. A trigger identifying the player dealt damage
  can read that player later. It uses neither the amount of damage
  nor the total before damage. An intervening life gain can change
  how much the ability makes them lose.
- CR 401.3, 608.2b,h, 701.17a. Count library cards for the actual
  legal target using the current length alone. A draw or mill
  instruction resolves before any further count. No card identity
  is needed to choose a target or calculate either half.

See [Forge expressions](../forge/script-format.md) and invented
games in `tests/forge_player_amounts.rs`.
