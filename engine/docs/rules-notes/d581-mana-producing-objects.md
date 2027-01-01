# D-581 — A player taps a land or artifact for mana

Comprehensive Rules effective November 6, 2026.
[CR 106.12a and 605.3](d102-what-mana-abilities-make.md),
[CR 603.2, 603.3](603-triggered-abilities.md),
[CR 400.7, 608.2h](608.2h-its-controller-that-player.md)
and [Forge TapsForMana](../forge/triggers-statics-replacements-keywords.md).

- Use one production event for each activation with a tap
  symbol that actually produces mana. Track the player who
  activated the ability and the source permanent independently.
  An instruction about "that player" follows the activator.
- Check the mana-producing permanent's current characteristics
  at resolution. A sacrificed permanent can still produce
  mana. Use its last known characteristics to test whether it
  was a land, had a specific land type or was an artifact.
- Keep the original permanent as the subject of an instruction
  referring to that object. Sacrificing it to produce the mana
  leaves nothing for a subsequent instruction to destroy or
  return to hand. Effects concerning its activator still work.
- Compare the activator to the trigger's controller, or to
  the active player for an off-turn restriction. A land
  with a basic land type can still lack the Basic supertype.

Invented games in `tests/forge_mana_producing_objects.rs`.
