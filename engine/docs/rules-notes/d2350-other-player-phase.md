# D-2350 · Beginning of another player's step or phase

[CR 102.2–3, 504.1–2, 603.2b, 603.3, 614.10a and 806.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* In two-player and free-for-all games, every other player is an opponent.
  These are the engine's supported formats. Team games would require a separate
  distinction between teammates and opponents.
* Beginning-of-step triggers retain the active player as the triggering player.
  At the start of a draw step the ordinary draw is a turn-based action. The
  triggered abilities are then stacked before priority. An extra draw from
  such an ability happens on resolution even if its source has since left.
* A skipped step has no beginning. The same trigger can trigger again in
  another actual draw step. Other-player filters with additional predicates
  require their own checks.
