# D-440 — A player's nth draw or spell during their turn

Comprehensive Rules effective November 6, 2026.
[CR 121.1–2 and 504.1](d195-draws-and-hand-counts.md),
[CR 601.2i](601-casting-602-activating-605-mana.md),
[CR 603.2c,g and 603.3](603-triggered-abilities.md),
[CR 707.10 and 707.12](707-spell-copies.md),
[CR 800.4j](800.4-leaving-the-game.md) and
[Forge Drawn and SpellCast](../forge/triggers-statics-replacements-keywords.md).

- Compare the active player with the player who drew or cast
  the spell. Either can be different from the ability's controller.
  In multiplayer another opponent acting during that turn does
  not qualify. Once the active player has left the game, none
  of the remaining players is active that turn.
- Use the existing per-player histories. Count each actual draw,
  including the turn-based draw, and each completed cast,
  including a spell that will later be countered. A spell copied
  directly onto the stack does not become cast.
- Check the ordinal at the event, including earlier events before
  the ability was present. The trigger remains pending while an
  instruction finishes. Subsequent draws or spells cannot undo it.

Invented games in `tests/forge_active_ordinals.rs`.
