# D-446 — Exiling a discarded card from the graveyard

Comprehensive Rules effective November 6, 2026.
[CR 701.9 and 603.10](d347-discard-types.md),
[CR 400.7k and 702.35](d220-madness.md),
[CR 603.2c and 603.5](603-triggered-abilities.md),
[CR 608.2c and 608.2h](608-resolution.md) and
[Forge discard triggers](../forge/triggers-statics-replacements-keywords.md).

- The discard event identifies the new object after the move.
  Each discarded card can trigger a separate ability. A single
  trigger for a group cannot specify one discarded card this way.
- A request to exile that card from a graveyard needs the same
  object in that graveyard at resolution. The ability has no
  target. If another effect moved that object, do nothing, even
  if the same physical card has since entered the graveyard again.
- A discard replacement such as madness can put the card elsewhere.
  If it is still in exile the graveyard instruction does nothing.
  CR 400.7k permits a discard trigger to follow madness's subsequent
  move to the graveyard if the card was not cast. A card cast for its
  madness cost becomes a different object.
- The optional form decides on resolution and may only grant a play
  permission for a card actually exiled by that instruction.

Invented games in `tests/forge_discarded_card.rs`.
