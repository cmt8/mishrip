# D-447 — Exiling a card face down until the next end step

Comprehensive Rules effective November 6, 2026.
[CR 406.3, 406.3a and 701.20e](d361-hideaway.md),
[CR 603.7a–e](603-delayed.md),
[CR 400.7 and 608.2c](608-resolution.md),
[Forge ChangeZone](../forge/effects.md) and
[script keys for AI only](../forge/script-format.md).

- Pay the cost of an activated ability on activation. Resolve
  its instructions in order. Exile the card then on top of its
  controller's library. No player chooses a card, looks at it,
  draws it or reveals it. An empty library supplies no card.
- A card exiled face down has no characteristics. Without an
  express instruction granting permission to look, even its
  owner cannot see its face. Preserve that hidden information
  in seat views, spectator views, decisions and event streams.
- Each resolution fixes the actual object in exile and the
  controller of the delayed ability. The ability triggers at
  the beginning of that player's next end step. An activation
  during an end step waits until another such step starts.
  Removing or changing control of the source cannot cancel
  or redirect the delayed ability.
- On resolution, the card can move only if it is still that
  exiled object. Putting it into its owner's hand is a private
  zone change, not a card draw. Countering the trigger leaves
  the card face down in exile.

Invented games in `tests/forge_hidden_delayed_return.rs`.
