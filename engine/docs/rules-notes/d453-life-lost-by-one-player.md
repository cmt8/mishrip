# D-453 — One player lost at least a stated amount this turn

Comprehensive Rules effective November 6, 2026.
[CR 119.2–5, 120.3a](d104-life-this-turn.md),
[CR 603.4](603-triggered-abilities.md),
[CR 608.2a](608-resolution.md),
[CR 800.4i](800.4-leaving-the-game.md) and
[Forge conditions](../forge/triggers-statics-replacements-keywords.md).

- Combine life losses for each player separately. Damage that
  causes life loss, explicit life loss and paying life count.
  Life gained later does not decrease the amount already lost.
- Compare the largest individual loss against the threshold.
  “A player” includes the ability's controller. “An opponent”
  excludes that player. Keep the turn's history if an opponent
  leaves after taking an action, and clear it on the next turn.
- These phase triggers use an intervening condition. Check on
  detection and again on resolution. Even if more than one
  player qualifies, the step is still just one event.

Invented games in `tests/forge_one_player_lost_life.rs`.
