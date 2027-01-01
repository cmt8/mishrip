# D-444 — Returning a card when a permanent enters

Comprehensive Rules effective November 6, 2026.
[CR 113.6m](702.29-cycling-113.6-ability-zones.md),
[CR 603.2c, 603.3a, 603.5 and 603.6a](603-triggered-abilities.md),
[CR 400.7](d175-cast-zones.md),
[CR 608.2c,d,h](608-resolution.md) and
[Forge trigger fields](../forge/triggers-statics-replacements-keywords.md).

- An ability moving its own card out of its owner's graveyard
  functions in that graveyard. Use the abilities the card has
  there. A token in the graveyard cannot return.
- Check entry events after the batch enters. Queue one trigger
  for each matching entrant. The card's owner controls its
  graveyard trigger. An additional trigger effect requiring a
  permanent as source does not apply to a card in a graveyard.
- Resolve each ability independently. An optional action or
  payment is decided then. Move the source only if it is still
  the same graveyard object. If another trigger returned the
  card first, later triggers cannot move it, even if that card
  has since gone back to the graveyard.
- Ordinary graveyard returns do not target their own source.
  An Aura that would require attaching to a specific entrant
  is a separate instruction.

Invented games in `tests/forge_graveyard_entry.rs`.
