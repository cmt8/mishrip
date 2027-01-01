# D-443 — A land enters under an opponent's control

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.4, 603.5 and 603.6a](603-triggered-abilities.md),
[CR 608.2a,c,h](608-resolution.md),
[CR 800.4](800.4-leaving-the-game.md),
[CR 613.1b,d](613-layers.md) and
[Forge trigger fields](../forge/triggers-statics-replacements-keywords.md).

- For each land entering under an opponent's control, remember
  which opponent controlled that land at entry. Count that
  player's current lands against the trigger controller's lands,
  including the new land and other simultaneous entrants.
- Recheck the strict comparison for those same two players at
  resolution. Another opponent with more lands cannot satisfy
  the condition. The entering land may have left or changed
  controllers. It only matters through the players' current
  totals. If the test fails, give no optional decision.
- The intervening condition is part of the ability and is
  distinct from an instruction to compare only on resolution.

Invented games in `tests/forge_entrant_lands.rs`.
