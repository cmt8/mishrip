# D-609 — Return from a graveyard after a crime or another death

Comprehensive Rules effective November 6, 2026.
[CR 113.6m, 400.7](d444-graveyard-entry.md),
[CR 603.2c, 603.3a, 603.6c, 603.10a](603-triggered-abilities.md),
[CR 700.13, 601.2i, 602.2b](d604-crime.md),
[CR 608.2c,d,h](608-resolution.md) and
[Forge trigger fields](../forge/triggers-statics-replacements-keywords.md).

- A card's ability to return itself from its owner's graveyard
  functions in that zone. Check a crime at the end of casting
  or activation, including cards put into the graveyard while
  paying costs. A triggered ability put on the stack can also
  commit a crime.
- A battlefield-to-graveyard trigger looks back before the event.
  The returning card must already have been in the graveyard.
  Creatures dying with it cannot cause its return. Use each
  departing creature's last battlefield characteristics and
  its owner's graveyard, regardless of who controlled it.
- Each simultaneous qualifying death triggers separately.
  Payment is optional on resolution. It can return only that
  graveyard object. Another copy of the card or a later instance
  of the same card is a different object.

Invented games in `tests/forge_graveyard_events.rs`.
