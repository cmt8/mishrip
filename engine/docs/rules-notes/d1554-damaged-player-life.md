# D-1554 Life-gain prohibition for the players actually dealt damage

See [CR 119.7, 120.4, 120.8, 603.2, 608.2 and 611.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- One trigger observes each event dealing damage to the source, even if
  multiple creatures dealt it simultaneously. Use the total amount and
  pick any target other than that source. Damage comes from the original
  source, using last known information where necessary.
- CR 120.4, 120.8. Only positive damage actually dealt counts. A player
  protected from life loss may still be dealt damage. Dealing damage to
  a permanent does not also deal it to that permanent's controller.
- CR 608.2c, 611.2a, 119.7. The follow-up begins after damage. It
  prohibits subsequent life gain for the affected player for the rest
  of the game, without preventing life loss. Keep the player fixed even
  if a source leaves play or control changes.

Tests in `forge_damage_life_ban.rs`.
