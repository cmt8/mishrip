# D-1553 Put a revealed match into hand and offer a graveyard move on a miss

See [public reveals](d1209-reveal-or-bottom.md),
[counting opponents](d1067-count-controllers.md) and
[Forge Dig](../forge/effects.md).

- CR 401.4, 608.2c–d, 609.3, 701.20. Reveal exactly the top card.
  A match goes into hand. A miss remains visible to everyone until
  the controller decides whether to put it into their graveyard.
  On refusal it remains the same card in place. An empty library
  offers nothing. Neither move counts as drawing or milling.
- Forge `DigEffect` asks about `DestZone2Optional` only when there are
  remaining cards. Support the printed public one-card form with an
  explicit card filter, no optional primary move and no random ordering.
- CR 608.2h. For the companion Adventure, count opponents controlling at
  least one matching permanent at resolution. Add the fixed number once
  across the group, including with no qualifying opponents.

Tests in `forge_optional_miss.rs`.
