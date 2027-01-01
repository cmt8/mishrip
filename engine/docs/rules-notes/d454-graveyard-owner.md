# D-454 — A card put into its owner's graveyard from anywhere

Comprehensive Rules effective November 6, 2026.
[CR 400.3, 603.6c and 603.10](d112-zone-change-triggers.md),
[CR 603.4, 608.2h](d138-filters.md),
[CR 118.12](608.2h-its-controller-that-player.md),
[CR 800.4a](800.4-leaving-the-game.md) and
[Forge zone-change triggers](../forge/triggers-statics-replacements-keywords.md).

- An ability watching a card put into a graveyard from anywhere
  checks the game after that event. A stolen permanent goes to
  its owner's graveyard. The former controller may be different.
  A card that goes elsewhere instead does not trigger this ability.
- Retain the owner from the event when an instruction refers to
  “that player”. The instruction can still refer to that player
  after the card has left the graveyard. A batch of several cards
  can have several owners. No one owner is implied by “one or more”.
- Keep the source's counter check separate from that card's owner.
  Check the number on the source at detection and resolution.
  If the source left, use its last known characteristics.
- The ability's controller makes any optional choice at resolution.
  Where life loss is the optional cost for a subsequent gain, that
  action must still have a player to whom it can apply.

Invented games in `tests/forge_graveyard_owner.rs`.
