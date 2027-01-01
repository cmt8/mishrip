# D-588 — A card entering the graveyard triggers a shuffle

Comprehensive Rules effective November 6, 2026.
[CR 603.6, 603.6c, 603.10](d112-zone-change-triggers.md),
[CR 400.3, 400.7, 608.2h](d454-graveyard-owner.md),
[CR 701.24c–d](701-search-scry-surveil-library.md)
and [CR 800.4](800.4-leaving-the-game.md).

- “From anywhere” looks at the new object in the graveyard.
  For a trigger on that card itself, this is also its source.
  It can have been discarded, milled, countered, or destroyed.
  Use abilities present on the resulting object, with its owner
  as controller. A creature merely copying the card before death
  does not have that ability in the graveyard.
- A replacement sending the card elsewhere prevents the event.
  Opponents can respond to a shuffle trigger. The battlefield
  source of a death trigger and the graveyard source can be two
  different objects controlled by different players.
- For a single card shuffle only that object if it is still in
  the graveyard. Shuffle its owner's library even if the card
  has left in response. For an entire graveyard include all
  cards present when the trigger resolves, even cards put there
  in response, and shuffle even when that set is empty.
- The player whose graveyard or card is affected is fixed by
  the triggering event, even if another player copies the ability.

Invented games in `tests/forge_graveyard_shuffle.rs`.
