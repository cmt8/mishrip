# D-601 — Count qualifying opponents this turn

Comprehensive Rules effective November 6, 2026.
[CR 121.1–2, 614.6](d591-drawers.md),
[CR 603.6a, 613.1b,d](d443-entrant-lands.md),
[CR 608.2c,h](608-resolution.md),
[CR 800.4](800.4-leaving-the-game.md) and
[Forge per-player expressions](../forge/script-format.md).

- At the point each instruction needs its count, check each
  current opponent separately and count them at most once. A
  player can qualify for both instructions or neither. A player
  who has left the game no longer counts as an opponent.
- Count cards actually drawn this turn, including extra cards.
  A prohibited draw or a replacement without a draw adds nothing.
- Use each entry's land status and controller at entry. Include
  lands put onto the battlefield and created tokens. A land can
  leave or change controllers afterward without changing history.
- These are resolution-time counts. A player may qualify by
  drawing cards or putting lands onto the battlefield in response.

Invented games in `tests/forge_opponent_history.rs`.
