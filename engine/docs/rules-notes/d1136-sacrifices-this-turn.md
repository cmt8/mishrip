# D-1136 Count a player's sacrifices this turn

[CR 701.21a, 603.10a](d176-sacrifice.md),
[CR 608.2h, 608.2i](608-resolution.md),
[CR 614.6](614-616-replacement-prevention.md),
[trigger conditions](603-triggered-abilities.md),
[Forge amounts](../forge/script-format.md).

- A player sacrifices a permanent they control. Use the controller
  and public characteristics immediately before the simultaneous
  moves. Match Food and Clue by subtype. A nontoken permanent
  excludes a token even if it copies a card.
- A replacement changing the destination does not undo a sacrifice.
  Destruction and unrelated graveyard moves do not count. Count
  sacrifices paid as costs and those made while resolving effects.
- A later ability may refer to an earlier event even when its source
  was not yet on the battlefield. The history belongs to the player,
  so a change of control never changes who made the sacrifice.
- The supported predicates count permanents, nontoken permanents,
  artifacts, Foods or Clues. Keep the public per-player counts through
  the end step and reset for each new turn, including extra turns.

Invented games in `tests/forge_sacrifices_this_turn.rs`.
