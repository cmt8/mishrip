# D-343 — The controller and card of a departure

Comprehensive Rules, November 6, 2026. See
[trigger timing](603-triggered-abilities.md),
[zone-change events](d112-zone-change-triggers.md),
[zone moves](d116-zone-moves.md) and
[attachments](d170-aura-returns.md).

- CR 603.3a, 603.6c, 603.10a. A permanent's own death trigger
  belongs to its last controller. This includes abilities granted
  to the permanent by a spell. The card's owner and the player
  who granted the ability can be different players.
- CR 400.7, 400.7e, 603.6. When the trigger watches a move from
  the battlefield to either the graveyard or exile, identify the
  exact card in the first destination of that move. A later move
  breaks this link even if the card returns to that same zone.
  Use the original permanent's characteristics, counters and
  attachments immediately before departure.
- CR 400.3, 401.7. A card put into a library goes into its owner's
  library. An instruction to put it third from the top puts it
  on the bottom when there are fewer than two other cards.
- CR 110.2a, 608.2c. A return specifically under your control
  uses the ability controller. Otherwise the owner's control
  is the default.

See [Forge trigger fields](../forge/triggers-statics-replacements-keywords.md)
and [ChangeZone](../forge/effects.md). Invented games in
`tests/forge_departure_cards.rs`.
