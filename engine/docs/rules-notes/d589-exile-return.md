# D-589 — Remember the exiled card for its return

Comprehensive Rules effective November 6, 2026.
[CR 400.7, 608.2b–c](608-resolution.md),
[CR 603.7a–c, 603.7e](603-delayed.md),
[CR 111.8, 704.5d](d112-zone-change-triggers.md),
[CR 903.9a](d149-temporary-exile.md).

- The exiled object is a new card. Track its identity just for
  the links of this resolution and any delayed ability it creates.
  A later activation may not retrieve a card from an earlier use.
- A delayed return waits for the next end step to begin. Creating
  the ability during that step waits until a later end step. Its
  controller is the controller of the original ability. A card
  returning under its owner's control can change controllers
  relative to the permanent that left.
- A replacement, a response, or a second zone change can prevent
  finding that object. An exiled token cannot return. A separate
  untargeted return instruction on the same card does not require
  the player to target the exiled card.

Invented games in `tests/forge_exile_return.rs`.
